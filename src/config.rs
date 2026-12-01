use std::{fs::OpenOptions, io::Write, os::unix::fs::OpenOptionsExt, path::Path, time::Duration};

use anyhow::{Context, Result};
use russh::keys::ssh_key::LineEnding;
use russh::keys::{Algorithm, PrivateKey};
use russh::server::Config as RusshConfig;
use tracing::info;

/// Reads configuration from environment variables: `HOST`, `PORT`,
#[derive(Debug)]
struct UserConfig {
    host: String,
    port: u16,
    key_file_path: String,
}

impl UserConfig {
    fn from_env() -> Result<Self> {
        Ok(Self {
            host: env_var("HUMBOLDTI_HOST", "0.0.0.0".to_string()),
            port: env_var("HUMBOLDTI_PORT", 2222),
            key_file_path: env_var("HUMBOLDTI_KEY_PATH", "./humboldti_key".to_string()),
        })
    }
}

/// Reads an environment variable, falling back to `default` when unset.
fn env_var<T: std::str::FromStr>(name: &str, default: T) -> T {
    match std::env::var(name) {
        Ok(value) => value
            .parse()
            .unwrap_or_else(|_| {
                tracing::warn!(
                    "Invalid value for {name}, falling back to default"
                );
                default
            }),
        Err(_) => default,
    }
}

#[derive(Debug)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub russh_config: RusshConfig,
}

impl AppConfig {
    /// Loads configuration from environment variables
    pub fn load() -> Result<Self> {
        let user_config = UserConfig::from_env()
            .context("Failed loading configuration from environment")?;

        Self::from_user_config(user_config)
    }

    fn from_user_config(user_config: UserConfig) -> Result<Self> {
        let key = load_or_create_key(Path::new(&user_config.key_file_path))?;

        let russh_config = RusshConfig {
            inactivity_timeout: Some(Duration::from_secs(3600)),
            auth_rejection_time: Duration::from_secs(3),
            auth_rejection_time_initial: Some(Duration::from_secs(0)),
            keys: vec![key],
            nodelay: true,
            ..Default::default()
        };

        Ok(Self {
            host: user_config.host,
            port: user_config.port,
            russh_config,
        })
    }
}

fn load_or_create_key(path: &Path) -> Result<PrivateKey> {
    if path.exists() {
        let result = russh::keys::load_secret_key(path, None)
            .with_context(|| format!("Failed loading host key from '{}'", path.display()));
        if result.is_ok() {
          info!("Key loaded from: '{}'", path.display());
          return result;
        }
    }

    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)
        .context("Failed generating host key")?;
    let openssh = key
        .to_openssh(LineEnding::LF)
        .context("Failed encoding host key")?;

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .with_context(|| format!("Failed creating host key file '{}'", path.display()))?;
    file.write_all(openssh.as_bytes())
        .with_context(|| format!("Failed writing host key file '{}'", path.display()))?;

    info!("Generated new host key at '{}'", path.display());
    Ok(key)
}
