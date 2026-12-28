# TinyPix Rust 全面重构 · P3 视频 + GIF 12 工具

日期：2026-12-28
分支：`codex/rust-full-rewrite`

## 📋 阶段档案

- **目标**：以纯 Rust 实现 C# oracle `src/TinyPix.Media/Video/` 中 12 个可执行 handler 的等价行为，全部使用受控 LGPL FFmpeg 引擎，复用 P2 已迁入的引擎释放/进度解析资产。
- **新增 crate**：`crates/tinypix-media-video`（feature-first workspace 成员），实现 `JobExecutor`，供 Tauri 壳与 `tinypix-core` 任务队列注册。
- **默认假设**：Windows 10 VM 运行时 oracle 仍未采集，因此本阶段先完成「纯参数/命名/校验/错误码静态等价 + 异步进程执行与取消」，逐工具输出字节 SHA-256 比对留待 VM 可用时补采。

## 一、模块划分

| 文件 | 职责 | 平移来源 |
|---|---|---|
| `src/lgpl.rs` | OpenH264/VP8 编码器选择、质量→码率/CRF 映射、音频编解码参数 | `src/TinyPix.Media/Ffmpeg/LgplVideoCodec.cs` |
| `src/naming.rs` | 10 种容器扩展名映射、`{原名}_后缀.ext` 与 ` (n)` 冲突避让 | `src/TinyPix.Media/Video/VideoOutputNaming.cs` |
| `src/params.rs` | 与 C# `InvariantCulture` 一致的字符串/数字参数解析 | `VideoEditHandlerBase` / `GifMakerHandler` |
| `src/args.rs` | 12 工具纯函数校验 + FFmpeg 参数计划（`validate` / `build_plan` / `assert_lgpl_plan`） | 12 个 `*Handler.cs` 与两个基类 |
| `src/runner.rs` | Tokio 子进程执行、增量 `time=` 进度、进程树取消与 stderr 截断 | `FfmpegProcessRunner` + P2 `parse_progress` |
| `src/lib.rs` | `VideoExecutor` 实现 `JobExecutor`，绑定 Portable 边界与引擎解析 | `App.xaml.cs` handler 注册语义 |

## 二、12 工具等价清单

| 工具 ID | 后缀 / 输出 | 关键行为 |
|---|---|---|
| `video.convert` | `{原名}_转换.{ext}` | 10 容器；OpenH264 目标码率 / WebM VP8 CRF；音频映射 |
| `video.compress` | `{原名}_压缩.{ext}` | `sourceBitrateKbps` 60% 目标（1000–20000k）含 `-maxrate`/`-bufsize`，否则回退 convert |
| `video.gif` | `{原名}_GIF.gif` | 两遍 `palettegen`/`paletteuse=sierra2_4a`；30 s 上限；`max_colors` 32–256 |
| `video.trim` | `{原名}_剪辑.{原ext}` | 默认 `-ss` + `-to -c copy`；`precise=1` 重编码 MP4/H.264 |
| `video.split` | `{原名}_片段_001.{原ext}`… | `points` 逗号分隔、排序去重，末段到文件尾 |
| `video.merge` | `{首原名}_合并.mp4` | `concat=n=N:v=1:a=1[outv][outa]`，`yuv420p` + `+faststart` |
| `video.geometry` | `{原名}_画面调整.mp4` | crop / lanczos scale / 90/180/270 旋转 / 水平垂直翻转 |
| `video.speed-volume` | `{原名}_速度音量.mp4` | `setpts` + `atempo` 链（0.25–4.0）+ `volume` |
| `video.audio` | `_音频.mp3` / `_静音.mp4` / `_替换音频.mp4` | extract / mute / replace 三模式 |
| `video.overlay` | `_水印.mp4` / `_字幕.mp4` | 右下角 overlay 或 subtitles 烧录 |
| `video.frames` | `_{HH-MM-SS-mmm}.png` / `_帧_001.png`… | 单帧与等间隔序列 |
| `video.metadata` | （view 无输出）/ `_已清理.{原ext}` | view 不产出文件；clean 使用 `-map_metadata -1 -c copy` |

C# 错误码（如 `video.gif.duration`、`video.speed-volume.speed-out-of-range`、`video.overlay.needs-overlay`）原样保留在 `TinyPixError::Validation` 前缀中。

## 三、红线与门禁

- 0 `.unwrap()`、0 `unsafe`、0 网络/遥测依赖；禁止 GPL/nonfree 编码器字面量，并由 `assert_lgpl_plan` 在每次执行前二次校验。
- 输出目录先经 `PortablePaths::reject_same_as_inputs` 拦截，绝不覆盖输入源文件；引擎只来自 `portable.flag` 便携目录内受控 LGPL 资源。
- `tokio` 新增 `io-util` feature 用于 stderr 增量读取，未引入新外部运行时依赖。

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | 87 passed（core 35 + infra 35 + video 17） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| `cargo audit` | 0 漏洞、0 警告 |
| Python 合同测试 | 41 passed（新增 P3 视频/LGPL 断言） |
| `git diff --check` | 通过 |

## 📊 阶段复盘卡（P3 → P4）

- 完成度：100%（P3 静态等价范围）
- 关键收益：12 工具参数/命名/校验/错误码与 C# oracle 逐条对齐，且完全可离线单测；执行层具备进度、取消、失败隔离和源保护
- 遗留：Windows 10 VM 运行时输出与 SHA-256 基线未采集；Tauri 壳与 IPC 注册在 P6 接线
- 下阶段计划：P4 图片 11 工具 + 智能证件照 3 工具（迁入 3.5.1 `image_engine`/`preview_cache`/`exif_processor`，按域建立 `tinypix-media-image` 与 `tinypix-media-idphoto`）
