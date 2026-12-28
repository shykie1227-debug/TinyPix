# LOCAL_RULES.md — TinyPix 4.0 本地运行底线

> 本文件适用于 TinyPix 仓库。开发、调研、构建和发布阶段允许联网；正式 Portable
> 发行物在用户电脑运行时必须完全离线。

## 1. 正式运行时零联网、零上传

- 禁止 HTTP(S)、WebSocket、FTP、SMTP、Socket 外联和任何云 API。
- 禁止上传用户文件、路径、参数、日志、崩溃信息、模型结果或使用数据。
- 禁止遥测、埋点、崩溃上报、更新检查、许可证联网校验和远程功能开关。
- 禁止远程字体、图标、图片、脚本、模型、语言包、编解码器和运行时下载。
- 禁止云 OCR、云转码、云同步、账号登录和生成式 AI 服务。
- Windows 防火墙阻断全部出站后，所有正式工具必须正常工作。

开发/构建期可以使用 NuGet、GitHub、官方源码站和其他依赖来源；进入发行目录的每个
二进制、模型和数据文件必须已本地化、锁定版本并通过哈希与许可证门禁。

## 2. Portable 部署底线

- 正式版本以 `TinyPix-4.0-Windows-x64-Portable.zip` 为准。
- 使用 Unpackaged、self-contained 目录部署；不发布 MSIX、MSI、NSIS 或自解压安装器。
- 默认 `PublishSingleFile=false`。单文件 EXE 只作为**可选附加产物**，不作为正式发行的唯一形态：由 `build/Publish-SingleFile.ps1` 产出，必须同时满足 Windows App SDK 单文件所需的全部 MSBuild 属性（`WindowsPackageType=None`、`SelfContained`、`WindowsAppSDKSelfContained`、`EnableMsixTooling`、`IncludeAllContentForSelfExtract`），并在发布说明中写明"首次启动会把依赖释放到临时目录"。
- 单文件形态同样受便携边界约束：`portable.flag`、`Config`、`Engines` 必须与 `TinyPix.exe` 同目录；改为单文件不得放宽本节与第 3 节的原文件、可变数据目录边界。
- ZIP 内置 `portable.flag`、.NET/Windows App SDK 运行时、Engines、Models、Templates、
  Licenses、第三方声明和构建清单；运行时不得下载缺失项。
- 不要求管理员权限，不创建服务、计划任务、开始菜单项或文件关联。
- 应用不得主动写注册表；窗口和用户设置保存到便携目录文件。
- 软件目录不可写时阻止任务并提示用户把整个目录移动到可写位置，不静默改写
  `AppData`、注册表或其他系统位置。

## 3. 原文件与用户数据保护

- 添加、最近文件、历史和预览只读取源文件；不为内部存档复制、覆盖、移动、改名或删除原文件。用户明确执行导出、转换、保存或“创建重命名副本”时，才可在用户指定输出目录创建结果文件。
- “批量重命名”在 4.0 中表示向用户指定输出目录创建重命名副本，原文件路径保持不变。
- 所有输出服务必须拒绝与任一输入文件相同的规范化路径；该保护不可通过确认框绕过。
- 正式输出只写用户指定目录；同名冲突自动添加 ` (n)`，序列输出使用 `_001`。
- 取消只清理当前任务创建且尚未完成的临时文件，不删除原文件、其他任务缓存或已成功输出。
- 允许的可变数据仅限：
  - `Config/settings.json`
  - `Data/tinypix.db`
  - `Cache/`
  - `Logs/`
  - 用户明确选择的输出目录
- SQLite 只保存路径、参数、任务状态、输出路径和自定义预设；不保存原媒体副本。

## 4. 固定技术与设计边界

- **正式目标（`codex/rust-full-rewrite` 及后续主线）**：Rust 2024 edition + Tauri 2 +
  React 19 / TypeScript / Vite 6 / Tailwind 4；单进程模块化单体（Tauri Shell +
  feature-first Cargo workspace），不建立本地 Web 服务器、Web API 或独立后端服务。
- **C# / .NET 10 / WinUI 3 / Windows App SDK 树仅作为已冻结的行为 oracle 与发行基线**
  保留，在 50 工具全量功能等价验收通过前不得删除；既有 C# 架构合同测试继续对
  oracle 生效。
- Tauri WebView 只作为本地离线壳承载随包 HTML/CSS/JavaScript；禁止远程字体、
  图标、图片、脚本、模型、语言包、CDN、在线预览与运行时资源下载。
- Pencil 与设计规格是正式 UI 的先行门槛；设计冻结前不得编写正式业务页面。
- 旧 Tauri/React/Rust 3.5.1 代码保留为行为基线，达到功能等价前不得删除。
- 设计与依赖事实源见根 `DESIGN.md`。

## 5. 引擎、模型与许可证

- 已冻结的 oracle 引擎组合为 PDFtoImage/PDFium/SkiaSharp（PDF 栅格化）、
  YuNet/MODNet（证件照与背景移除）、Tesseract + 固定中英 `tessdata_fast`（OCR）、
  ZXing.Net（二维码与条形码）；不得静默切换渲染器或识别引擎。
- Rust 重构分支优先复用上述**同一批已冻结资产与成熟实现**：PDFium
  （`pdfium-render`）、ONNX Runtime CPU（`ort` + 哈希匹配的 YuNet/MODNet 权重）、
  Tesseract 与固定 `tessdata_fast`、ZXing（`zxing-rs`）、FFmpeg 8.1.2 受控 LGPL 构建。
  任何引擎替换都必须同步登记 `design/DEPENDENCY-BASELINE.md`、`THIRD_PARTY_NOTICES`
  并附与 oracle 的等价验证证据。
- 证件照与背景移除只使用已冻结且哈希匹配的 YuNet/MODNet；不下载新模型，不建立身份库。
- FFmpeg 8.1.2 只允许受控 LGPL 构建，禁止 GPL、nonfree、x264、x265 和 fdk-aac。
- 依赖、模型、语言数据和原生 DLL 的版本、哈希、许可证与内存边界以
  `design/DEPENDENCY-BASELINE.md` 为准。
- 来源、商用权利或再分发许可不明确的代码、模型和资产不得进入发行包。

## 6. 运行时代码审计

正式 Rust crate、C# oracle 项目与发行目录必须检查并阻断：

- `HttpClient`、`WebClient`、`HttpWebRequest`、网络 `Socket`、邮件客户端等运行时外联。
- Sentry、App Center、Application Insights、Mixpanel 等遥测 SDK。
- 远程 URI、CDN、在线字体、在线帮助页和启动时下载逻辑。
- 自动更新器、后台服务、计划任务、注册表设置存储和文件关联注册。
- 未登记的 EXE、DLL、模型、训练数据和许可证文件。

构建脚本可以联网取得锁定依赖，但必须写入可复核的下载来源、版本和 SHA-256；正式构建
应支持从受控离线缓存重复生成发行目录。

## 7. 完成与验收门槛

- 原文件处理前后 SHA-256 一致。
- 防火墙阻断出站后全部工具正常。
- Process Monitor 与注册表快照确认应用无主动注册表写入和隐式系统目录写入。
- Windows 10 22H2、Windows 11 x64 普通用户 VM 解压后可启动，不依赖系统安装 .NET、
  WebView2、Python、FFmpeg 或数据库。
- 1200×800、900×600、100%/125%/150% 显示缩放、200% 文本缩放、浅色、深色和高对比均可完成主流程。
- 普通文字对比度至少 4.5:1，功能图标和控件边界至少 3:1；酸橙背景使用近黑前景，浅色按钮不得使用低对比酸橙功能图标。
- SBOM、第三方许可证、引擎/模型版本、构建清单与 SHA-256 同时生成。

任何改动违反本文件时必须停止发布；不能用“后续版本再补”绕过底线。
