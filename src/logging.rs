use tracing::Level;
use tracing_subscriber::fmt;

/// Initializes the global logging subscriber.
///
/// Only `info`, `warn` and `error` events are recorded; `debug` and
/// `trace` events are filtered out.
pub fn init() {
    fmt()
        .with_max_level(Level::INFO)
        .try_init()
        .expect("Failed to initialize logging");
}
