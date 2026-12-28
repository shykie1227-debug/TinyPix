// Typed client for the P6b Tauri 2 command shims.
// Types come from ts-rs generated bindings; the WebView never opens a socket.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type { ToolView } from "../../tinypix-ipc/bindings/ToolView";
import type { SubmitJobCommand } from "../../tinypix-ipc/bindings/SubmitJobCommand";
import type { CancelJobCommand } from "../../tinypix-ipc/bindings/CancelJobCommand";
import type { UpdateSettingsCommand } from "../../tinypix-ipc/bindings/UpdateSettingsCommand";
import type { EngineStatusView } from "../../tinypix-ipc/bindings/EngineStatusView";
import type { Config } from "../../tinypix-core/bindings/Config";
import type { JobRecord } from "../../tinypix-core/bindings/JobRecord";
import type { JobProgress } from "../../tinypix-core/bindings/JobProgress";

export type {
  ToolView,
  SubmitJobCommand,
  CancelJobCommand,
  UpdateSettingsCommand,
  EngineStatusView,
  Config,
  JobRecord,
  JobProgress,
};

export const listTools = (): Promise<ToolView[]> => invoke<ToolView[]>("list_tools");
export const submitJob = (command: SubmitJobCommand): Promise<JobRecord> =>
  invoke<JobRecord>("submit_job", { command });
export const cancelJob = (command: CancelJobCommand): Promise<boolean> =>
  invoke<boolean>("cancel_job", { command });
export const getSettings = (): Promise<Config> => invoke<Config>("get_settings");
export const updateSettings = (command: UpdateSettingsCommand): Promise<Config> =>
  invoke<Config>("update_settings", { command });
export const listHistory = (limit: number): Promise<JobRecord[]> =>
  invoke<JobRecord[]>("list_history", { limit });
export const clearCache = (): Promise<number> => invoke<number>("clear_cache");
export const clearEngineCache = (): Promise<void> => invoke<void>("clear_engine_cache");
export const engineStatus = (): Promise<EngineStatusView> =>
  invoke<EngineStatusView>("engine_status");

/** Subscribe to the single progress stream forwarded by AppServices. */
export const onJobProgress = (handler: (event: JobProgress) => void) =>
  listen<JobProgress>("job_progress", ({ payload }) => handler(payload));
