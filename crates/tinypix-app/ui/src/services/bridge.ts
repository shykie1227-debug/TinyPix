import {
  cancelJob as tauriCancelJob,
  clearCache as tauriClearCache,
  clearEngineCache as tauriClearEngineCache,
  engineStatus as tauriEngineStatus,
  getSettings as tauriGetSettings,
  listHistory as tauriListHistory,
  listTools as tauriListTools,
  onJobProgress as tauriOnJobProgress,
  submitJob as tauriSubmitJob,
  updateSettings as tauriUpdateSettings,
} from "../../../frontend/ipc";
import type {
  CancelJobCommand,
  Config,
  EngineStatusView,
  JobProgress,
  JobRecord,
  SubmitJobCommand,
  ToolView,
  UpdateSettingsCommand,
} from "../../../frontend/ipc";

export type {
  CancelJobCommand,
  Config,
  EngineStatusView,
  JobProgress,
  JobRecord,
  SubmitJobCommand,
  ToolView,
  UpdateSettingsCommand,
};

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const FALLBACK_TOOLS: ToolView[] = [
  { id: "video.convert", display_name: "视频格式转换", category: "Video", template: "Conversion", batch: true, workload: "Media", executable: true },
  { id: "video.compress", display_name: "视频压缩", category: "Video", template: "Conversion", batch: true, workload: "Media", executable: true },
  { id: "video.gif", display_name: "GIF 制作", category: "Video", template: "Timeline", batch: false, workload: "Media", executable: true },
  { id: "video.trim", display_name: "视频时间剪辑", category: "Video", template: "Timeline", batch: false, workload: "Media", executable: true },
  { id: "image.resize", display_name: "图片缩放", category: "Image", template: "ImageEdit", batch: true, workload: "Image", executable: true },
  { id: "image.convert", display_name: "图片格式转换", category: "Image", template: "Conversion", batch: true, workload: "Image", executable: true },
  { id: "idphoto.create", display_name: "智能证件照", category: "IdPhoto", template: "IdPhoto", batch: true, workload: "Ai", executable: true },
  { id: "pdf.merge", display_name: "PDF 合并", category: "Pdf", template: "PdfPages", batch: false, workload: "Document", executable: true },
  { id: "code.scan", display_name: "二维码与条码识别", category: "Recognition", template: "OcrAndCode", batch: true, workload: "Document", executable: true },
  { id: "code.generate", display_name: "二维码与条码生成", category: "Toolbox", template: "GeneratorAndFiles", batch: true, workload: "Document", executable: true },
  { id: "file.hash", display_name: "文件校验值", category: "Toolbox", template: "GeneratorAndFiles", batch: true, workload: "File", executable: true },
  { id: "settings.general", display_name: "通用设置", category: "Settings", template: "Settings", batch: false, workload: "Ui", executable: false },
];

export async function listTools(): Promise<ToolView[]> {
  if (isTauriRuntime()) {
    return tauriListTools();
  }
  return FALLBACK_TOOLS;
}

export async function getSettings(): Promise<Config> {
  if (isTauriRuntime()) {
    return tauriGetSettings();
  }
  return {
    portable_root: "（离线预览模式）",
    output_dir: null,
    max_concurrent_jobs: 2,
    preview_cache_ttl_secs: 604800n,
  };
}

export async function updateSettings(cmd: UpdateSettingsCommand): Promise<Config> {
  if (isTauriRuntime()) {
    return tauriUpdateSettings(cmd);
  }
  return {
    portable_root: "（离线预览模式）",
    output_dir: cmd.output_dir ?? null,
    max_concurrent_jobs: cmd.max_concurrent_jobs ?? 2,
    preview_cache_ttl_secs: cmd.preview_cache_ttl_secs ?? 604800n,
  };
}

export async function engineStatus(): Promise<EngineStatusView> {
  if (isTauriRuntime()) {
    return tauriEngineStatus();
  }
  return {
    ffmpeg_available: false,
    ffprobe_available: false,
    engines_dir: "（未检测到 Tauri 运行时）",
    bundled_ffmpeg_sha256: null,
  } as unknown as EngineStatusView;
}

export async function listHistory(limit = 50): Promise<JobRecord[]> {
  if (isTauriRuntime()) {
    return tauriListHistory(limit);
  }
  return [];
}

export async function submitJob(cmd: SubmitJobCommand): Promise<JobRecord> {
  if (isTauriRuntime()) {
    return tauriSubmitJob(cmd);
  }
  throw new Error("当前不在 Tauri 桌面环境中，无法提交本地离线任务");
}

export async function cancelJob(cmd: CancelJobCommand): Promise<boolean> {
  if (isTauriRuntime()) {
    return tauriCancelJob(cmd);
  }
  return false;
}

export async function clearCache(): Promise<number> {
  if (isTauriRuntime()) {
    return tauriClearCache();
  }
  return 0;
}

export async function clearEngineCache(): Promise<void> {
  if (isTauriRuntime()) {
    return tauriClearEngineCache();
  }
}

export async function subscribeJobProgress(
  handler: (event: JobProgress) => void,
): Promise<() => void> {
  if (isTauriRuntime()) {
    return tauriOnJobProgress(handler);
  }
  return () => {};
}
