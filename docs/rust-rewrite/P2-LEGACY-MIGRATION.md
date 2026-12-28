# TinyPix Rust 全面重构 · P2 存量资产迁移（首批）

日期：2026-12-28
分支：`codex/rust-full-rewrite`

## 📋 阶段档案

- **目标**：复用 3.5.1 已验证 Rust 资产，避免重写；统一类型化错误与 Portable 边界。
- **策略**：逐模块从 `src-tauri/src/infrastructure/` 迁徙，用成熟 `atomicwrites` 替换手写临时文件释放逻辑；删除 `dirs`/`which` 全局查找，引擎只允许来自 `portable.flag` 目录内 `Engines/` 或构建期内嵌资源。
- **状态**：首批核心资产迁移完成并通过门禁；剩余 3.5.1 26 个 Tauri command 与 `image_engine`/`preview_cache`/`exif_processor` 将在 P3–P5 按工具域迁入对应 `tinypix-media-*` crate。

## 一、迁入资产对照

| 3.5.1 源 | 新位置 | 适配与增强 |
|---|---|---|
| `infrastructure/validation.rs` | `crates/tinypix-core/src/validation.rs` | `InvalidParam` → `TinyPixError::Validation`；14 项单测（含 `unique_output_path` 保护原件） |
| `infrastructure/ffmpeg_manager.rs`（进度/探针解析、SHA-256 + 原子释放） | `crates/tinypix-infra/src/ffmpeg.rs` | `FFmpegError` → `TinyPixError`；手写 `.tmp` + rename → `atomicwrites`；引擎解析限定 Portable 目录；`VideoProbeInfo`/`MediaEngineStatus` 增加 `ts-rs` IPC 绑定；30 项单测 |
| `src-tauri/build.rs` 引擎内嵌阶段 | `crates/tinypix-infra/build.rs` | 同源 `OUT_DIR` staged bytes 模式，缺失时写空占位供开发构建 |

## 二、关键红线保持

- 引擎字节 SHA-256 校验、写入后二次校验、并发释放保留有效赢家。
- 便携目录外无引擎回退（不再写 `%APPDATA%`、不再查系统 `PATH`），与 `LOCAL_RULES.md` §1/§2 一致。
- 所有迁移代码 0 `.unwrap()`、0 网络依赖、0 `unsafe`。
- 依赖安全：首轮 `cargo audit` 发现 `libsqlite3-sys 0.30.1`（CVE-2026-119375）与 `time 0.3.45`（RUSTSEC-2026-0009），且 `chrono` 已标记 unmaintained；升级 `rusqlite` 至 `0.41`（含 `libsqlite3-sys 0.39`）、`time` 至 `0.3.47`，移除未使用的 `chrono`。复测 `cargo audit` 0 漏洞、0 警告。

## 三、验证门禁

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | 70 passed（core 35 + infra 35） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| Python 合同测试 | 40 passed |
| `git diff --check` | 通过 |

## 📊 阶段复盘卡（P2 → P3）

- 完成度：首批 100%（P2 按域持续迁移至 P3–P5）
- 关键收益：3.5.1 已验证的 FFmpeg 进度/探针解析与输入校验无需重写，70 项单测直接为新内核背书
- 遗留：Windows VM 运行时 oracle 未采集；26 个旧命令与图像/缓存/EXIF 模块待按工具域迁入
- 下阶段计划：P3 视频 + GIF 12 工具（`tinypix-media-video`），与 C# oracle 做参数/输出哈希比对
