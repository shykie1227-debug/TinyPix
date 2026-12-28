//! Thin Tauri 2 command shims over the pure-Rust `tinypix-ipc` handlers.
//!
//! No business logic lives here: each command takes explicit typed arguments
//! and maps `TinyPixError` into a serializable `String` for the WebView.

use tauri::State;
use tinypix_core::{Config, JobRecord, TinyPixError};
use tinypix_ipc::{
    AppServices, CancelJobCommand, EngineStatusView, SubmitJobCommand, ToolView,
    UpdateSettingsCommand,
};

type CommandResult<T> = std::result::Result<T, String>;

fn fail(err: TinyPixError) -> String {
    err.to_string()
}

#[tauri::command]
pub fn list_tools() -> Vec<ToolView> {
    tinypix_ipc::list_tools()
}

#[tauri::command]
pub fn submit_job(
    state: State<'_, AppServices>,
    command: SubmitJobCommand,
) -> CommandResult<JobRecord> {
    tinypix_ipc::submit_job(state.inner(), command).map_err(fail)
}

#[tauri::command]
pub fn cancel_job(state: State<'_, AppServices>, command: CancelJobCommand) -> CommandResult<bool> {
    tinypix_ipc::cancel_job(state.inner(), command).map_err(fail)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppServices>) -> CommandResult<Config> {
    tinypix_ipc::get_settings(state.inner()).map_err(fail)
}

#[tauri::command]
pub fn update_settings(
    state: State<'_, AppServices>,
    command: UpdateSettingsCommand,
) -> CommandResult<Config> {
    tinypix_ipc::update_settings(state.inner(), command).map_err(fail)
}

#[tauri::command]
pub fn list_history(state: State<'_, AppServices>, limit: usize) -> CommandResult<Vec<JobRecord>> {
    tinypix_ipc::list_history(state.inner(), limit).map_err(fail)
}

#[tauri::command]
pub fn clear_cache(state: State<'_, AppServices>) -> CommandResult<usize> {
    tinypix_ipc::clear_cache(state.inner()).map_err(fail)
}

#[tauri::command]
pub fn clear_engine_cache(state: State<'_, AppServices>) -> CommandResult<()> {
    tinypix_ipc::clear_engine_cache(state.inner()).map_err(fail)
}

#[tauri::command]
pub fn engine_status(state: State<'_, AppServices>) -> CommandResult<EngineStatusView> {
    tinypix_ipc::engine_status(state.inner()).map_err(fail)
}
