//! Application service graph shared by all typed IPC commands.
//!
//! Bootstrap is deliberately pure-Rust and Tauri-free so the whole composition
//! root (portable root, settings, SQLite history, cache, 40-tool router, bounded
//! queue and resume) is unit-testable on any platform. The Tauri shell only has
//! to call `bootstrap` once and hold the returned state in `tauri::State`.

use std::sync::{Arc, Mutex};

use tinypix_core::{Config, JobProgress, JobQueueHandle, PortablePaths, Result, jobs::start_queue};
use tinypix_infra::{HistoryRepository, PreviewCache, SettingsStore};
use tokio::sync::mpsc;
use tracing::{info, warn};

use crate::router::ExecutorRouter;

pub const MAX_CACHE_ENTRIES: usize = 500;
pub const QUEUE_CAPACITY: usize = 64;

pub struct AppServices {
    pub paths: PortablePaths,
    pub settings: SettingsStore,
    pub history: Arc<HistoryRepository>,
    pub cache: PreviewCache,
    pub queue: JobQueueHandle,
    // Mutex keeps AppServices Sync so Tauri can hold it as managed state.
    progress: Mutex<Option<mpsc::Receiver<JobProgress>>>,
}

impl AppServices {
    /// Fail-fast portable bootstrap; `portable.flag` is validated by `Config::validate`.
    pub fn bootstrap(paths: PortablePaths) -> Result<Self> {
        let settings = SettingsStore::new(paths.clone());
        let config: Config = settings.load()?;
        config.validate()?;

        let history = Arc::new(HistoryRepository::open_portable(&paths)?);
        let cache =
            PreviewCache::for_portable(&paths, config.preview_cache_ttl_secs, MAX_CACHE_ENTRIES)?;
        let router = Arc::new(ExecutorRouter::new(paths.clone()));
        let (queue, progress) = start_queue(config.max_concurrent_jobs, router, QUEUE_CAPACITY)?;
        let pending = history.pending()?;
        let resumed = queue.resume(pending)?;
        if resumed > 0 {
            info!(resumed, "resumed unfinished jobs from portable history");
        }
        Ok(Self {
            paths,
            settings,
            history,
            cache,
            queue,
            progress: Mutex::new(Some(progress)),
        })
    }

    /// Hand the progress stream to the Tauri event forwarder exactly once.
    pub fn take_progress_receiver(&self) -> Option<mpsc::Receiver<JobProgress>> {
        self.progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }

    pub fn config(&self) -> Result<Config> {
        self.settings.load()
    }
}

/// Persist terminal job states and forward every progress event to the UI.
/// `emit` is supplied by the Tauri shell (`app_handle.emit(...)`), which keeps
/// this crate free of any WebView dependency.
pub async fn forward_progress<F>(
    mut rx: mpsc::Receiver<JobProgress>,
    history: Arc<HistoryRepository>,
    emit: F,
) where
    F: Fn(&JobProgress),
{
    while let Some(event) = rx.recv().await {
        emit(&event);
        let is_terminal = matches!(
            event.status,
            tinypix_core::JobStatus::Succeeded
                | tinypix_core::JobStatus::Failed
                | tinypix_core::JobStatus::Canceled
        );
        if is_terminal {
            match history.get(&event.job_id) {
                Ok(Some(mut record)) => {
                    record.status = event.status;
                    record.error = (event.status == tinypix_core::JobStatus::Failed)
                        .then_some(event.message.clone());
                    if let Err(err) = history.upsert(&record) {
                        warn!(%err, "history upsert failed");
                    }
                }
                Ok(None) => warn!(job_id = %event.job_id, "terminal event for unknown job"),
                Err(err) => warn!(%err, "history lookup failed"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("portable.flag"), b"").expect("portable.flag");
        dir
    }

    #[tokio::test]
    async fn bootstrap_builds_all_services_and_single_progress_stream() {
        let dir = root();
        let paths = PortablePaths::from_root(dir.path()).expect("paths");
        let services = AppServices::bootstrap(paths).expect("bootstrap");
        assert_eq!(services.config().expect("config").max_concurrent_jobs, 2);
        assert!(services.take_progress_receiver().is_some());
        assert!(services.take_progress_receiver().is_none());
        assert!(dir.path().join("Data/tinypix.db").is_file());
    }

    #[test]
    fn bootstrap_fails_without_portable_flag() {
        let dir = tempfile::tempdir().expect("tempdir");
        // from_root itself fail-fasts; no service graph may be created.
        assert!(PortablePaths::from_root(dir.path()).is_err());
    }

    #[tokio::test]
    async fn terminal_progress_updates_history() {
        let dir = root();
        let paths = PortablePaths::from_root(dir.path()).expect("paths");
        let services = AppServices::bootstrap(paths).expect("bootstrap");
        let rx = services.take_progress_receiver().expect("receiver");
        let request = tinypix_core::JobRequest::new(
            "video.convert",
            vec!["input.mp4".into()],
            "out",
            serde_json::json!({}),
        )
        .expect("request");
        let id = request.id.clone();
        services
            .history
            .upsert(&HistoryRepository::new_record(
                request,
                tinypix_core::JobStatus::Queued,
            ))
            .expect("upsert");
        let (tx, forward_rx) = mpsc::channel(4);
        tx.send(JobProgress {
            job_id: id.clone(),
            status: tinypix_core::JobStatus::Failed,
            percent: 0,
            message: "engine missing".into(),
        })
        .await
        .expect("send");
        drop(tx);
        forward_progress(forward_rx, Arc::clone(&services.history), |_| {}).await;
        let record = services.history.get(&id).expect("get").expect("record");
        assert_eq!(record.status, tinypix_core::JobStatus::Failed);
        assert_eq!(record.error.as_deref(), Some("engine missing"));
        drop(rx);
    }
}
