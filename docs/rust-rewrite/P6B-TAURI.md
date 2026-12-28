# TinyPix Rust 全面重构 · P6b Tauri 2 离线薄壳

日期：2026-12-28
分支：`codex/rust-full-rewrite`（基于 `c709099` P6a）

## 📋 阶段档案

- **目标**：把 P6a 的纯 Rust 组合根接入 Tauri 2 官方壳，提供 `#[tauri::command]` 薄转接、进度事件与严格离线配置；复用 3.5.1 已验证的 Tauri 2 / `@tauri-apps/api` 资产，不引入自研 IPC、本地 HTTP 服务或在线字体/CDN。
- **新增 crate**：`crates/tinypix-app`（二进制 `tinypix-app`）。
- **成熟依赖**：`tauri 2`、`tauri-build 2`、`tauri-plugin-dialog 2`（官方）；命令层复用 `tinypix-ipc`。
- **默认假设**：`frontendDist` 暂时指向现有 `dist/`（3.5.1 Vite 产物，作为行为基线）；P6 的 UI 1:1 重建与 10 个 UI/设置入口仍待后续阶段，薄壳不改动冻结的 `src/` 前端。

## 一、模块划分

| 文件 | 职责 |
|---|---|
| `build.rs` | `tauri_build::build()`（官方构建脚本） |
| `tauri.conf.json` | 1200×800 / 最小 900×600、拖放开启、严格 CSP、`withGlobalTauri: false`、无 `devUrl`、无 updater、bundle 关闭（Portable ZIP 由 P7 负责） |
| `capabilities/default.json` | 仅 `core:default` + 窗口标题 + 原生打开/保存对话框权限 |
| `src/commands.rs` | 10 个 `#[tauri::command]` 薄转接，显式参数 DTO，`TinyPixError` → `String` |
| `src/main.rs` | `portable_root_from_exe` fail-fast、本地日志 guard、`AppServices::bootstrap` → `app.manage`、`job_progress` 事件转发 |
| `frontend/dist/` | 自带离线前端骨架：左功能栏 / 中预览 / 右参数 / 底部状态，仅本地 `app.css` + `app.js`，通过 Tauri IPC 读取工具目录与引擎状态 |
| `frontend/ipc.ts` | 由 `ts-rs` 绑定派生的前端类型客户端（`invoke` + `listen`），WebView 不开 socket |
| `icons/icon.png` | 本地 64×64 桌面图标（黑色主色 + lime 强调），`generate_context!` 必需 |

## 二、离线与等价红线

- `portable_root_from_exe` 只取可执行文件同级目录，交由 `PortablePaths::from_root` 校验 `portable.flag`；无 `%APPDATA%`、无系统 PATH、无环境变量回退。
- `tauri.conf.json` 不含任何远程 URL；CSP 只允许 `ipc: http://ipc.localhost`（Tauri 本地 IPC 伪主机）与 `self`/`asset:`/`data:`/`blob:`；Python 合同测试对配置文件做机读断言，禁止 `devUrl`、`https://`、updater 与非本地 `http://`。
- `generate_handler!` 仅注册 10 个命令；业务规则全部在 `tinypix-ipc`，壳内不重复实现。
- 进度流由 `AppServices::take_progress_receiver()` 一次性交出，经 `forward_progress` 落库终态并 `emit("job_progress", ...)`；前端 `onJobProgress` 订阅同一事件名。
- 无 `.unwrap()`、无 `unsafe`、无遥测/更新检查/网络客户端。

## 三、验证门禁

| 门禁 | 结果 |
|---|---|
| `cargo check -p tinypix-app` | 通过（`tauri 2.11.6` / `tauri-build 2.6.3`） |
| `cargo test --workspace` | 172 passed（含 `tinypix-app` 的 portable root 单测） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| `cargo audit --no-fetch` | 0 漏洞；12 条 allowed warnings（unmaintained / unsound 提示） |
| Python 合同测试 | 47 passed（新增 `test_p6b_tauri_shell_wires_typed_commands_offline`） |
| `git diff --check` | 通过 |

TDD 顺序：先加 P6b 契约 → `2 failed, 11 passed` 红灯 → 实现壳与配置 → 全绿。

**依赖安全与 MSRV**：引入 Tauri 2 后 `plist 1.8.0` 拉入 `quick-xml 0.38.4`（RUSTSEC-2026-0194/0195 两条 high）。
把 workspace `rust-version` 从 1.85 提到 **1.88**（let chains 稳定版、当前工具链 1.95），
再 `cargo update -p plist --precise 1.11.0` 带动 `quick-xml 0.42.0`，审计恢复 0 漏洞；
由此触发的 `clippy::collapsible_if`（let chain 建议）已在 core / video / image / pdf / idphoto / ipc 共 11 处改为 let-chain 写法。
`cargo tree -i ureq` 确认 `ureq 3.6.1` 仅是 `ort-sys` 的 **build-dependency**（构建期下载 ONNX Runtime），
不是运行时网络客户端；Tauri 配置无 `devUrl`，离线红线不变。

## 📊 阶段复盘卡（P6b → P7）

- 完成度：类型化 IPC + Tauri 2 薄壳闭环；P6 的 UI 1:1 重建、10 个 UI/设置入口未开始。
- 关键收益：Rust workspace 首次拥有可启动的官方桌面壳，40 工具执行器与任务队列通过 `tauri::State` 暴露给前端。
- 遗留：React UI 1:1 重建（设计 token、左功能栏/中预览/右参数/底部执行区）、`capture.record` 引擎、PDFium/ONNX 随包实测、Windows VM oracle 快照、P7 Rust 出包 CI / Portable ZIP / SBOM / 干净机离线验收。
