//! P6a — typed IPC layer for the Tauri 2 shell.
//!
//! Mature crates only: `serde` / `ts-rs` for generated bindings, `tokio` for
//! the bounded queue, `rusqlite` (via `tinypix-infra`) for history. This crate
//! has no WebView dependency so the composition root and all command handlers
//! are testable on any platform; the Tauri `#[tauri::command]` shims are thin
//! wrappers over `commands::*`.
//!
//! No network, no crash reporting, no panicking unwraps.

pub mod commands;
pub mod router;
pub mod state;

pub use commands::{
    CancelJobCommand, EngineStatusView, SubmitJobCommand, ToolView, UpdateSettingsCommand,
    cancel_job, clear_cache, clear_engine_cache, engine_status, get_settings, list_history,
    list_tools, submit_job, update_settings,
};
pub use router::{ExecutorRouter, ROUTER_TOOLS};
pub use state::{AppServices, forward_progress};
