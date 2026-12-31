import { create } from "zustand";
import type { Config, EngineStatusView, JobProgress, JobRecord, ToolView } from "../services/bridge";
import * as bridge from "../services/bridge";

export type TopCategory = "Image" | "Video" | "Toolbox" | "Settings";
export type ThemeMode = "light" | "dark";

export interface AppState {
  tools: ToolView[];
  activeCategory: TopCategory;
  activeToolId: string;
  selectedFiles: string[];
  outputDir: string;
  params: Record<string, string | number | boolean>;
  settings: Config | null;
  engine: EngineStatusView | null;
  jobs: JobRecord[];
  progressByJob: Record<string, JobProgress>;
  theme: ThemeMode;
  notice: { kind: "info" | "error" | "success"; text: string } | null;
  loading: boolean;

  bootstrap: () => Promise<void>;
  setCategory: (category: TopCategory) => void;
  selectTool: (toolId: string) => void;
  addFiles: (paths: string[]) => void;
  removeFile: (path: string) => void;
  clearFiles: () => void;
  setOutputDir: (dir: string) => void;
  setParam: (key: string, value: string | number | boolean) => void;
  setTheme: (theme: ThemeMode) => void;
  clearNotice: () => void;
  runActiveTool: () => Promise<void>;
  cancelActiveJob: (jobId: string) => Promise<void>;
  refreshHistory: () => Promise<void>;
  onProgress: (event: JobProgress) => void;
}

export function mapToolToTopCategory(tool: ToolView): TopCategory {
  if (tool.category === "Image" || tool.category === "IdPhoto") return "Image";
  if (tool.category === "Video") return "Video";
  if (tool.category === "Settings") return "Settings";
  return "Toolbox";
}

export const useAppStore = create<AppState>((set, get) => ({
  tools: [],
  activeCategory: "Video",
  activeToolId: "video.convert",
  selectedFiles: [],
  outputDir: "",
  params: {},
  settings: null,
  engine: null,
  jobs: [],
  progressByJob: {},
  theme: "light",
  notice: null,
  loading: false,

  bootstrap: async () => {
    set({ loading: true });
    try {
      const [tools, settings, engine, jobs] = await Promise.all([
        bridge.listTools(),
        bridge.getSettings(),
        bridge.engineStatus(),
        bridge.listHistory(50),
      ]);
      const firstTool =
        tools.find((t) => mapToolToTopCategory(t) === get().activeCategory) ?? tools[0];
      set({
        tools,
        settings,
        engine,
        jobs,
        outputDir: settings.output_dir ?? "",
        activeToolId: firstTool ? firstTool.id : "video.convert",
        loading: false,
      });
    } catch (err) {
      set({
        loading: false,
        notice: { kind: "error", text: err instanceof Error ? err.message : String(err) },
      });
    }
  },

  setCategory: (category) => {
    const tools = get().tools;
    const first = tools.find((t) => mapToolToTopCategory(t) === category);
    set({
      activeCategory: category,
      activeToolId: first ? first.id : get().activeToolId,
      params: {},
      notice: null,
    });
  },

  selectTool: (toolId) => {
    set({ activeToolId: toolId, params: {}, notice: null });
  },

  addFiles: (paths) => {
    const current = new Set(get().selectedFiles);
    for (const p of paths) {
      const trimmed = p.trim();
      if (trimmed) current.add(trimmed);
    }
    set({ selectedFiles: Array.from(current), notice: null });
  },

  removeFile: (path) => {
    set({ selectedFiles: get().selectedFiles.filter((f) => f !== path) });
  },

  clearFiles: () => set({ selectedFiles: [] }),

  setOutputDir: (dir) => set({ outputDir: dir }),

  setParam: (key, value) => set({ params: { ...get().params, [key]: value } }),

  setTheme: (theme) => {
    if (typeof document !== "undefined") {
      document.documentElement.dataset.theme = theme;
    }
    set({ theme });
  },

  clearNotice: () => set({ notice: null }),

  runActiveTool: async () => {
    const { activeToolId, selectedFiles, outputDir, params, tools } = get();
    const tool = tools.find((t) => t.id === activeToolId);
    if (!tool) {
      set({ notice: { kind: "error", text: "未找到当前选择的工具" } });
      return;
    }
    if (!tool.executable) {
      set({ notice: { kind: "info", text: "该入口正在补齐本地执行引擎，暂不可提交批处理任务" } });
      return;
    }
    if (!outputDir.trim()) {
      set({ notice: { kind: "error", text: "请先指定输出目录（输出路径不得覆盖原文件）" } });
      return;
    }
    try {
      const record = await bridge.submitJob({
        tool_id: activeToolId,
        inputs: selectedFiles,
        output_dir: outputDir.trim(),
        params,
      });
      set({
        jobs: [record, ...get().jobs],
        notice: { kind: "success", text: `已加入任务队列：${tool.display_name}` },
      });
    } catch (err) {
      set({
        notice: { kind: "error", text: err instanceof Error ? err.message : String(err) },
      });
    }
  },

  cancelActiveJob: async (jobId) => {
    try {
      await bridge.cancelJob({ job_id: jobId });
      await get().refreshHistory();
      set({ notice: { kind: "info", text: "已请求取消任务" } });
    } catch (err) {
      set({
        notice: { kind: "error", text: err instanceof Error ? err.message : String(err) },
      });
    }
  },

  refreshHistory: async () => {
    try {
      const jobs = await bridge.listHistory(50);
      set({ jobs });
    } catch (err) {
      set({
        notice: { kind: "error", text: err instanceof Error ? err.message : String(err) },
      });
    }
  },

  onProgress: (event) => {
    set({
      progressByJob: {
        ...get().progressByJob,
        [event.job_id]: event,
      },
    });
  },
}));
