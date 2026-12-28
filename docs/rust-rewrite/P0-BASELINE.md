# TinyPix Rust 全面重构 · P0 基线冻结报告

日期：2026-12-28
基线提交：`ac5a552`（`main` / `origin/main`）
工作分支：`codex/rust-full-rewrite`（从 `main` 新建，未动 `main` 与远端）

## 📋 项目档案

- **项目名称与一句话定位**：TinyPix Rust 全面重构 —— 以 Rust 统一桌面媒体工作站的核心与外壳，实现 50 工具与 4.0 设计稿的功能等价。
- **平台选型**：Windows 10 22H2 / 11 x64 本地桌面工具，完全离线，Portable ZIP 正式形态 + 单文件 exe 可选附加。
- **技术栈**：Rust 2024 edition（`rustc 1.95.0`）+ Tauri 2 + React 19/TypeScript/Vite 6/Tailwind 4（**与 `LOCAL_RULES.md` §4 冲突，待裁决**）。
- **当前阶段**：P0 基线冻结完成；§4 闸门已按方案 A 裁决并修订 `LOCAL_RULES.md`/`DESIGN.md`/`PROJECT-INDEX.md`/`AGENTS.md`，P1 已启动。
- **已完成产出清单**：`docs/rust-rewrite/baseline-manifest.json`、`docs/rust-rewrite/TOOL-EQUIVALENCE-MATRIX.md`、本文件、`CHANGELOG.md` 记录。
- **下一步计划**：用户裁决 `LOCAL_RULES.md` §4/§5 修订 → Windows VM 补采运行时 oracle → 启动 P1 Cargo workspace。

## 一、四项决策（已确认）

| 决策点 | 已确认方案 |
|---|---|
| UI 载体 | Tauri 2 + React，复用 9 设计模板与 26 组件 |
| 首轮范围 | 50 工具全量等价，按 P3–P6 分阶段交付 |
| 旧 C# 代码 | 保留为行为 oracle，全量等价验收通过后再删除 |
| 原生依赖 | 允许 PDFium / ONNX Runtime / libwebp 等需 C/C++ 工具链的 crate，逐项过许可证门禁 |

## 二、P0 完成内容

1. **分支隔离**：`git checkout -b codex/rust-full-rewrite main`，`main` 与 `origin/main` 保持 `ac5a552`。
2. **静态契约冻结**：从 `ToolCatalog.cs` 与 `App.xaml.cs` 提取 50 工具 × 40 已注册 handler，生成可机读 `baseline-manifest.json` 与 50 行 `TOOL-EQUIVALENCE-MATRIX.md`。
3. **产物哈希基线**：`TinyPix.exe` = `3b5a3bde…a87a5cb`，Portable ZIP = `c5fa3302…4afaaff`，YuNet = `8f2383e4…52fa4`，MODNet = `07c308cf…84df9`。
4. **3.5.1 存量盘点**：7,301 行 Rust、26 个 `.rs`、120 单测、0 `unsafe`、69 `unwrap`；27 个工具具备可直接复用的 Rust 能力（`ffmpeg_manager`、`image_engine`、`preview_cache`、`validation`、`exif_processor`、`metadata`、`audio/format_converter`、`history` 等）。
5. **CI 现状记录**：`build-exe.yml` 因 `System.Security.Cryptography.Pkcs 8.0.1` 触发 NU1902/NU1903 + `TreatWarningsAsErrors=true`，自 2026-10-21 起连续失败 4 次；Rust 流水线将取代该 .NET 出包链路。

## 三、关键发现与阻塞闸门

### ✅ 闸门 A：已按方案 A 裁决并解除（2026-12-28）

`LOCAL_RULES.md` §4/§5/§6、`DESIGN.md` §2、`PROJECT-INDEX.md`、`AGENTS.md` 已修订：Rust 2024 + Tauri 2 + React 成为正式目标；C# WinUI 3 树作为冻结的行为 oracle 保留，既有 C# 架构合同测试继续对 oracle 生效。离线零联网、Portable 边界、原文件只读保护、LGPL FFmpeg 与哈希锁定模型等全部底线不变。新增 `tests/test_rust_rewrite_contract.py` 锁定新目标的架构约束。

### 🟡 闸门 B：运行时 oracle 快照无法在当前沙箱采集

`artifacts/TinyPix.exe` 为 Windows 二进制；当前 macOS 环境 `prlctl` 报 `/bin/ps: Operation not permitted` 且 Parallels 未以无人值守模式初始化，无 wine。因此 P0 只完成**静态契约冻结**，运行时输出/SHA-256 快照列为 Windows 10 VM 上的首个 P1 前置动作（流程见 `TOOL-EQUIVALENCE-MATRIX.md` 第 4 节）。

### 🟡 校正：handler 数量为 40 而非 46

`App.xaml.cs:201-246` 实际 `Register(...)` 调用 40 个，与既有交付文档「46 个 handler」不符。以源码为准：40 个可执行工具 + 10 个 UI/设置/未实现入口 = 50。

## 📊 阶段复盘卡（P0 → P1）

- 本阶段完成度：100%（P0 范围内）；闸门 A 已解除
- 剩余阻塞：Windows VM 运行时 oracle 未采集（不阻塞 P1 纯 Rust 内核开发与测试）
- 下阶段计划：P1 `tinypix-core` + `tinypix-infra`（类型化错误/配置/日志/SQLite/缓存/队列，TDD 红绿）
