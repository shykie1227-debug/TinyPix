# TinyPix Rust 重构 · 50 工具等价矩阵（P0 冻结）

> 基线提交：`ac5a552`（`main` / `origin/main`）；工作分支：`codex/rust-full-rewrite`。
> 事实源：`src/TinyPix.Core/Tools/ToolCatalog.cs`、`src/TinyPix.App/App.xaml.cs`、`design/FEATURE-MATRIX.md`。
> 关键校正：目录共 50 项，其中 `App.xaml.cs` 实际注册 **40 个可执行 handler**（非既有文档所写的 46）；其余 10 项为 UI/设置/未实现入口，无媒体 handler。
> Oracle 状态：静态契约已冻结；运行时输出与 SHA-256 快照待 Windows 10 VM 可执行时补采（当前 macOS 沙箱无法启动 `TinyPix.exe`，`prlctl` 受权限限制）。

| # | 工具 ID | 中文名 | 分类 | 模板 | 批 | C# Handler | Rust 目标 crate | 阶段 | 3.5.1 可复用能力 |
|---:|---|---|---|---|:---:|---|---|---|---|
| 1 | `video.convert` | 视频格式转换 | Video | Conversion | ✓ | `VideoConvertHandler` | `tinypix-media-video` | P3 | ✅ FFmpeg 引擎/命令 |
| 2 | `video.compress` | 视频压缩 | Video | Conversion | ✓ | `VideoCompressHandler` | `tinypix-media-video` | P3 | ✅ FFmpeg 引擎 |
| 3 | `video.gif` | GIF 制作 | Video | Timeline | · | `GifMakerHandler` | `tinypix-media-video` | P3 | ✅ palette 管线 |
| 4 | `video.trim` | 视频时间剪辑 | Video | Timeline | · | `VideoTrimHandler` | `tinypix-media-video` | P3 | ✅ 时间线/进度解析 |
| 5 | `video.split` | 视频分段 | Video | Timeline | ✓ | `VideoSplitHandler` | `tinypix-media-video` | P3 | ✅ 时间线校验 |
| 6 | `video.merge` | 视频合并 | Video | Timeline | · | `VideoMergeHandler` | `tinypix-media-video` | P3 | ✅ FFmpeg 引擎 |
| 7 | `video.geometry` | 裁切、缩放与旋转 | Video | Timeline | ✓ | `VideoGeometryHandler` | `tinypix-media-video` | P3 | ✅ FFmpeg 滤镜 |
| 8 | `video.speed-volume` | 速度与音量 | Video | Timeline | ✓ | `VideoSpeedVolumeHandler` | `tinypix-media-video` | P3 | ✅ FFmpeg 滤镜 |
| 9 | `video.audio` | 音频处理 | Video | Timeline | ✓ | `VideoAudioHandler` | `tinypix-media-video` | P3 | ✅ `audio/format_converter.rs` |
| 10 | `video.overlay` | 水印与字幕 | Video | Timeline | ✓ | `VideoOverlayHandler` | `tinypix-media-video` | P3 | — |
| 11 | `video.frames` | 截图与帧提取 | Video | Timeline | ✓ | `VideoFramesHandler` | `tinypix-media-video` | P3 | ✅ 预览缓存 |
| 12 | `video.metadata` | 媒体信息与元数据清理 | Video | Settings | ✓ | `VideoMetadataHandler` | `tinypix-media-video` | P3 | ✅ `ffprobe` 解析 |
| 13 | `image.resize` | 图片缩放 | Image | ImageEdit | ✓ | `ImageResizeHandler` | `tinypix-media-image` | P4 | ✅ `image_engine.rs` |
| 14 | `image.crop` | 图片裁切 | Image | ImageEdit | ✓ | `ImageCropHandler` | `tinypix-media-image` | P4 | ✅ `crop_image` |
| 15 | `image.transform` | 旋转与翻转 | Image | ImageEdit | ✓ | `ImageTransformHandler` | `tinypix-media-image` | P4 | ✅ `rotate_image` |
| 16 | `image.convert` | 图片格式转换 | Image | Conversion | ✓ | `ImageConvertHandler` | `tinypix-media-image` | P4 | ✅ `encode_to_format` |
| 17 | `image.compress` | 图片压缩 | Image | Conversion | ✓ | `ImageCompressHandler` | `tinypix-media-image` | P4 | ✅ `estimate_size` |
| 18 | `image.color` | 亮度与色彩 | Image | ImageEdit | ✓ | `ImageColorHandler` | `tinypix-media-image` | P4 | ✅ `process_images` |
| 19 | `image.watermark` | 图片水印 | Image | ImageEdit | ✓ | `ImageWatermarkHandler` | `tinypix-media-image` | P4 | ✅ `apply_transforms` |
| 20 | `image.exif` | EXIF 查看与清理 | Image | Settings | ✓ | `ImageExifHandler` | `tinypix-media-image` | P4 | ✅ `exif_processor.rs` |
| 21 | `image.collage` | 拼图与联系表 | Image | ImageEdit | · | `ImageCollageHandler` | `tinypix-media-image` | P4 | — |
| 22 | `image.batch` | 图片批量处理 | Image | ImageEdit | ✓ | `ImageBatchHandler` | `tinypix-media-image` | P4 | ✅ `process_images_batch` |
| 23 | `image.background` | 人像背景移除与替换 | Image | ImageEdit | ✓ | `ImageBackgroundHandler` | `tinypix-media-image` | P4 | —（ONNX/MODNet 新） |
| 24 | `idphoto.create` | 智能证件照 | IdPhoto | IdPhoto | ✓ | `IdPhotoCreateHandler` | `tinypix-media-idphoto` | P4 | —（ONNX/YuNet 新） |
| 25 | `idphoto.check` | 证件照规格检查 | IdPhoto | IdPhoto | ✓ | `IdPhotoCheckHandler` | `tinypix-media-idphoto` | P4 | — |
| 26 | `idphoto.print` | 证件照排版 | IdPhoto | IdPhoto | ✓ | `IdPhotoPrintHandler` | `tinypix-media-idphoto` | P4 | — |
| 27 | `pdf.merge` | PDF 合并 | Pdf | PdfPages | · | `PdfMergeHandler` | `tinypix-media-pdf` | P5 | — |
| 28 | `pdf.split` | PDF 拆分 | Pdf | PdfPages | ✓ | `PdfSplitHandler` | `tinypix-media-pdf` | P5 | — |
| 29 | `pdf.reorder` | PDF 页面排序与删除 | Pdf | PdfPages | · | `PdfReorderHandler` | `tinypix-media-pdf` | P5 | — |
| 30 | `pdf.rotate` | PDF 页面旋转 | Pdf | PdfPages | ✓ | `PdfRotateHandler` | `tinypix-media-pdf` | P5 | — |
| 31 | `pdf.watermark` | PDF 水印 | Pdf | PdfPages | ✓ | `PdfWatermarkHandler` | `tinypix-media-pdf` | P5 | — |
| 32 | `pdf.to-image` | PDF 转图片 | Pdf | PdfPages | ✓ | `PdfToImageHandler` | `tinypix-media-pdf` | P5 | — |
| 33 | `pdf.from-image` | 图片转 PDF | Pdf | PdfPages | · | `PdfFromImageHandler` | `tinypix-media-pdf` | P5 | — |
| 34 | `pdf.compress` | PDF 压缩 | Pdf | Conversion | ✓ | `PdfCompressHandler` | `tinypix-media-pdf` | P5 | — |
| 35 | `ocr.image` | 图片文字识别 | Recognition | OcrAndCode | ✓ | — | `tinypix-media-ocr`（待定） | P6 | — |
| 36 | `ocr.pdf` | 扫描 PDF 文字识别 | Recognition | OcrAndCode | ✓ | — | `tinypix-media-ocr`（待定） | P6 | — |
| 37 | `code.scan` | 二维码与条码识别 | Recognition | OcrAndCode | ✓ | `CodeScanHandler` | `tinypix-media-codes` | P5 | — |
| 38 | `code.generate` | 二维码与条码生成 | Toolbox | GeneratorAndFiles | ✓ | `CodeGenerateHandler` | `tinypix-media-codes` | P5 | — |
| 39 | `capture.screenshot` | 截图 | Toolbox | GeneratorAndFiles | · | — | `tinypix-capture` | P6 | — |
| 40 | `capture.record` | 屏幕录制 | Toolbox | GeneratorAndFiles | · | `CaptureRecordHandler` | `tinypix-capture` | P5 | —（WGC/MF 新） |
| 41 | `color.picker` | 屏幕取色器 | Toolbox | GeneratorAndFiles | · | — | `tinypix-app` | P6 | — |
| 42 | `color.convert` | 颜色值转换 | Toolbox | GeneratorAndFiles | ✓ | — | `tinypix-app` | P6 | — |
| 43 | `file.rename` | 批量重命名副本 | Toolbox | GeneratorAndFiles | ✓ | `FileRenameHandler` | `tinypix-app` | P5 | ✅ `validation.rs` |
| 44 | `file.hash` | 文件校验值 | Toolbox | GeneratorAndFiles | ✓ | `FileHashHandler` | `tinypix-app` | P5 | ✅ SHA-256 工具 |
| 45 | `file.metadata` | 文件与媒体信息 | Toolbox | Settings | ✓ | `FileMetadataHandler` | `tinypix-app` | P5 | ✅ `metadata.rs` |
| 46 | `file.clipboard-image` | 剪贴板图片保存 | Toolbox | GeneratorAndFiles | · | — | `tinypix-app` | P6 | — |
| 47 | `file.batch-history` | 任务历史与批处理队列 | Toolbox | Settings | ✓ | — | `tinypix-app` | P6 | ✅ `history.rs` |
| 48 | `settings.general` | 通用设置 | Settings | Settings | · | — | `tinypix-app` | P6 | ✅ `state.rs` |
| 49 | `settings.engines` | 离线引擎与许可证 | Settings | Settings | · | — | `tinypix-app` | P6 | ✅ `ffmpeg_manager.rs` |
| 50 | `settings.cache` | 缓存管理 | Settings | Settings | · | — | `tinypix-app` | P6 | ✅ `preview_cache.rs` |

## 分层统计

| 维度 | 数量 |
|---|---:|
| 目录工具总数 | 50 |
| 已注册可执行 handler | 40 |
| UI/设置/未实现入口（无媒体 handler） | 10 |
| 3.5.1 Rust 已有可复用能力覆盖的工具 | 27 |
| P0 运行时 oracle 已采集 | 0（待 Windows VM） |
| P0 静态契约已冻结 | 50 / 50 |

## Oracle 采集流程（Windows 10 VM，P1 前执行）

1. 发行基线锁定：`artifacts/TinyPix.exe`（SHA-256 `3b5a3bde4fc79c17212200e741005d68f0ee037dc816dcc23f60e6e93a87a5cb`）与 `artifacts/TinyPix-4.0-Windows-x64-Portable.zip`（`c5fa33028586eb24e23f386584d0246c5ef6efcce65071799308dd4274afaaff`）。
2. 运行 `tools/TinyPix.Smoke --engine <Engines目录> --out <workdir> --checks video`，采集 `video.convert`、`video.gif` 输出文件与源文件 SHA-256。
3. 对 40 个已注册 handler 按 `design/FEATURE-MATRIX.md` 默认参数逐项生成输入样本，记录参数、输出命名、字节数、SHA-256 与错误码。
4. Rust 侧 P3–P5 每个工具的验收必须附与 oracle 的等价比对记录（参数、命名、哈希、源文件只读）。
