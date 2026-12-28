//! Typed command payloads and pure command handlers for the Tauri IPC shell.
//!
//! Every payload derives `ts_rs::TS` so the frontend bindings are generated,
//! never hand-written. Handlers take `&AppServices` and explicit command structs;
//! no global state, no local HTTP service, no `portable.flag` boundary bypass.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tinypix_core::{Config, JobRecord, JobRequest, JobStatus, PortablePaths, Result, TinyPixError};
use tinypix_infra::ffmpeg;

use crate::{router::ROUTER_TOOLS, state::AppServices};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct ToolView {
    pub id: String,
    pub display_name: String,
    pub category: String,
    pub template: String,
    pub batch: bool,
    pub workload: String,
    /// True only for the 40 tools that have a Rust executor.
    pub executable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct SubmitJobCommand {
    pub tool_id: String,
    pub inputs: Vec<String>,
    pub output_dir: String,
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct CancelJobCommand {
    pub job_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct UpdateSettingsCommand {
    pub max_concurrent_jobs: usize,
    pub preview_cache_ttl_secs: u64,
    pub output_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct EngineStatusView {
    pub portable_root: String,
    pub ffmpeg_engine: bool,
    pub ffprobe_engine: bool,
    pub pdfium_engine: bool,
    pub onnx_engine: bool,
    pub router_tools: usize,
}

/// All 50 frozen catalog entries; the 10 UI/settings entries are visible but not executable.
pub fn list_tools() -> Vec<ToolView> {
    tinypix_core::tools::all()
        .iter()
        .map(|tool| ToolView {
            id: tool.id.clone(),
            display_name: tool.display_name.clone(),
            category: format!("{:?}", tool.category),
            template: format!("{:?}", tool.template),
            batch: tool.batch,
            workload: format!("{:?}", tool.workload),
            executable: ROUTER_TOOLS.contains(&tool.id.as_str()),
        })
        .collect()
}

pub fn submit_job(services: &AppServices, command: SubmitJobCommand) -> Result<JobRecord> {
    if !ROUTER_TOOLS.contains(&command.tool_id.as_str()) {
        return Err(TinyPixError::UnsupportedTool(format!(
            "{}（UI/设置入口或未实现工具）",
            command.tool_id
        )));
    }
    let request = JobRequest::new(
        command.tool_id,
        command.inputs,
        command.output_dir,
        command.params,
    )?;
    let inputs: Vec<PathBuf> = request.inputs.iter().map(PathBuf::from).collect();
    PortablePaths::reject_same_as_inputs(&request.output_dir, &inputs)?;
    let record = tinypix_infra::HistoryRepository::new_record(request.clone(), JobStatus::Queued);
    services.history.upsert(&record)?;
    services.queue.enqueue(request)?;
    Ok(record)
}

pub fn cancel_job(services: &AppServices, command: CancelJobCommand) -> Result<bool> {
    let canceled = services.queue.cancel(&command.job_id)?;
    if canceled {
        if let Some(mut record) = services.history.get(&command.job_id)? {
            record.status = JobStatus::Canceled;
            services.history.upsert(&record)?;
        }
    }
    Ok(canceled)
}

pub fn get_settings(services: &AppServices) -> Result<Config> {
    services.config()
}

/// Persist atomically; concurrency changes take effect on the next launch
/// because the bounded queue is built once during `bootstrap`.
pub fn update_settings(services: &AppServices, command: UpdateSettingsCommand) -> Result<Config> {
    let mut config = services.config()?;
    config.max_concurrent_jobs = command.max_concurrent_jobs;
    config.preview_cache_ttl_secs = command.preview_cache_ttl_secs;
    config.output_dir = command.output_dir.map(PathBuf::from);
    config.validate()?;
    services.settings.save(&config)?;
    Ok(config)
}

pub fn list_history(services: &AppServices, limit: usize) -> Result<Vec<JobRecord>> {
    services.history.list_recent(limit.clamp(1, 500))
}

/// Prune expired local preview cache entries; never touches source media.
pub fn clear_cache(services: &AppServices) -> Result<usize> {
    services.cache.prune()
}

/// Settings "offline engines & licenses" surface: read-only presence checks,
/// no extraction, no version command, no downloads.
pub fn engine_status(services: &AppServices) -> Result<EngineStatusView> {
    let engines = services.paths.engines_dir();
    let (ffmpeg_name, ffprobe_name, pdfium_name, onnx_name) = if cfg!(target_os = "windows") {
        ("ffmpeg.exe", "ffprobe.exe", "pdfium.dll", "onnxruntime.dll")
    } else if cfg!(target_os = "macos") {
        (
            "ffmpeg",
            "ffprobe",
            "libpdfium.dylib",
            "libonnxruntime.dylib",
        )
    } else {
        ("ffmpeg", "ffprobe", "libpdfium.so", "libonnxruntime.so")
    };
    Ok(EngineStatusView {
        portable_root: services.paths.root().display().to_string(),
        ffmpeg_engine: engines.join(ffmpeg_name).is_file(),
        ffprobe_engine: engines.join(ffprobe_name).is_file(),
        pdfium_engine: engines.join(pdfium_name).is_file(),
        onnx_engine: engines.join(onnx_name).is_file(),
        router_tools: ROUTER_TOOLS.len(),
    })
}

/// Settings "cache cleanup" also removes the SHA-256 verified embedded engine cache.
pub fn clear_engine_cache(services: &AppServices) -> Result<()> {
    ffmpeg::clear_media_engine_cache(&services.paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppServices;
    use tinypix_core::PortablePaths;

    fn services() -> (tempfile::TempDir, AppServices) {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("portable.flag"), b"").expect("flag");
        let paths = PortablePaths::from_root(dir.path()).expect("paths");
        let services = AppServices::bootstrap(paths).expect("bootstrap");
        (dir, services)
    }

    #[tokio::test]
    async fn list_tools_reports_50_entries_and_40_executable() {
        let (_dir, services) = services();
        let tools = list_tools();
        assert_eq!(tools.len(), 50);
        assert_eq!(tools.iter().filter(|t| t.executable).count(), 40);
        let settings = tools
            .iter()
            .find(|t| t.id == "settings.general")
            .expect("settings");
        assert!(!settings.executable);
        let _ = services;
    }

    #[tokio::test]
    async fn submit_job_persists_and_enqueues_then_cancel_updates_history() {
        let (_dir, services) = services();
        let record = submit_job(
            &services,
            SubmitJobCommand {
                tool_id: "video.convert".into(),
                inputs: vec!["input.mp4".into()],
                output_dir: "out".into(),
                params: serde_json::json!({}),
            },
        )
        .expect("submit");
        assert_eq!(record.status, JobStatus::Queued);
        assert!(
            services
                .queue
                .is_known(&record.request.id)
                .expect("is_known")
        );
        assert_eq!(list_history(&services, 10).expect("history").len(), 1);
        let canceled = cancel_job(
            &services,
            CancelJobCommand {
                job_id: record.request.id.clone(),
            },
        )
        .expect("cancel");
        assert!(canceled);
        let stored = services
            .history
            .get(&record.request.id)
            .expect("get")
            .expect("record");
        assert_eq!(stored.status, JobStatus::Canceled);
    }

    #[tokio::test]
    async fn submit_job_rejects_ui_entry_and_same_output_as_input() {
        let (_dir, services) = services();
        let ui = submit_job(
            &services,
            SubmitJobCommand {
                tool_id: "settings.general".into(),
                inputs: vec![],
                output_dir: "out".into(),
                params: serde_json::json!({}),
            },
        );
        assert!(matches!(ui, Err(TinyPixError::UnsupportedTool(_))));
        let same = submit_job(
            &services,
            SubmitJobCommand {
                tool_id: "video.convert".into(),
                inputs: vec!["same".into()],
                output_dir: "same".into(),
                params: serde_json::json!({}),
            },
        );
        assert!(matches!(same, Err(TinyPixError::PortableBoundary(_))));
    }

    #[tokio::test]
    async fn settings_round_trip_and_engine_status_are_read_only() {
        let (_dir, services) = services();
        let updated = update_settings(
            &services,
            UpdateSettingsCommand {
                max_concurrent_jobs: 4,
                preview_cache_ttl_secs: 3600,
                output_dir: None,
            },
        )
        .expect("update");
        assert_eq!(updated.max_concurrent_jobs, 4);
        assert_eq!(get_settings(&services).expect("get").max_concurrent_jobs, 4);
        let bad = update_settings(
            &services,
            UpdateSettingsCommand {
                max_concurrent_jobs: 99,
                preview_cache_ttl_secs: 3600,
                output_dir: None,
            },
        );
        assert!(bad.is_err());
        let status = engine_status(&services).expect("status");
        assert_eq!(status.router_tools, 40);
        assert!(!status.ffmpeg_engine);
        assert_eq!(clear_cache(&services).expect("prune"), 0);
        clear_engine_cache(&services).expect("engine cache cleanup");
    }
}
