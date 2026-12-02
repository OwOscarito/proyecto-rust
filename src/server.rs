use std::{collections::HashMap, sync::Arc};

use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use ratatui::{Terminal, TerminalOptions, Viewport};
use russh::keys::ssh_key::{HashAlg, PublicKey};
use russh::server::{Auth, ChannelOpenHandle, Handler, Msg, Server, Session};
use russh::{Channel, ChannelId, Pty};
use tokio::sync::Mutex;
use tracing::{error, info, warn};

use crate::config::AppConfig;
use crate::ssh::TerminalHandle;
use crate::{app::App, ssh::SshTerminal};

#[derive(Debug, Default, Clone)]
pub struct AppServer {
    app: Arc<Mutex<App>>,
    clients: Arc<Mutex<HashMap<usize, SshTerminal>>>,

    id: usize,
    username: Option<String>,
    key: Option<String>,
}

impl AppServer {
    pub fn new() -> Self {
        Self {
            app: Arc::new(Mutex::new(App::new())),
            clients: Arc::new(Mutex::new(HashMap::new())),
            id: 0,
            username: None,
            key: None,
        }
    }

    pub async fn run(&mut self, config: AppConfig) -> Result<(), anyhow::Error> {
        let app = self.app.clone();
        let clients = self.clients.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(tokio::time::Duration::from_millis(33)).await;
                let mut unlocked_app = app.lock().await;
                unlocked_app.update();
                for (id, terminal) in clients.lock().await.iter_mut() {
                    terminal
                        .draw(|f| {
                            unlocked_app.draw_client(*id, f);
                        })
                        .unwrap();
                }
            }
        });

        self.run_on_address(Arc::new(config.russh_config), (config.host, config.port))
            .await?;
        Ok(())
    }
}

impl Server for AppServer {
    type Handler = Self;

    // russh only reports session failures at `debug` level; surface them at
    // `error` so connection teardowns (e.g. abrupt resets) are never silent.
    fn handle_session_error(&mut self, error: anyhow::Error) {
        error!("ssh session failed: {error:#}");
    }

    fn new_client(&mut self, addr: Option<std::net::SocketAddr>) -> Self {
        let s = self.clone();
        self.id += 1;
        match addr {
            Some(addr) => info!(client = self.id, %addr, "new client connecting"),
            None => info!(client = self.id, "new client connecting (unknown address)"),
        }
        s
    }
}

impl Handler for AppServer {
    type Error = anyhow::Error;

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let terminal_handle = TerminalHandle::start(session.handle(), channel.id()).await;

        let backend = CrosstermBackend::new(terminal_handle);

        // the correct viewport area will be set when the client request a pty
        let options = TerminalOptions {
            viewport: Viewport::Fixed(Rect::default()),
        };

        let terminal = Terminal::with_options(backend, options)?;

        let mut clients = self.clients.lock().await;
        clients.insert(self.id, terminal);
        info!(client = self.id, "channel opened");

        if let (Some(username), Some(key)) = (&self.username, &self.key) {
            self.app.lock().await.connect(self.id, username, key);
            info!(client = self.id, %username, "client authenticated and connected");
        } else {
            warn!(client = self.id, "channel opened without authentication");
        }

        reply.accept().await;
        Ok(())
    }

    async fn auth_publickey(&mut self, username: &str, key: &PublicKey) -> Result<Auth, Self::Error> {
        self.username = Some(username.to_string());
        self.key = Some(key.fingerprint(HashAlg::Sha256).to_string());
        Ok(Auth::Accept)
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let should_quit = {
            let mut app = self.app.lock().await;
            app.handle_client(self.id, data)
        };

        if should_quit {
            self.clients.lock().await.remove(&self.id);
            info!(client = self.id, "client quit, closing channel");
            session.close(channel)?;
        }

        Ok(())
    }

    /// The client's pseudo-terminal window size has changed.
    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        col_width: u32,
        row_height: u32,
        _: u32,
        _: u32,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let rect = Rect {
            x: 0,
            y: 0,
            width: col_width as u16,
            height: row_height as u16,
        };

        let mut clients = self.clients.lock().await;
        let terminal = clients.get_mut(&self.id).unwrap();
        terminal.resize(rect)?;

        session.channel_success(channel)?;

        Ok(())
    }

    /// The client requests a pseudo-terminal with the given
    /// specifications.
    ///
    /// **Note:** Success or failure should be communicated to the client by calling
    /// `session.channel_success(channel)` or `session.channel_failure(channel)` respectively.
    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _: &str,
        col_width: u32,
        row_height: u32,
        _: u32,
        _: u32,
        _: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let rect = Rect {
            x: 0,
            y: 0,
            width: col_width as u16,
            height: row_height as u16,
        };

        let mut clients = self.clients.lock().await;
        let terminal = clients.get_mut(&self.id).unwrap();
        terminal.resize(rect)?;

        session.channel_success(channel)?;

        Ok(())
    }
}

impl Drop for AppServer {
    fn drop(&mut self) {
        let id = self.id;
        let app = self.app.clone();
        let clients = self.clients.clone();
        tokio::spawn(async move {
            let mut lock_app = app.lock().await;
            let mut lock_clients = clients.lock().await;
            lock_clients.remove(&id);
            lock_app.disconnect(id);
        });
        info!(client = id, "client disconnected");
    }
}
