# TinyPix Rust 全面重构 · P5b 码 / 文件 / 录屏 6 工具

日期：2026-12-28
分支：`codex/rust-full-rewrite`

## 📋 阶段档案

- **目标**：平移 C# oracle `src/TinyPix.Media/Tools/` 与 `src/TinyPix.Media/Capture/` 的 6 个工具，统一码制实现、流式哈希、批量改名语义与录屏冻结参数。
- **新增 crate**：`crates/tinypix-media-tools`，实现 `ToolboxExecutor`（`JobExecutor`）。
- **成熟依赖**：`rxing 0.9`（ZXing 的 Rust 移植，替代 ZXing.Net，编码/解码同库）、`sha2`、`md-5`、`image 0.25`、`time 0.3.47`、`atomicwrites`、`lopdf`（复用 P5a 的 PDF 栅格化能力做「码识别」PDF 输入）、`windows 0.61`（仅 `cfg(windows)` 的 WGC/D3D11 预检占位）。
- **默认假设**：Windows WGC + Media Foundation 录屏引擎尚未接线，当前以冻结错误码显式拒绝，不伪造成功产物；Windows VM 的 H.264 编码器与运行时 oracle 快照待补采。

## 一、模块划分

| 文件 | 职责 | 平移来源 |
|---|---|---|
| `src/codes.rs` | 6 码制（QR / EAN-13 / EAN-8 / Code128 / Code39 / UPC-A）生成与识别、纠错等级、512 默认尺寸、边距模块数、50 结果上限、4096 长边、1000 批量上限、冻结输出名 | `CodeGenerateHandler.cs`、`CodeScanHandler.cs` |
| `src/files.rs` | 1 MiB 流式 SHA-256 / MD5 与期望值比对、`已整理_` 批量改名模板、媒体信息读取与输出清理 | `FileRenameHandler.cs`、`FileHashHandler.cs`、`FileMetadataHandler.cs` |
| `src/capture.rs` | `screen`/`window`/`region` 目标解析、1920×1080 / 30 fps profile 冻结、`h264_preflight()` 与「此电脑缺少可用的 Windows H.264 编码器」硬门禁 | `CaptureRecordHandler.cs` |
| `src/lib.rs` | `TOOLBOX_TOOLS` 6 工具、`ToolboxExecutor`、参数校验/进度/取消与错误码 | 各 handler |

## 二、冻结工具与等价规则

| 工具 | 输出语义 | 关键门禁 |
|---|---|---|
| `code.generate` | `二维码_` / `条码_` 前缀 PNG，支持手动内容与 UTF-8 TXT 批量 | 6 码制、512 默认边长、4/10 模块静区、无文件输入合法 |
| `code.scan` | `_码识别.txt` 汇总 | 多码识别、50 结果上限、4096 长边缩放、PDF 页经随包 PDFium 栅格化 |
| `file.rename` | `已整理_` 前缀批量副本 | 模板/序号、原子写、原文件只读 |
| `file.hash` | SHA256 / MD5 文本 | 1 MiB 缓冲流式读取，可选期望值校验 |
| `file.metadata` | 结构化媒体信息 | 只读探测，不写源文件 |
| `capture.record` | 录屏输出 | 冻结 profile/target；非 Windows 或缺少编码器返回冻结错误，Windows 侧引擎未接线返回 `capture.record.engine-unavailable` |

**核心层联动**：`tinypix-core/src/jobs.rs` 的 `JobRequest::new` 增加冻结目录豁免
`EMPTY_INPUT_TOOLS = ["code.generate", "capture.record"]`（前者手动内容/TXT 批量、后者屏幕目标本就无文件输入），
其余 48 个工具仍强制至少一个输入文件；本行为先补 TDD 断言再实现。

## 三、红线与验证

- `rxing` 禁用默认特性并开启 `encoding_rs`，避免引入网络/远程字体/额外运行时服务；hints 用 `HashSet<BarcodeFormat>` 与字符串 `Margin` 匹配 crate 实际 API。
- 输出经 `reject_same_as_inputs` / `ensure_within_allowed`，原子落盘；新 crate 0 `.unwrap()`、0 `unsafe`、0 网络/遥测客户端。
- `time` 打开 `macros` / `local-offset` / `formatting` 特性，仅用于本地时间戳命名，不产生外部请求。

| 门禁 | 结果 |
|---|---|
| `cargo test -p tinypix-media-tools` | 22 passed |
| `cargo test --workspace` | 156 passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| `cargo audit --no-fetch` | 0 漏洞；3 条既有 unmaintained 警告 |
| Python 合同测试 | 45 passed（含 `test_p5b_tools_crate_covers_6_tools_and_frozen_defaults`） |
| `git diff --check` | 通过 |

## 📊 阶段复盘卡（P5 → P6）

- 完成度：P5a 8 + P5b 6 = 14 工具静态契约等价；累计 P3/P4a/P4b/P5 = 12 + 11 + 3 + 14 = **40 工具**（与 oracle 40 个已注册 handler 对齐）。
- 关键收益：码制生成/识别统一到 `rxing`，避免 `qrcode` + `rqrr` 双库语义漂移；哈希与改名复用成熟摘要/原子写 crate。
- 遗留（进入 P6 前必须记账）：
  1. `capture.record` 的 Windows WGC + Media Foundation 引擎未接线，仅 H.264 预检占位；
  2. Windows 便携包需随包 `pdfium.dll`、`onnxruntime.dll` 与受控 LGPL FFmpeg，并实测输出哈希；
  3. C# oracle 运行时输出/SHA-256 快照仍未补采（macOS 沙箱无法启动 `TinyPix.exe`）；
  4. `cargo audit` 的 3 条 unmaintained 警告（`chrono`、`paste`、`ttf-parser`）来自间接依赖，需评估接受或替换。
- 下阶段计划：P6 UI + IPC（Tauri 2 命令层接入 7 个执行器），P7 出包 / 离线发布 / CI 替代。
