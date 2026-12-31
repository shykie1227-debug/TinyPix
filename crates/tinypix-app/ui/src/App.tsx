import { useEffect } from "react";
import {
  AlertCircle,
  CheckCircle2,
  FolderOpen,
  Image as ImageIcon,
  Moon,
  Play,
  Settings,
  Sun,
  Trash2,
  Video,
  Wrench,
  X,
} from "lucide-react";
import { subscribeJobProgress } from "./services/bridge";
import { mapToolToTopCategory, type TopCategory, useAppStore } from "./store/useAppStore";

const NAV_ITEMS: { id: TopCategory; label: string; icon: typeof ImageIcon }[] = [
  { id: "Image", label: "图片工具", icon: ImageIcon },
  { id: "Video", label: "视频工具", icon: Video },
  { id: "Toolbox", label: "工具箱", icon: Wrench },
  { id: "Settings", label: "设置", icon: Settings },
];

export function App() {
  const {
    tools,
    activeCategory,
    activeToolId,
    selectedFiles,
    outputDir,
    settings,
    engine,
    jobs,
    progressByJob,
    theme,
    notice,
    bootstrap,
    setCategory,
    selectTool,
    addFiles,
    removeFile,
    clearFiles,
    setOutputDir,
    setTheme,
    clearNotice,
    runActiveTool,
    cancelActiveJob,
  } = useAppStore();

  useEffect(() => {
    void bootstrap();
    let unlisten: (() => void) | undefined;
    void subscribeJobProgress((event) => useAppStore.getState().onProgress(event)).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [bootstrap]);

  const categoryTools = tools.filter((t) => mapToolToTopCategory(t) === activeCategory);
  const activeTool = tools.find((t) => t.id === activeToolId) ?? categoryTools[0] ?? null;
  const executableCount = tools.filter((t) => t.executable).length;

  return (
    <div className="app-shell">
      <header className="top-nav" role="banner">
        <div className="brand-group">
          <span className="brand-mark" aria-hidden="true">TP</span>
          <span className="brand-name">TinyPix</span>
        </div>

        <nav className="nav-tabs" role="tablist" aria-label="一级工具分类">
          {NAV_ITEMS.map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={activeCategory === id}
              className="nav-tab"
              onClick={() => setCategory(id)}
            >
              <Icon size={16} aria-hidden="true" />
              <span>{label}</span>
            </button>
          ))}
        </nav>

        <div className="top-actions">
          <span className="engine-badge" title="所有处理均在本机离线完成">
            <CheckCircle2 size={14} aria-hidden="true" />
            <span className="engine-badge-text">
              {engine && "ffmpeg_available" in engine && (engine as { ffmpeg_available?: boolean }).ffmpeg_available
                ? "离线引擎就绪"
                : "离线模式"}
            </span>
          </span>
          <button
            type="button"
            className="icon-btn"
            title={theme === "light" ? "切换为深色主题" : "切换为浅色主题"}
            aria-label={theme === "light" ? "切换为深色主题" : "切换为浅色主题"}
            onClick={() => setTheme(theme === "light" ? "dark" : "light")}
          >
            {theme === "light" ? <Moon size={16} aria-hidden="true" /> : <Sun size={16} aria-hidden="true" />}
          </button>
        </div>
      </header>

      <div className="workspace-grid">
        {/* Left: Files & Tool navigation */}
        <aside className="panel-files" aria-label="工具与文件栏">
          <section>
            <h2 className="section-label">工具列表 ({categoryTools.length})</h2>
            <div className="tool-list" role="list">
              {categoryTools.map((tool) => (
                <button
                  key={tool.id}
                  type="button"
                  role="listitem"
                  aria-current={activeTool?.id === tool.id ? "true" : undefined}
                  className="tool-item"
                  onClick={() => selectTool(tool.id)}
                >
                  <span>{tool.display_name}</span>
                  <span
                    className={`tool-item-dot ${tool.executable ? "ready" : "pending"}`}
                    title={tool.executable ? "后端执行器已就绪" : "UI/辅助入口待补齐"}
                  />
                </button>
              ))}
            </div>
          </section>

          <section>
            <div className="queue-header">
              <h2 className="section-label">输入文件 ({selectedFiles.length})</h2>
              {selectedFiles.length > 0 && (
                <button
                  type="button"
                  className="btn-secondary"
                  title="清空输入文件列表"
                  aria-label="清空输入文件列表"
                  onClick={clearFiles}
                >
                  <Trash2 size={14} aria-hidden="true" />
                </button>
              )}
            </div>
            <div className="drop-card">
              <FolderOpen size={20} aria-hidden="true" />
              <span>拖拽或输入本地路径</span>
              <input
                type="text"
                className="field-input"
                aria-label="添加本地文件路径"
                placeholder="输入路径后按回车添加"
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    const input = e.currentTarget;
                    if (input.value.trim()) {
                      addFiles([input.value.trim()]);
                      input.value = "";
                    }
                  }
                }}
              />
            </div>
            {selectedFiles.map((file) => (
              <div key={file} className="file-item">
                <span className="file-item-name" title={file}>
                  {file}
                </span>
                <button
                  type="button"
                  className="btn-secondary"
                  title={`移除 ${file}`}
                  aria-label={`移除 ${file}`}
                  onClick={() => removeFile(file)}
                >
                  <X size={12} aria-hidden="true" />
                </button>
              </div>
            ))}
          </section>
        </aside>

        {/* Center: Preview / Edit Stage */}
        <main className="panel-stage" aria-label="本地预览与编辑工作台">
          <div className="stage-header">
            <div>
              <h1 className="stage-title">{activeTool?.display_name ?? "TinyPix"}</h1>
              <p className="stage-subtitle">
                完全离线处理 · 原文件只读保护 · 输出写入用户指定目录
              </p>
            </div>
            {activeTool && <span className="template-chip">{activeTool.template}</span>}
          </div>

          {notice && (
            <div className={`infobar ${notice.kind}`} role={notice.kind === "error" ? "alert" : "status"}>
              <AlertCircle size={16} aria-hidden="true" />
              <span style={{ flex: 1 }}>{notice.text}</span>
              <button
                type="button"
                className="btn-secondary"
                title="关闭提示"
                aria-label="关闭提示"
                onClick={clearNotice}
              >
                <X size={12} aria-hidden="true" />
              </button>
            </div>
          )}

          <section className="media-stage" aria-label="本地媒体预览舞台">
            <h2 className="media-stage-title">
              {selectedFiles.length > 0
                ? `已就绪 ${selectedFiles.length} 个本地文件`
                : "添加本地媒体文件以开始处理"}
            </h2>
            <p className="media-stage-desc">
              {activeTool?.executable
                ? "所有处理均在本机离线完成，不会上传任何文件或修改原文件。"
                : "当前为 UI / 设置入口，将在后续批次补齐对应的本地执行引擎。"}
            </p>
          </section>

          <div className="stage-meta-row">
            <div className="info-card">
              <span className="info-card-label">工具目录</span>
              <strong className="info-card-value">{tools.length}</strong>
            </div>
            <div className="info-card">
              <span className="info-card-label">已接入执行器</span>
              <strong className="info-card-value">{executableCount}</strong>
            </div>
            <div className="info-card">
              <span className="info-card-label">便携根目录</span>
              <strong className="info-card-value">{settings?.portable_root ?? "—"}</strong>
            </div>
          </div>
        </main>

        {/* Right: Parameters & Primary Action */}
        <aside className="panel-params" aria-label="参数与输出栏">
          <h2 className="section-label">输出设置</h2>
          <div className="param-group">
            <label className="field-label">
              <span>输出目录（必填，不可与原文件相同）</span>
              <input
                type="text"
                className="field-input"
                placeholder="例如 D:\TinyPixOutput"
                value={outputDir}
                onChange={(e) => setOutputDir(e.target.value)}
              />
            </label>
          </div>

          <button
            type="button"
            className="btn-primary"
            disabled={!activeTool}
            onClick={() => void runActiveTool()}
          >
            <Play size={16} aria-hidden="true" />
            <span>开始处理</span>
          </button>
        </aside>
      </div>

      {/* Bottom: Task Queue */}
      <footer className="task-queue" aria-label="任务队列">
        <div className="queue-header">
          <span>任务队列（{jobs.length}）</span>
          <span className="section-label">Ctrl+J 切换 · 失败隔离 · 可随时取消</span>
        </div>
        {jobs.length === 0 ? (
          <div className="section-label">暂无运行中或历史任务</div>
        ) : (
          <div className="queue-list">
            {jobs.slice(0, 5).map((job) => {
              const p = progressByJob[job.request.id];
              const status = p ? p.status : job.status;
              const pct = p ? Math.round(p.percent) : status === "succeeded" ? 100 : 0;
              return (
                <div key={job.request.id} className="queue-item">
                  <span>
                    {job.request.tool_id} · {status}
                  </span>
                  <div className="progress-track" aria-label={`进度 ${pct}%`}>
                    <div className="progress-fill" style={{ width: `${pct}%` }} />
                  </div>
                  {status === "running" || status === "queued" ? (
                    <button
                      type="button"
                      className="btn-danger"
                      aria-label={`取消任务 ${job.request.id}`}
                      onClick={() => void cancelActiveJob(job.request.id)}
                    >
                      取消
                    </button>
                  ) : (
                    <span>{pct}%</span>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </footer>
    </div>
  );
}
