# TinyPix Rust 全面重构 · 阶段交接（HANDOFF）

日期：2026-12-28
交接分支：`codex/rust-full-rewrite`
交接基线：`f24d1fc`（P7 完成点）+ 本交接提交

> 本文为**中断恢复与跨 Agent 交接**的事实源：先读本文，再按第 6 节 SOP 恢复现场。
> 隐私约定：全文只使用仓库相对路径、分支名与短提交号；不含本机绝对路径、账号名、邮箱、
> 仓库地址、访问凭据、机器名或个人可识别信息。需要环境相关细节时，到本机工具配置中查阅，不写进仓库。

## 1. 状态快照

| 项目 | 当前事实 |
|---|---|
| 目标 | Rust 2024 + Tauri 2 + React，功能等价替换 4.0 WinUI（C#/.NET 10） |
| 分支 | `codex/rust-full-rewrite`（已推送并建立 upstream 跟踪） |
| 阶段 | P0–P7 交付主链路闭环；**等价验收尚未通过** |
| 冻结 oracle | C# 4.0 handler 树 + 设计稿 + 冻结产物哈希；运行时输出快照待 Windows VM 补采 |
| 旧栈 | C# WinUI 3 树与 3.5.1 `src-tauri/` / `src/` 保留，验收通过前不得删除 |
| 工作区 | 干净（无未提交改动） |

### 与远端 main 的差异（推送前基线）

- `origin/main` 与本地 `main` 一致；`codex/rust-full-rewrite` 领先 `origin/main` **12 个提交**。
- 文件变更 **107 个**：101 新增 / 6 修改，`20960` 行插入、`17` 行删除。
- 6 个 Modified：`.gitignore`、`AGENTS.md`、`CHANGELOG.md`、`DESIGN.md`、`LOCAL_RULES.md`、`PROJECT-INDEX.md`；其余为新增 crate、脚本、测试与阶段文档。

## 2. 已交付阶段与提交

| 提交 | 阶段 | 内容 |
|---|---|---|
| `48edc36` | P0 | 冻结 50 工具基线、产物/模型 SHA-256、`TOOL-EQUIVALENCE-MATRIX.md`、`baseline-manifest.json` |
| `220c92c` | P1 | `tinypix-core` + `tinypix-infra`：类型化错误、Portable 路径、任务队列、SQLite 历史、缓存、日志、ts-rs 绑定；解除 §4 约束闸门 |
| `04748d6` | 依赖 | `tinypix-infra` ts-rs 锁文件同步 |
| `2c1e6ef` | P2 | 迁入 3.5.1 `validation.rs` / `ffmpeg_manager.rs` 已验证资产（SHA-256 引擎校验 + 原子落盘） |
| `76e5c2d` | 依赖 | 升级依赖消除 RUSTSEC 告警、移除未用 `chrono` |
| `5a26336` | P3 | 视频 / GIF 12 工具，LGPL `libopenh264` 执行器与硬门禁 |
| `25809a3` | P4a | 图片 11 工具（`image` / `imageproc` / `kamadak-exif`），100 MP 像素上限 |
| `e112a90` | P4b | 智能证件照 3 工具，`ort` 动态加载冻结 YuNet / MODNet，CPU-only |
| `3a81c09` | P5 | PDF 8 工具 + 码 / 文件 / 录屏 6 工具；`lopdf 0.42`、`pdfium-render`、`rxing`；消除 RUSTSEC-2026-0187 |
| `c709099` | P6a | `tinypix-ipc`：`ExecutorRouter` 冻结 40 工具、`AppServices` 组合根、10 个类型化命令 |
| `399e51d` | P6b | `tinypix-app`：官方 Tauri 2 离线薄壳、10 个命令 shim、严格 CSP、自带离线前端骨架 |
| `f24d1fc` | P7 | `build-rust.yml` 替代失效 .NET CI；`package_rust_portable.py` 产出 Portable ZIP / CycloneDX SBOM / manifest / SHA-256 |

### Workspace 结构（9 个 crate）

```
Cargo.toml (workspace, resolver=3, edition=2024, rust-version=1.88)
├── crates/tinypix-core/          类型化错误、配置、Portable 路径、任务队列、50 工具目录
├── crates/tinypix-infra/         FFmpeg 引擎、设置、历史、缓存、日志
├── crates/tinypix-media-video/   视频 / GIF 12
├── crates/tinypix-media-image/   图片 11
├── crates/tinypix-media-idphoto/ 证件照 3
├── crates/tinypix-media-pdf/     PDF 8
├── crates/tinypix-media-tools/   码 / 文件 / 录屏 6
├── crates/tinypix-ipc/          组合根 + 40 工具路由 + 类型化命令 + ts-rs
└── crates/tinypix-app/          Tauri 2 薄壳 + 离线前端骨架
```

40 个可执行 handler 的等价覆盖：视频/GIF 12 + 图片 11 + 证件照 3 + PDF 8 + 工具箱 6。
`ROUTER_TOOLS: [&str; 40]` 与 `baseline-manifest.json` 由契约测试机读比对，防止漂移。

## 3. 关键决策与红线

- **成熟方案优先**：`lopdf`、`pdfium-render`、`rxing`、`ort`、`image`、`tauri 2`、`ts-rs` 等，不手写同类轮子。
- **漏洞处置**：`lopdf 0.36 → 0.42`（RUSTSEC-2026-0187）；Tauri 引入的 `quick-xml` 问题通过 workspace `rust-version` 提到 1.88 + `plist 1.11.0` 带动升级解决，并同步修复 11 处 `clippy::collapsible_if`（改 let-chain）。
- **离线红线**：运行时 0 网络/遥测客户端；`cargo tree -i ureq` 确认 `ureq` 仅为 `ort-sys` 构建期依赖。
- **Portable 红线**：`portable.flag`、输出目录 ≠ 输入路径、原文件只读、不写注册表、不自动更新、严格 CSP、无 `devUrl` / updater。
- **LGPL 红线**：强制 `libopenh264`，禁止 `libx264` / `libx265` / `libfdk-aac`；引擎与模型以冻结 SHA-256 校验后原子落盘。
- **0 崩溃unwrap / 0 unsafe**：类型化 `TinyPixError` 贯穿，契约测试扫描禁用字面量。
- **`frontendDist` 决策**：Windows VM / 真实 UI 产物不可用，改用壳内自带离线前端骨架；React 1:1 重建留待后续。

## 4. 门禁结果（交接前最终复核）

| 门禁 | 结果 |
|---|---|
| `cargo test --workspace` | **172 passed** |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo fmt --all -- --check` | 通过 |
| `cargo audit --no-fetch` | **0 漏洞** |
| Python 契约 + 打包器测试 | **52 passed** |
| `git diff --check` | 通过 |
| 端到端打包冒烟 | 26 个包内文件、634 个 SBOM 组件，ZIP 与 `.sha256` 一致 |

常用命令见 `PROJECT-INDEX.md`；macOS 上 pytest 需加 `--basetemp` 指向临时目录，否则沙箱下默认临时目录报 EEXIST。

## 5. 未完成 / 阻塞项（交接重点）

1. **React UI 1:1 重建**与 10 个 UI / 设置入口 —— 当前仅为离线骨架，不能声称界面等价。
2. **`capture.record` 引擎未接线** —— 仅 `cfg(windows)` 下 H.264 预检占位；非 Windows 返回冻结错误「此电脑缺少可用的 Windows H.264 编码器」。WGC + Media Foundation 尚未实现。
3. **随包引擎实测** —— `pdfium.dll` / `onnxruntime.dll` 与 YuNet / MODNet 模型哈希；`pdf.to-image` / `pdf.compress` 当前只验证「引擎缺失时返回类型化错误」。
4. **Windows 干净机验收** —— 断网、100/125/150% 缩放、只读目录、注册表/Light-Dark/UIA 等。
5. **C# oracle 运行时输出与 SHA-256 快照补采** —— 等价验收通过前不删 C# 旧栈。
6. **CI 真机验证** —— `build-rust.yml` 在 `windows-latest` 上实际跑通、产物与布局校验通过。

> 结论：**代码与交付链路闭环，但产品级等价验收未完成**。后续 Agent 不得据目录存在推断功能已完成。

## 6. 中断恢复 SOP

```bash
git status -sb                       # 确认处于 codex/rust-full-rewrite 且干净
git log --oneline -6                 # 确认 HEAD
# 先读 LOCAL_RULES.md、DESIGN.md、PROJECT-INDEX.md、本文
# 再按 docs/rust-rewrite/P*.md 查具体阶段细节
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo audit --no-fetch
pytest -q tests/test_v4_design_contracts.py tests/test_v4_architecture_contract.py \
          tests/test_rust_rewrite_contract.py tests/test_rust_portable_package.py
git diff --check
```

出包与 CI：`.github/workflows/build-rust.yml`、`scripts/package_rust_portable.py`；复用既有
`build/Get-FfmpegEngine.ps1` 与 `build/verify-portable-layout.ps1`。打包器拒绝非空输出目录。

## 7. 文档索引

`docs/rust-rewrite/`：`P0-BASELINE.md`、`P1-CORE.md`、`P2-LEGACY-MIGRATION.md`、`P3-VIDEO-GIF.md`、
`P4A-IMAGE.md`、`P4B-IDPHOTO.md`、`P5A-PDF.md`、`P5B-TOOLS.md`、`P6A-IPC.md`、`P6B-TAURI.md`、
`P7-PACKAGING.md`、`TOOL-EQUIVALENCE-MATRIX.md`、`baseline-manifest.json`。
留痕：`CHANGELOG.md`、`PROJECT-INDEX.md`、`AGENTS.md`、`LOCAL_RULES.md`、`DESIGN.md`。
