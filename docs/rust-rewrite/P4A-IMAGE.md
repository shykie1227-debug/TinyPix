# TinyPix Rust 全面重构 · P4a 图片处理 11 工具

日期：2026-12-28
分支：`codex/rust-full-rewrite`

## 📋 阶段档案

- **目标**：以成熟 Rust 图像 crate 平移 C# oracle `src/TinyPix.Media/Images/` 的 11 个 handler，保留冻结的 100 MP 上限、格式集合、输出后缀与 ` (n)` 冲突避让、C# `JobError` 错误码与「单项失败继续」策略。
- **新增 crate**：`crates/tinypix-media-image`，实现 `ImageExecutor`（`JobExecutor`），使用 `image 0.25`、`imageproc 0.25`、`kamadak-exif 0.6`、`atomicwrites 0.4` —— 全部为成熟方案，未自研编解码器或原子写。
- **默认假设**：与 P3 相同，Windows VM 运行时 oracle 尚未采集；本阶段验收范围为纯参数/布局/错误码对齐与真实像素处理（含 11 工具端到端单测）。

## 一、模块划分

| 文件 | 职责 | 平移来源 |
|---|---|---|
| `src/formats.rs` | 7 种输入 / 8 种输出格式、100 MP 像素上限、Alpha 能力、扩展名规范化 | `ImageFormats.cs` |
| `src/naming.rs` | `{原名}_后缀.ext`、`{原名}_后缀_001.ext`、` (n)` 避让 | `ImageOutputNaming.cs` |
| `src/ops.rs` | 参数校验（C# 错误码）、缩放/裁切/调色/水印/联系表布局、色彩与背景移除像素算法 | `ImageToolHandlerBase.cs`、`ImageOperations.cs`、各 `*Handler.cs` |
| `src/lib.rs` | `ImageExecutor`、EXIF 方向归一、按格式调优原子保存、单项失败继续 | `ImageToolHandlerBase.cs`、`ImageSaveTuning.cs` |

## 二、11 工具对照

| 工具 ID | 后缀 | 实现要点 |
|---|---|---|
| `image.resize` | `_缩放` | 锁比例 / 不放大 / Lanczos3；默认 quality 90 |
| `image.crop` | `_裁切` | 起点非负、尺寸 1–32768、越界拒绝 |
| `image.transform` | `_旋转` / `_翻转` | 90/180/270 快捷 + ±180° 任意角（imageproc 双线性） |
| `image.convert` | `_转换` | JPG/PNG/WebP/BMP/TIFF/GIF；quality 1–100 |
| `image.compress` | `_压缩` | 像素不变，默认 quality 82 / PNG 无损最高压缩 |
| `image.color` | `_调色` | 亮度/对比度/饱和度/色温/锐化 ±100，自动增强 0.5% 对比拉伸 |
| `image.watermark` | `_水印` | 默认文字 TinyPix、短边 4% 字号 / 3% 边距 / 70% 不透明；也支持图片水印 |
| `image.exif` | `_已清理` | view 输出 `_EXIF.txt` 报告；clean 重编码清除隐私标签并应用方向 |
| `image.collage` | `_联系表_001` / `_拼图` | A4 300 DPI 2480×3508 / 3 列 / 24 px 间距 / 48 px 边距 |
| `image.batch` | `_批量` | 冻结顺序：方向归一 → 裁切 → 缩放 → 调色 → 水印 → 格式/压缩 |
| `image.background` | `_背景` | 边界采样色键移除（fuzz 0–100）+ 可选纯色替换 |

## 三、已知等价差距（需在 P6/VM oracle 阶段闭环）

1. **WebP 有损质量**：`image 0.25` 内置编码器仅支持无损 WebP；要逐字节对齐 C# 有损质量需引入 `webp 0.3.1`（依赖 libwebp C 工具链）。
2. **中文文字水印**：默认 ASCII `"TinyPix"` 由内置无许可风险的 5×7 位图字体渲染；中文文字需随包 OFL 字体 + `ab_glyph` 字形渲染。
3. **多页 TIFF 转换**：`image` 解码器仅读取首页；C# 的 `_页_001` 多页输出需 `tiff` 多页解码器。
4. **EXIF 选择性保留**：当前 clean 通过重编码清除 GPS/序列号/作者/缩略图并应用方向；按 `KeepTags` 精确回写拍摄时间/DPI/ICC 需 `littleexif` 等写入 crate。
5. **MODNet 智能抠图**：`image.background` 与 C# 一致为确定性色键方案；真正的 MODNet ONNX 推理属 P4b `tinypix-media-idphoto`。

## 四、验证门禁

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | 96 passed（core 35 + infra 35 + video 17 + image 9） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| `cargo audit --no-fetch` | 0 漏洞（2 条既有 allowed warning） |
| Python 合同测试 | 42 passed（新增 P4a 11 工具与后缀断言） |
| `git diff --check` | 通过 |

## 📊 阶段复盘卡（P4a → P4b）

- 完成度：100%（P4a 成熟 crate 平移范围）
- 关键收益：11 个图片工具可在离线 macOS/Linux 环境真实执行并通过端到端单测，避免重写任何图像编解码器
- 遗留：上述 5 项等价差距 + Windows VM 运行时 oracle
- 下阶段计划：P4b 智能证件照 3 工具（`tinypix-media-idphoto`：模板/规格/排版纯逻辑 + YuNet/MODNet ONNX 推理接线）
