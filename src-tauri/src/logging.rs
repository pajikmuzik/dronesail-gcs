//! Structured logging: human-readable output to stderr in development and a
//! daily-rotated log file in the app log directory (**Report a
//! bug** opens the folder). Level is controlled by `RUST_LOG`, default `info`.

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

/// Starts logging. Keep the returned guard alive for the whole run, or
/// buffered log lines are lost on exit.
pub fn init(log_dir: &Path) -> Option<WorkerGuard> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let (file_writer, guard) = match std::fs::create_dir_all(log_dir) {
        Ok(()) => {
            let appender = tracing_appender::rolling::daily(log_dir, "dronesail-gcs.log");
            let (writer, guard) = tracing_appender::non_blocking(appender);
            (Some(writer), Some(guard))
        }
        Err(_) => (None, None),
    };
    let file_layer = file_writer.map(|w| fmt::layer().with_ansi(false).with_writer(w));
    let result = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_writer(std::io::stderr))
        .with(file_layer)
        .try_init();
    if result.is_ok() {
        tracing::info!(log_dir = %log_dir.display(), "logging started");
    }
    guard
}
