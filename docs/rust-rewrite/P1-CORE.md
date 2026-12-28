# TinyPix Rust 全面重构 · P1 最小可测内核

日期：2026-12-28
分支：`codex/rust-full-rewrite`
基线：`48edc36`（P0 冻结）→ 本次 P1 提交

## 📋 阶段档案

- **阶段目标**：以成熟 crate 搭建 feature-first Cargo workspace，交付类型化错误、集中配置、Portable 边界与原文件保护、SQLite 历史、原子设置、预览缓存、本地日志、50 工具目录与有界任务队列。
- **技术原则**：优先成熟方案，避免重复造轮子；所有 IPC 共享类型用 `ts-rs` 生成，不手写协议。
- **状态**：P1 完成并通过全部门禁；Windows VM 运行时 oracle 仍待补采（不阻塞本阶段）。

## 一、成熟依赖选型（全部经 Cargo.lock 锁定）

| 关注点 | 采用方案 | 避免重复造的轮子 |
|---|---|---|
| 错误建模 | `thiserror 2` | 不手写 Display / From 样板 |
| 序列化与 IPC 类型 | `serde 1` + `ts-rs 10`（`serde-json-impl`） | 不手写 TS 类型与 JSON 协议 |
| 异步与取消 | `tokio 1` + `tokio-util 0.7` `CancellationToken` | 不手写线程/取消标志/进程队列 |
| 持久化 | `rusqlite 0.32`（`bundled`） | 不手写文件数据库与迁移器 |
| 原子写入 | `atomicwrites 0.4` | 不手写临时文件 + rename 崩溃恢复 |
| 路径规范化 | `path-clean 1` | 不手写 `..` 归一化 |
| 哈希 | `sha2 0.10` + `hex 0.4` | 不手写摘要实现 |
| 日志 | `tracing 0.1` + `tracing-subscriber 0.3` + `tracing-appender 0.2` | 不手写滚动文件写入器 |
| 任务 ID | `uuid 1`（v4） | 不手写 ID 生成器 |

`Cargo.toml` 复用 3.5.1 的 `opt-level = 2` 约束，规避 6 GB Windows 构建 VM 的 LLVM 内存尖峰。

## 二、Crate 边界与落地内容

| Crate | 模块 | 关键红线 |
|---|---|---|
| `tinypix-core` | `error.rs` `config.rs` `paths.rs` `tools.rs` `jobs.rs` | 零外部 I/O 实现依赖；`TinyPixError` 全类型化，0 `.unwrap()` |
| `tinypix-infra` | `settings.rs` `history.rs` `cache.rs` `logging.rs` | 只写 `Config/settings.json`、`Data/tinypix.db`、`Cache/`、`Logs/` |

- **Portable 边界**：`PortablePaths::from_root` 校验 `portable.flag` 后立即 fail-fast；`ensure_within_allowed` 结合词法归一化与既有祖先 canonicalize，同时阻断 `..` 穿越和符号链接逃逸。
- **原文件保护**：`reject_same_as_inputs` 硬拒绝输出与任一输入相同的规范化路径，不可由确认框绕过。
- **50 工具契约**：`scripts/generate_rust_tool_catalog.py` 从 oracle `ToolCatalog.cs` 生成 `tools.rs`，并生成 10 份 TS 绑定到 `crates/tinypix-core/bindings/`，杜绝与 oracle 漂移。
- **任务队列**：`start_queue` 有界并发（1..=8）、每任务 `CancellationToken`、`JoinSet` 失败/ panic 隔离、幂等 enqueue、取消排队中与运行中任务、重启 `resume` 未完成任务、进度单向推送给 Tauri 壳（无本地 HTTP 服务）。
- **历史库**：仅保存路径、参数、状态、输出路径与创建时间；不保存任何原媒体副本。

## 三、验证门禁

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | 25 passed（core 20 + infra 5），0 failed |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| `pytest tests/test_rust_rewrite_contract.py` + 既有 v4 合同 | 40 passed |
| `git diff --check` | 通过 |
| 运行时外联 / 遥测 / `.unwrap()` 扫描 | 0 命中 |

## 📊 阶段复盘卡（P1 → P2）

- 完成度：100%（P1 范围）
- 关键决策：成熟 crate 优先；`ts-rs` 自动生成 IPC 绑定；工具目录由 oracle 脚本生成而非手抄
- 遗留：Windows VM 运行时 oracle 未采集；P2 迁入 3.5.1 `ffmpeg_manager`/`image_engine`/`preview_cache`/`validation` 并清零 69 处 `unwrap`
- 下阶段计划：P2 存量 Rust 资产迁移与 120 项旧单测回归 → P3 视频 + GIF 12 工具等价
