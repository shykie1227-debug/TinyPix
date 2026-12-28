# TinyPix 项目快速检索目录

> 用途：新分支、新 Agent、Windows VM 或中断恢复后，先用本文件在 60 秒内找到事实源、代码入口、测试和当前门禁。
> 当前开发目标：**TinyPix 4.0 Rust 全面重构（Rust 2024 + Tauri 2 + React）**，分支 `codex/rust-full-rewrite`；
> **TinyPix 4.0 WinUI**（C#/.NET 10/WinUI 3）树为已冻结的行为 oracle，**旧 Tauri** 3.5.1 为行为基线，功能等价和 Windows 发布验收前均不得删除。

## 0｜60 秒开始

1. 确认仓库：`git rev-parse --show-toplevel` 应返回当前项目根目录（Windows 使用实际克隆路径）。
2. 确认状态：`git status --short --branch`，不得覆盖其他分支或工作区的未提交改动。
3. 先读硬约束：[LOCAL_RULES.md](LOCAL_RULES.md)。
4. 中断恢复先看最新阶段交接：[HANDOFF.md](docs/rust-rewrite/HANDOFF.md)（Rust 重构 P0–P7 状态、门禁与未完成项）；旧 [PHASE-CLOSEOUT-2026-10-14.md](docs/PHASE-CLOSEOUT-2026-10-14.md) 仅作 VM 操作坑与出包命令参考。
5. 按任务查下方“任务到文件路由”，只加载相关文件。
6. `.pen` 文件只能通过 Pencil MCP 读取或修改，禁止用文本工具解析。
7. 宣布完成前读取：[UI 质量门禁](design/UI-QUALITY-GATE.md) 与 [Windows 可行性门禁](docs/architecture/WINDOWS-FEASIBILITY-GATE.md)。

## 1｜当前产品与迁移状态

| 项目 | 当前事实 |
|---|---|
| 产品 | TinyPix 4.0，Windows 10 22H2 / Windows 11 x64，本地媒体工作站 |
| 目标 UI | Rust 2024 + Tauri 2 + React 19/TypeScript（离线本地 WebView 壳）；C# WinUI 3 树为冻结 oracle |
| 架构 | 单进程模块化单体：Rust feature-first Cargo workspace（oracle：App → Core / Media / Infrastructure） |
| 部署 | Unpackaged、自包含、文件夹发布；**Portable ZIP 为正式形态，单文件 `TinyPix.exe` 为可选附加产物**（见 `LOCAL_RULES.md` §2） |
| 数据 | 仅保存路径、参数、任务与输出记录；源文件只读 |
| 网络 | 运行时完全离线，无账号、遥测、更新检查或云服务 |
| 迁移 | 已于 2026-09-29 首次真正编译通过；Phase 1–5 全部 50 工具 handler 已实现（视频 11 + GIF 1 + 图片 11 + 码 2 + 文件 4 + 录屏 1 + PDF 8 + 证件照 3 + 生成器等）；VM 全量验证通过 |
| Rust 重构进度 | `codex/rust-full-rewrite`：P0–P7 交付链路已完成，9 个 crate 覆盖 oracle 40 个已注册 handler（P3 视频/GIF 12 + P4a 图片 11 + P4b 证件照 3 + P5a PDF 8 + P5b 工具箱 6），P6a 类型化 IPC/40 工具路由、P6b Tauri 2 离线薄壳、P7 Rust CI/Portable ZIP/SBOM 已接线；React UI 1:1 重建与 10 个 UI/设置入口、`capture.record` 引擎、Windows 干净机验收未完成 |
| 旧 Tauri | `src/` React 与 `src-tauri/` Rust 仍是 3.5.1 行为事实基线，暂不删除 |
| 当前产物 | `artifacts/TinyPix.exe`（Phase 5 后约 195 MB 含 ONNX Runtime），见 `docs/DELIVERY-2026-10-14.md` |
| 当前门禁 | 编译、单测、真实转码、窗口启动（hwnd/title/responding 12 采样）已过；**Windows 10 干净机手动验证未完成** |
| CI | `build-exe.yml` 在 push 到 `main` 时出包，run `38538164421` 首次全绿；artifact：`TinyPix-win-x64-single-file`、`TinyPix-win-x64-portable` |

完成边界以 [IMPLEMENTATION-STATUS.md](docs/architecture/IMPLEMENTATION-STATUS.md) 为准，不从目录存在推断功能已经完成。

## 2｜事实源优先级

发生冲突时按下列顺序解释：

1. [LOCAL_RULES.md](LOCAL_RULES.md)：离线、Portable、原文件、依赖和验收硬约束。
2. [design/TinyPix-4.0.pen](design/TinyPix-4.0.pen)：UI 结构、组件、布局和视觉设计源。
3. [design/UI-SPEC.md](design/UI-SPEC.md)：交互、状态、响应式、键盘和无障碍。
4. [design/FEATURE-MATRIX.md](design/FEATURE-MATRIX.md)：50 个工具的输入、参数、预览、输出和错误边界。
5. [design/WINUI-CONTROL-MAPPING.md](design/WINUI-CONTROL-MAPPING.md)：Pencil 到 WinUI 控件与 ViewModel 映射。
6. [DESIGN.md](DESIGN.md)：语义色、字体、间距、组件和设计冻结规则。
7. [TINPIX-4-ARCHITECTURE.md](docs/architecture/TINPIX-4-ARCHITECTURE.md) 与 ADR：模块和部署决策。
8. 自动测试与 Windows 运行证据：功能事实和完成声明。
9. [README.md](README.md) 与旧计划：背景资料；若仍描述 3.5.1，以以上 TinyPix 4.0 文件为准。

## 3｜任务到文件路由

| 要做什么 | 先读 | 主要实现位置 | 主要验证 |
|---|---|---|---|
| 产品范围、工具增删、默认值 | `design/FEATURE-MATRIX.md`、`LOCAL_RULES.md` | `src/TinyPix.Core/Tools/` | `ToolCatalogTests.cs`、设计合同测试 |
| UI、交互、颜色、图标、响应式 | `.pen`、`UI-SPEC.md`、`DESIGN.md` | `src/TinyPix.App/`（正式）；旧版仅用于行为对照 | Pencil 截图/布局、UIA、缩放和主题门禁 |
| 设置、历史、缓存、Portable 路径 | `ADR-002`、`UI-SPEC.md` | `src/TinyPix.Infrastructure/Settings`、`src/TinyPix.Infrastructure/History`、`src/TinyPix.Infrastructure/Portable` | Infrastructure tests、只读目录和重启恢复 |
| 任务队列、状态、取消、重试 | 架构文档、功能矩阵 | `src/TinyPix.Core/Jobs` | Core tests、进程取消与失败隔离 |
| FFmpeg、预览、媒体执行 | 依赖基线、功能矩阵 | `src/TinyPix.Media/Ffmpeg`；后续媒体 Handler | Media tests、真实媒体探测和输出哈希 |
| OCR、PDF、二维码、模型 | `DEPENDENCY-BASELINE.md`、功能矩阵 | 后续 `TinyPix.Media` Handler | 模型哈希、许可证、真实格式矩阵 |
| WinUI Shell 与自包含启动 | `WINUI-CONTROL-MAPPING.md`、Windows 门禁 | `src/TinyPix.App/` | Windows VM 原型、真实窗口和 UIA |
| Portable 打包、SBOM、许可证 | `ADR-002`、架构文档 | `build/*.ps1`、`assets/Portable/` | `verify-portable-layout.ps1`、全新 VM |
| 出 exe、单文件、FFmpeg 引擎 | `LOCAL_RULES.md` §2/§5、`DEPENDENCY-BASELINE.md` §6 | `build/publish-portable.ps1`、`build/Publish-SingleFile.ps1`、`build/Get-FfmpegEngine.ps1` | VM 内真实发布 + 无 UI 冒烟（转码 + 源哈希） |
| 编码器合规 | `DEPENDENCY-BASELINE.md` §6 | `src/TinyPix.Media/Ffmpeg/LgplVideoCodec.cs` | `Get-FfmpegEngine.ps1` 的 libopenh264 硬门禁、CI 关键字扫描 |
| 旧版行为回归 | `README.md`、`docs/MEDIA_CAPABILITIES.md` | `src/`、`src-tauri/` | Vitest、Cargo、旧版 Windows 基线 |
| 产品/UI 审计 | UI 规格、功能矩阵、当前截图 | `docs/audit/` | 同视口截图、布局快照、运行态限制说明 |

## 4｜代码目录速查

```text
Cargo.toml                       Rust 重构 workspace（feature-first，正式目标）
Cargo.lock                       Rust 依赖锁定
crates/tinypix-core/             50 工具目录、类型化错误、Portable 路径、配置、任务队列
crates/tinypix-infra/            原子设置、SQLite 历史、预览缓存、本地日志、受控 LGPL FFmpeg 引擎
crates/tinypix-media-video/      P3 视频 + GIF 12 工具等价实现与 FFmpeg 执行器
crates/tinypix-media-image/      P4a 图片处理 11 工具（image / imageproc / kamadak-exif）
crates/tinypix-media-idphoto/    P4b 智能证件照 3 工具（ort 动态加载 YuNet/MODNet）
crates/tinypix-media-pdf/        P5a PDF 8 工具（lopdf / 随包 PDFium 动态绑定）
crates/tinypix-media-tools/      P5b 码 / 文件 / 录屏 6 工具（rxing / sha2 / md-5）
crates/tinypix-ipc/              P6a 类型化 IPC、40 工具执行器路由、AppServices 组合根
crates/tinypix-app/              P6b Tauri 2 离线薄壳（命令 shim、tauri.conf.json、离线前端骨架）
crates/tinypix-core/bindings/    ts-rs 生成的 IPC TS 绑定
crates/tinypix-ipc/bindings/     P6a 命令/视图的 ts-rs 生成绑定
scripts/generate_rust_tool_catalog.py  从 oracle ToolCatalog.cs 生成 Rust 工具目录
scripts/package_rust_portable.py   P7 Rust Portable ZIP 打包、CycloneDX SBOM、构建清单、SHA-256
.github/workflows/build-rust.yml   Rust 出包 CI（替代失效的 .NET build-exe.yml）
tests/test_rust_portable_package.py  P7 Portable 布局跨平台合同
TinyPix.sln                      C# 行为 oracle（冻结，全量等价前不删）
src/
├── TinyPix.App/             WinUI 组合根和正式 UI（Shell 已成型，业务页绑定待补）
├── TinyPix.Core/            业务模型、接口、校验、工具目录、任务队列
├── TinyPix.Media/           FFmpeg（`Ffmpeg/LgplVideoCodec.cs` 为编码器合规入口）与后续图片/OCR/PDF/二维码/模型实现
├── TinyPix.Infrastructure/  Portable、设置、SQLite、缓存、日志、文件系统
├── components/              旧 Tauri React UI，仅用于行为等价与迁移参考
└── App.tsx                  旧 Tauri 前端入口
src-tauri/                   旧 Rust/Tauri 命令与 FFmpeg 基线
tests/
├── TinyPix.*.Tests/         新 C# 模块测试
├── test_v4_*.py             架构和设计合同
└── components|hooks|...     旧版 Vitest 行为回归
design/                      Pencil、功能矩阵、UI 规格、控件映射、导出图
docs/architecture/           ADR、实现状态、Windows 门禁
docs/DELIVERY-2026-10-14.md  产物清单、打包命令、干净机验证步骤
docs/rust-rewrite/           Rust 全面重构 P0–P7 基线、等价矩阵、阶段报告与 HANDOFF.md 交接（分支 codex/rust-full-rewrite）
docs/PHASE-CLOSEOUT-*.md     阶段交接报告（最新：2026-10-14）
docs/SURVEY-2026-09-28.md    仓库完整调研：盘点、演进、技术栈、同类对比、分阶段计划
assets/Portable/             Portable 发布目录模板
build/                       PowerShell 发布（含 Publish-SingleFile / Get-FfmpegEngine）、SBOM、布局验证脚本
artifacts/                   回传的构建产物（不进版本库）
```

依赖方向固定为：`TinyPix.App → TinyPix.Core / TinyPix.Media / TinyPix.Infrastructure`，Media 和 Infrastructure 只依赖 Core，Core 不依赖任何外层项目。

## 5｜快速搜索关键词

优先使用 `rg`；不要搜索 `.pen` 内容。

```bash
rg -n "video\.trim|code\.generate|ToolDescriptor" design src/TinyPix.Core tests --glob '!*.pen'
rg -n "SettingsDialog|portable.flag|History|Cache" design docs src/TinyPix.* tests --glob '!*.pen'
rg -n "时间轴|J/K/L|I/O|Ctrl\+J|F6" design docs tests --glob '!*.pen'
rg -n "尚未|未完成|未验证|Gated|gate" docs/architecture design --glob '!*.pen'
```

## 6｜验证命令

### 跨平台合同

```bash
python3 -m pytest -q tests/test_v4_design_contracts.py tests/test_v4_architecture_contract.py tests/test_rust_rewrite_contract.py tests/test_rust_portable_package.py
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
git diff --check
```

macOS 上 pytest 需加 `--basetemp=/tmp/pytest-tp`（默认临时目录在沙箱下报 EEXIST）。
Core / Media / Infrastructure 三个 `net10.0` 库在 macOS 也能编译和测试，SDK 位于本机 WorkBuddy 工具目录
（具体路径在本机工具配置中查阅，不写入仓库）；App 项目只能 restore（`-p:EnableWindowsTargeting=true`），
**出 exe 必须用 Windows 10 虚拟机**，细节见 `docs/PHASE-CLOSEOUT-2026-10-14.md` 第 3 节。

### Windows 上的新架构

```powershell
dotnet test tests/TinyPix.Core.Tests/TinyPix.Core.Tests.csproj
dotnet test tests/TinyPix.Media.Tests/TinyPix.Media.Tests.csproj
dotnet test tests/TinyPix.Infrastructure.Tests/TinyPix.Infrastructure.Tests.csproj
dotnet restore src/TinyPix.App/TinyPix.App.csproj --locked-mode -p:EnableWindowsTargeting=true
```

### 旧 Tauri 行为基线

```bash
npm test
npm run build
cd src-tauri && cargo test --lib && cargo check
```

自动测试不能替代 Windows 10/11 的窗口、拖放、FFmpeg、注册表、断网、Narrator、缩放和 Portable ZIP 验收。

## 7｜Git 分支工作流

1. 从同步后的 `main` 创建 `codex/<任务名>` 分支。
2. 开始前运行 `git status --short --branch`，保护现有未提交成果。
3. 一个分支只解决一个可验收目标；大任务按门禁拆分。
4. 提交前运行相关测试、`git diff --check` 和敏感文件检查。
5. 先合并到本地 `main`，确认工作区干净、分支无独有提交，再同步 `origin/main`。
6. 只有 `git merge-base --is-ancestor <branch> main` 成功后，才用 `git branch -d <branch>` 删除本地分支。
7. 禁止未经明确授权执行 `reset --hard`、无范围 `clean`、强制推送或删除用户成果。

## 8｜Windows 可行性门禁：静态 UI 冻结后的入口

设置弹窗静态冻结证据已通过：1200×800、900×600 和 High Contrast 使用同一弹窗语义，完整遮罩 `XamlRoot`，Pencil、UI 规格、控件映射和审计证据一致。Windows 10 可丢弃原型已于 2026-07-22 通过（含 100/125/150% 显示缩放和 200% 文本缩放），证据见 [Windows 可行性门禁](docs/architecture/WINDOWS-FEASIBILITY-GATE.md)；该原型不是正式 UI，禁止复制其页面代码。当前入口是补齐 Windows 11：

1. 提供或创建干净 Windows 11 x64 VM。
2. 在 Windows 11 重复启动、设置、主题、缩放、媒体、离线、注册表和 Portable 根目录门禁。
3. 全部通过后才进入正式 WinUI Shell；正式页面必须从 Pencil 设计和 WinUI 原生组件重建。

## 9｜禁止误判

- 有目录、接口或工具 ID，不等于功能已经实现。
- 有 Pencil 页面，不等于 WinUI 控件、键盘或无障碍已经工作。
- 有打包脚本，不等于 Portable ZIP 已在全新 Windows VM 通过。
- **有 `TinyPix.exe`，不等于窗口已经跑起来**：自动化通道（`prlctl exec`）是 SYSTEM 非交互会话，
  WinUI 必然 fail-fast；窗口必须人工双击确认（已用最小 WinUI 应用对照排除代码原因）。
- 有编译通过，不等于 Windows 11 / DPI / 主题 / UIA / Narrator 门禁已过。
- 不把旧 Tauri 页面直接复制成 WinUI 架构，也不在功能等价前删除旧源码。
- 不从 Desktop、临时目录或其他 worktree 的 `.pen` 覆盖仓库设计源。
