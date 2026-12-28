//! Async FFmpeg process runner with incremental `time=` progress and cancellation.
//!
//! Uses mature `tokio::process`, `tokio::io::BufReader`, and the existing
//! `tinypix_infra::ffmpeg::parse_progress` parser; never writes to source files.

use std::{path::Path, process::Stdio};

use tinypix_core::{JobProgress, JobStatus, Result, TinyPixError};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    sync::mpsc,
};
use tokio_util::sync::CancellationToken;
use tracing::debug;

use crate::args::EncodeJob;

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let prefix: String = text.chars().take(max).collect();
    format!("{prefix} …(已截断)")
}

pub async fn run_ffmpeg(
    ffmpeg: &Path,
    job: &EncodeJob,
    job_id: &str,
    message: &str,
    cancel: CancellationToken,
    progress: &mpsc::Sender<JobProgress>,
) -> Result<()> {
    debug!(?job.args, "spawning ffmpeg");
    let mut child = Command::new(ffmpeg)
        .args(&job.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|err| TinyPixError::JobFailed(format!("媒体引擎无法启动: {err}")))?;

    let mut stderr_reader = BufReader::new(
        child
            .stderr
            .take()
            .ok_or_else(|| TinyPixError::JobFailed("无法读取媒体引擎 stderr".into()))?,
    );
    let mut stderr_text = String::new();
    let mut line = String::new();

    let read_result = tokio::select! {
        _ = cancel.cancelled() => {
            let _ = child.kill().await;
            return Err(TinyPixError::JobCanceled(job_id.to_string()));
        }
        result = async {
            loop {
                line.clear();
                if stderr_reader.read_line(&mut line).await? == 0 {
                    break;
                }
                if stderr_text.len() < 8_000 {
                    stderr_text.push_str(&line);
                }
                // FFmpeg writes carriage-return separated status updates.
                for segment in line.split(['\r', '\n']) {
                    if let (Some(current), Some(total)) =
                        (tinypix_infra::ffmpeg::parse_progress(segment), job.duration_secs)
                    {
                        if total > 0.0 {
                            let percent = ((current / total) * 100.0).clamp(0.0, 99.0) as u8;
                            let _ = progress.send(JobProgress {
                                job_id: job_id.to_string(),
                                status: JobStatus::Running,
                                percent,
                                message: message.to_string(),
                            }).await;
                        }
                    }
                }
            }
            Ok::<(), std::io::Error>(())
        } => result,
    };
    read_result.map_err(|err| TinyPixError::JobFailed(format!("读取媒体引擎输出失败: {err}")))?;

    let status = tokio::select! {
        _ = cancel.cancelled() => {
            let _ = child.kill().await;
            return Err(TinyPixError::JobCanceled(job_id.to_string()));
        }
        result = child.wait() => result.map_err(|err| TinyPixError::JobFailed(format!("等待媒体引擎失败: {err}")))?,
    };
    if !status.success() {
        return Err(TinyPixError::JobFailed(format!(
            "媒体引擎返回非零退出码 {status}。{}",
            truncate(&stderr_text, 2000)
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_long_stderr() {
        assert_eq!(truncate("short", 10), "short");
        let long = "x".repeat(50);
        let result = truncate(&long, 10);
        assert!(result.ends_with("…(已截断)"));
        assert_eq!(result.chars().take(10).collect::<String>(), "x".repeat(10));
    }
}
