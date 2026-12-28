//! Local-only structured logging into `Logs/` via mature `tracing` ecosystem.
//! No network, no analytics, no crash reporting.

use std::path::Path;

use tinypix_core::{PortablePaths, Result};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

pub fn init_logs(paths: &PortablePaths) -> Result<WorkerGuard> {
    let dir = paths.ensure_within_allowed(paths.logs_dir())?;
    init_logs_in(&dir)
}

pub fn init_logs_in(dir: &Path) -> Result<WorkerGuard> {
    std::fs::create_dir_all(dir)?;
    let file_appender = tracing_appender::rolling::daily(dir, "tinypix.log");
    let (writer, guard) = tracing_appender::non_blocking(file_appender);
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(writer)
        .try_init();
    Ok(guard)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_local_log_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let guard = init_logs_in(dir.path()).expect("init");
        tracing::info!("tinypix local log smoke");
        drop(guard);
        assert!(
            dir.path().join("Logs").is_dir() || dir.path().read_dir().expect("read").count() > 0
        );
    }
}
