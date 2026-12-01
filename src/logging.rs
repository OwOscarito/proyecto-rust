use tracing_subscriber::{EnvFilter, fmt};

/// Initializes the global logging subscriber.
///
/// Level is taken from `RUST_LOG` (e.g. `debug`, `russh=debug`);
/// defaults to `info`, filtering out `debug` and `trace` events.
pub fn init() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    fmt()
        .with_env_filter(filter)
        .try_init()
        .expect("Failed to initialize logging");
}
