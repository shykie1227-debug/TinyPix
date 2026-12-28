//! P3: Rust equivalent of the 12 C# video/GIF handlers (`src/TinyPix.Media/Video`).
//!
//! Argument construction is pure and unit-tested against the frozen oracle;
//! execution uses the portable-only, SHA-256 verified LGPL FFmpeg engine from
//! `tinypix_infra::ffmpeg` and reports progress/cancellation through Tokio.

pub mod args;
pub mod lgpl;
pub mod naming;
pub mod params;
pub mod runner;

use std::{path::PathBuf, sync::Arc};

use tinypix_core::jobs::BoxFuture;
use tinypix_core::{JobExecutor, JobProgress, JobRequest, PortablePaths, Result, TinyPixError};
use tinypix_infra::ffmpeg::get_ffmpeg_path;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Executor for the 12 `video.*` tools. Registered with the core job queue.
#[derive(Clone)]
pub struct VideoExecutor {
    paths: PortablePaths,
}

impl VideoExecutor {
    pub fn new(paths: PortablePaths) -> Self {
        Self { paths }
    }
}

impl JobExecutor for VideoExecutor {
    fn execute(
        &self,
        request: &JobRequest,
        cancel: CancellationToken,
        progress: mpsc::Sender<JobProgress>,
    ) -> BoxFuture<Result<Option<String>>> {
        let paths = self.paths.clone();
        let request = request.clone();
        Box::pin(async move {
            let inputs: Vec<PathBuf> = request.inputs.iter().map(PathBuf::from).collect();
            // Hard gate: never overwrite an input source file with an output.
            PortablePaths::reject_same_as_inputs(&request.output_dir, &inputs)?;
            let output_dir = PathBuf::from(&request.output_dir);
            let plan = args::build_plan(&request.tool_id, &inputs, &output_dir, &request.params)?;
            args::assert_lgpl_plan(&plan)?;
            if plan.jobs.is_empty() {
                return Ok(None);
            }
            let ffmpeg = get_ffmpeg_path(&paths)?;
            for job in &plan.jobs {
                if cancel.is_cancelled() {
                    return Err(TinyPixError::JobCanceled(request.id.clone()));
                }
                runner::run_ffmpeg(
                    &ffmpeg,
                    job,
                    &request.id,
                    plan.progress_message,
                    cancel.clone(),
                    &progress,
                )
                .await?;
            }
            Ok(plan
                .jobs
                .last()
                .map(|job| job.output.to_string_lossy().to_string()))
        })
    }
}

/// Convenience constructor for the Tauri shell / DI registry.
pub fn video_executor(paths: PortablePaths) -> Arc<dyn JobExecutor> {
    Arc::new(VideoExecutor::new(paths))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executor_requires_portable_flag() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(PortablePaths::from_root(dir.path()).is_err());
        std::fs::write(dir.path().join("portable.flag"), b"").expect("flag");
        let paths = PortablePaths::from_root(dir.path()).expect("portable root");
        let executor = video_executor(paths);
        let _ = executor;
    }
}
