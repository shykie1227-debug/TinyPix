//! P6b — offline Tauri 2 shell for the Rust rewrite.
//!
//! Composition root: fail-fast `portable.flag` resolution → local logs →
//! `AppServices::bootstrap` (settings / history / cache / 40-tool router /
//! bounded queue / resume) → managed state → `job_progress` event forwarder.
//! No dev server, no updater, no remote URLs, no crash reporting.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use std::{path::Path, sync::Arc};

use tauri::{Emitter, Manager};
use tinypix_core::{PortablePaths, Result, TinyPixError};
use tinypix_infra::logging;
use tinypix_ipc::{AppServices, forward_progress};

/// Portable root is the directory next to the executable; `portable.flag` is
/// validated by `PortablePaths::from_root`, never by an environment fallback.
pub fn portable_root_from_exe(exe: &Path) -> Result<PortablePaths> {
    let dir = exe
        .parent()
        .ok_or_else(|| TinyPixError::PortableBoundary("无法定位可执行文件所在便携目录".into()))?;
    PortablePaths::from_root(dir)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::list_tools,
            commands::submit_job,
            commands::cancel_job,
            commands::get_settings,
            commands::update_settings,
            commands::list_history,
            commands::clear_cache,
            commands::clear_engine_cache,
            commands::engine_status,
        ])
        .setup(|app| {
            let exe = std::env::current_exe().map_err(std::io::Error::other)?;
            let paths = portable_root_from_exe(&exe).map_err(std::io::Error::other)?;
            // Keep the non-blocking log guard alive for the process lifetime.
            let guard = logging::init_logs(&paths).map_err(std::io::Error::other)?;
            app.manage(guard);

            let services = AppServices::bootstrap(paths).map_err(std::io::Error::other)?;
            let history = Arc::clone(&services.history);
            let progress = services.take_progress_receiver();
            app.manage(services);
            if let Some(rx) = progress {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(forward_progress(rx, history, move |event| {
                    let _ = handle.emit("job_progress", event);
                }));
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("TinyPix 启动失败");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_root_requires_flag_next_to_exe() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fake_exe = dir.path().join("tinypix-app.exe");
        assert!(portable_root_from_exe(&fake_exe).is_err());
        std::fs::write(dir.path().join("portable.flag"), b"").expect("flag");
        let paths = portable_root_from_exe(&fake_exe).expect("portable root");
        assert_eq!(paths.root(), dir.path());
    }
}
