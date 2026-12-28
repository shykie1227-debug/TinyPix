// Offline shell bootstrap: only Tauri's local IPC is used, never fetch().
const invoke = window.__TAURI_INTERNALS__?.invoke;
const setText = (id, value) => {
  const node = document.getElementById(id);
  if (node) node.textContent = value;
};

async function bootstrap() {
  if (!invoke) {
    setText("status", "非 Tauri 环境：本地预览模式");
    return;
  }
  try {
    const tools = await invoke("list_tools");
    const executable = tools.filter((tool) => tool.executable);
    setText("tool-count", String(tools.length));
    setText("executable-count", String(executable.length));
    const status = await invoke("engine_status");
    setText("portable-root", status.portable_root);
    const engines = status.ffmpeg_engine && status.ffprobe_engine;
    setText("engine", engines ? "离线引擎就绪" : "离线引擎待随包");
    setText("status", `就绪 · ${executable.length}/${tools.length} 工具可执行`);
  } catch (error) {
    setText("status", `启动失败：${String(error)}`);
  }
}

void bootstrap();
