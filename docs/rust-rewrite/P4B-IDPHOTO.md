# TinyPix Rust 全面重构 · P4b 智能证件照 3 工具

日期：2026-12-28
分支：`codex/rust-full-rewrite`

## 📋 阶段档案

- **目标**：平移 C# oracle `src/TinyPix.Media/IdPhoto/` 的 3 个工具，采用成熟 `ort 2.0.0-rc.15`（ONNX Runtime Rust 绑定，`load-dynamic` 模式）复用冻结的 YuNet/MODNet 模型，不下载新模型、不建身份库。
- **新增 crate**：`crates/tinypix-media-idphoto`，实现 `IdPhotoExecutor`（`JobExecutor`）。
- **默认假设**：Windows VM 运行时 oracle 与 `onnxruntime.dll` 未随开发包提供，因此纯逻辑（模板、排版、预处理/后处理、哈希门禁、错误码）全部单测覆盖；真实 ONNX 推理在具备引擎与哈希匹配模型的 Windows 便携包中执行。

## 一、模块划分

| 文件 | 职责 | 平移来源 |
|---|---|---|
| `src/templates.rs` | 7 个冻结证件照模板、毫米/像素/DPI 与头部规则 | `IdPhotoTemplates.cs` |
| `src/layout.rs` | 3 工具参数校验（C# 错误码）、6"/5" 排版网格计算、` (n)` 输出命名 | `IdPhotoPrintHandler.cs`、`IdPhotoCreateHandler.cs` |
| `src/onnx.rs` | YuNet 320×320 letterbox 预处理与 ≥0.90 置信度解码；MODNet 512×512 预处理与双线性 alpha 上采样；模型 SHA-256 门禁；`ort` 动态加载与单会话互斥 | `YuNetFaceDetector.cs`、`ModNetMatting.cs` |
| `src/lib.rs` | `IdPhotoExecutor`：创建（1280 长边上限、人像合成、眼线居中裁切）、检查（硬错误/风险/人工确认报告）、排版（300 DPI 与 0.25 mm 裁切线） | `IdPhotoCreateHandler.cs`、`IdPhotoCheckHandler.cs`、`IdPhotoPrintHandler.cs` |

## 二、冻结模型与安全红线

| 模型 | 路径 | SHA-256 |
|---|---|---|
| YuNet | `Models/Face/face_detection_yunet_2023mar.onnx` | `8f2383e4…52fa4` |
| MODNet | `Models/Portrait/modnet_photographic_portrait_matting.onnx` | `07c308cf…84df9` |

- 引擎仅从便携目录 `Engines/onnxruntime.dll`（Linux `.so` / macOS `.dylib`）动态加载；`ort::init_from(...).with_telemetry(false)` 显式关闭遥测，运行时零联网。
- 模型先验 SHA-256 再建会话，不匹配即拒绝执行；CPU 单会话 + `Mutex` 串行推理，与冻结规则一致；全局 `OnceLock` 避免重复初始化。
- 引擎缺失时返回结构化错误 `idphoto.engine.missing`，不会 panic 或回退到系统安装。

## 三、验证门禁

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | 105 passed（core 35 + infra 35 + image 9 + idphoto 9 + video 17） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| `cargo audit --no-fetch` | 0 漏洞（2 条既有 allowed warning） |
| Python 合同测试 | 43 passed（新增 3 工具 / 7 模板 / 2 模型哈希断言） |
| `git diff --check` | 通过 |

## 📊 阶段复盘卡（P4 → P5）

- 完成度：100%（P4a 图片 11 + P4b 证件照 3，共 14 工具）
- 关键收益：模板/排版/预处理/后处理与冻结模型哈希全部纯 Rust 可测，ONNX 推理通过成熟 `ort` 接线，不引入任何运行时网络依赖
- 遗留：Windows 便携包需随包 `onnxruntime.dll` 并完成 YuNet/MODNet 输出哈希比对；P4a 的 5 项图像等价差距
- 下阶段计划：P5 PDF 8 工具 + 码/文件 5 工具 + 录屏 1 工具（`tinypix-media-pdf`、`tinypix-media-codes`、`tinypix-capture`）
