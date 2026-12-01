mod app;
mod config;
mod logging;
mod server;
mod ssh;

use tracing::info;

use crate::config::AppConfig;
use crate::server::AppServer;

#[tokio::main]
async fn main() {
    logging::init();

    let config = AppConfig::load().expect("Failed loading config");
    info!("Starting server on {}:{}", config.host, config.port);

    let mut server = AppServer::new();
    server.run(config).await.expect("Failed running server");
}
