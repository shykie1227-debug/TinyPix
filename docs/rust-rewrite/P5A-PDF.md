# TinyPix Rust 全面重构 · P5a PDF 8 工具

日期：2026-12-28
分支：`codex/rust-full-rewrite`

## 📋 阶段档案

- **目标**：平移 C# oracle `src/TinyPix.Media/Pdf/` 的 8 个 `pdf.*` 工具，保持命名、页码范围、签名/加密硬阻止、`confirmLossy` 门禁、栅格化 DPI 与 C# 错误码逐条等价。
- **新增 crate**：`crates/tinypix-media-pdf`，实现 `PdfExecutor`（`JobExecutor`）。
- **成熟依赖**：`lopdf 0.42`（PDF 对象模型）、`pdfium-render 0.9`（随包 PDFium 动态绑定栅格化，`image_025` / `pdfium_latest` / `thread_safe`）、`image 0.25`、`atomicwrites`、`tempfile`。不手写 PDF 语法、不自研栅格化器。
- **默认假设**：开发机（macOS 沙箱）没有随包 `pdfium.dll`，因此结构化 PDF 操作全部单测覆盖，栅格化路径验证「引擎缺失 → 类型化错误」；真实 PDFium 输出哈希比对留待 Windows 便携包。

## 一、模块划分

| 文件 | 职责 | 平移来源 |
|---|---|---|
| `src/naming.rs` | `Format` / `Sequence` / 单页序列路径与 ` (n)` 避让 | `PdfNaming.cs` |
| `src/ranges.rs` | `1-3,5` 页码范围解析、scope（`all`/`current`/`explicit`）选择 | `PdfPageRanges.cs` |
| `src/rules.rs` | 64 MiB 字节级签名扫描（`/ByteRange`、`/Type/Sig`、`/Type /Sig`）、`/Encrypt` 检测、修改/只读/清理三类硬阻止 | `PdfRules.cs` |
| `src/document.rs` | `lopdf` 文档拼装：合并、拆页/重排、旋转、文本水印、图片转 PDF、元数据清理、A4/边距常量、原子写 | `Pdf*Handler.cs` 公共操作 |
| `src/raster.rs` | `Pdfium::bind_to_library` 动态加载、150/300 DPI 冻结档、60 MP 栅格化上限、白底渲染 | `PdfToImageHandler.cs`、`PdfCompressHandler.cs` |
| `src/testutil.rs` | 测试专用最小 PDF fixture（外部 crate 不可见 `lopdf` 的 `#[cfg(test)]` 构造器） | 新增 |
| `src/lib.rs` | `PDF_TOOLS` 8 工具、`PdfExecutor`、参数校验/命名/进度/取消与错误码 | 8 个 `pdf.*` handler |

## 二、冻结工具与等价规则

| 工具 | 输出语义 | 关键门禁 |
|---|---|---|
| `pdf.merge` | `_合并.pdf` | ≥2 输入、签名只读允许、`graft_id` 跨文档对象移植 |
| `pdf.split` | `_页_001.pdf` 序列 | 页码范围/scope、` (n)` 避让 |
| `pdf.reorder` | `_重排.pdf` | 页序显式列表，长度与页数一致 |
| `pdf.rotate` | `_旋转.pdf` | 90/180/270 角度校验 |
| `pdf.watermark` | `_水印.pdf` | 签名/加密修改硬阻止，内容流追加文本 |
| `pdf.to-image` | 150/300 DPI 栅格 | 随包 PDFium、60 MP 上限、缺失引擎结构化报错 |
| `pdf.from-image` | `_图片合成.pdf` | 7 种冻结图片扩展名、A4/10 mm 边距、100 MP 级输入门禁 |
| `pdf.compress` | `_压缩.pdf` | `confirmLossy` 必须显式确认、栅格化/重压缩门禁 |

**oracle 优先原则**：`PdfNaming.Format` 在后缀以 `_` 开头时产生双下划线（如 `report__页_001.pdf`）。`design/FEATURE-MATRIX.md` 文案为单下划线，本实现按 C# oracle 1:1 保留双下划线，并在测试中断言，避免「看文档改行为」造成等价漂移。

## 三、红线与验证

- 引擎只从 `PortablePaths::engines_dir()` 绑定随包 PDFium；不回退系统安装、不联网下载。
- 输出经 `reject_same_as_inputs` / `ensure_within_allowed` 双重门禁，原文件只读，`atomicwrites` 原子落盘。
- 新 crate 0 `.unwrap()`、0 `unsafe`、0 网络/遥测客户端，错误统一为 `TinyPixError`。
- `lopdf` 由 0.36 升级到 **0.42**，消除 `RUSTSEC-2026-0187` 高危告警后再跑全量门禁。

| 门禁 | 结果 |
|---|---|
| `cargo test -p tinypix-media-pdf` | 29 passed |
| `cargo test --workspace` | 156 passed（core 35 + infra 35 + video 17 + image 9 + idphoto 9 + pdf 29 + tools 22） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| `cargo audit --no-fetch` | 0 漏洞；3 条既有 unmaintained 警告（`chrono` / `paste` / `ttf-parser`） |
| Python 合同测试 | 45 passed（含 `test_p5a_pdf_crate_covers_8_tools_and_frozen_rules`） |
| `git diff --check` | 通过 |

## 📊 阶段复盘卡（P5a → P5b）

- 完成度：8/8 工具静态契约等价，结构化操作端到端可测。
- 关键收益：PDF 对象操作与栅格化分别交给成熟 crate，签名/加密/有损确认/输出边界保持硬门禁。
- 遗留：Windows 便携包需随包 `pdfium.dll` 并补采 `pdf.to-image`/`pdf.compress` 输出哈希；C# oracle 运行时快照仍未补采。
- 下阶段计划：P5b 码 / 文件 / 录屏 6 工具。
