# TinyPix Rust 全面重构 · P6a 类型化 IPC 与执行器注册

日期：2026-12-28
分支：`codex/rust-full-rewrite`（基于 `3a81c09` P5）

## 📋 阶段档案

- **目标**：把 P1–P5 的 7 个 crate 组合成可被 Tauri 2 外壳直接持有的服务图，补齐 40 个可执行工具的执行器路由与类型化命令层；不写 WebView 代码，先把组合根做成跨平台可测的纯 Rust。
- **新增 crate**：`crates/tinypix-ipc`（`router.rs` / `state.rs` / `commands.rs` / `lib.rs` + `ts-rs` 生成绑定）。
- **成熟依赖**：复用 `serde` + `ts-rs 10`（前端绑定生成）、`tokio`/`tokio-util`（有界队列）、`rusqlite`（经 `tinypix-infra`）、`tracing`；无新外部运行时依赖、无本地 HTTP 服务。
- **默认假设**：Tauri 2 `#[tauri::command]` 薄壳与 React UI 留到 P6b；本阶段命令处理器统一为 `fn(&AppServices, Command) -> Result<T>`，便于薄壳逐条转接并单测。

## 一、模块划分

| 文件 | 职责 |
|---|---|
| `src/router.rs` | `ROUTER_TOOLS: [&str; 40]` 冻结注册表；`ExecutorRouter` 把 40 个工具映射到 5 个领域执行器（video/image/idphoto/pdf/tools），实现 `JobExecutor`；未知工具返回 `TinyPixError::UnsupportedTool` |
| `src/state.rs` | `AppServices::bootstrap`：`portable.flag` fail-fast → 设置 → SQLite 历史 → 预览缓存 → 40 工具路由 → 有界队列（并发 1..=8）→ 从历史 `resume` 未完成任务；`take_progress_receiver` 一次性交出进度流；`forward_progress` 落库终态并转发 UI 事件 |
| `src/commands.rs` | 5 个 `ts_rs::TS` 命令/视图 DTO + 10 个命令处理器：`list_tools`、`submit_job`、`cancel_job`、`get_settings`、`update_settings`、`list_history`、`clear_cache`、`clear_engine_cache`、`engine_status` |
| `bindings/*.ts` | 由 `ts-rs` 自动生成的 `ToolView`/`SubmitJobCommand`/`CancelJobCommand`/`UpdateSettingsCommand`/`EngineStatusView` 前端类型 |

## 二、冻结等价与红线

- `ROUTER_TOOLS` 与 `docs/rust-rewrite/baseline-manifest.json` 中 `handler != null` 的 **40 个 id 集合完全相等**；Python 合同测试解析该常量并与清单比对，新增工具若漏注册会直接红灯。
- `list_tools()` 返回 50 条目录项，其中 40 条 `executable: true`，10 个 UI/设置入口仅展示不可提交；`submit_job` 对非可执行入口返回 `UnsupportedTool`。
- `submit_job` 在入队前调用 `PortablePaths::reject_same_as_inputs`（输出≠输入硬拒绝），先落 `Queued` 历史再 `enqueue`；`cancel_job` 同步更新历史状态。
- `engine_status` 为纯只读存在性检查，**不执行引擎、不抽取内嵌 FFmpeg、不联网**；`clear_cache`/`clear_engine_cache` 只清理 `Cache/` 下过期预览与 SHA-256 校验引擎缓存。
- `update_settings` 经 `Config::validate` + `atomicwrites` 原子落盘；并发数改动明确标注「下次启动生效」，避免热改队列造成状态错乱。
- 新 crate 0 `.unwrap()`、0 `unsafe`、0 网络/遥测客户端，错误统一 `TinyPixError`。

## 三、验证门禁

| 门禁 | 结果 |
|---|---|
| `cargo test -p tinypix-ipc` | 15 passed（含 5 个 `ts-rs` 绑定导出测试、40 工具路由/分发、bootstrap、进度落库、设置往返、边界拒绝） |
| `cargo test --workspace` | 171 passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| `cargo audit --no-fetch` | 0 漏洞；3 条既有 unmaintained 警告 |
| Python 合同测试 | 46 passed（新增 `test_p6a_ipc_registers_all_40_executable_tools_and_typed_commands`） |
| `git diff --check` | 通过 |

TDD 顺序：先加 P6a 契约 → `3 failed, 9 passed` 红灯 → 实现 crate → 全绿。

## 📊 阶段复盘卡（P6a → P6b）

- 完成度：IPC/组合根 100%；P6 的 UI 1:1 重建尚未开始。
- 关键收益：队列保持领域无关，Tauri 壳只需 `AppServices::bootstrap` + 薄命令转接；40 工具注册由冻结清单机读比对，杜绝漂移。
- 遗留：P6b Tauri 2 薄壳与 React 前端接线、剩余 10 个 UI/设置入口；`capture.record` 引擎；Windows VM oracle 快照；PDFium/ONNX 随包实测。
- 下阶段计划：P6b（Tauri 2 `#[tauri::command]` shim + 现有 React 资产迁移 + 进度事件）→ P7 Rust 出包 CI / Portable ZIP / SBOM / 离线干净机验收。
