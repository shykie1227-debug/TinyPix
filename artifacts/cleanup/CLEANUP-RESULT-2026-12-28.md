# TinyPix 项目目录与关联工作区清理记录

- 执行时间：2026-12-28 18:05–18:18（GMT+8）
- 扫描根：`<project-root>`（`TinyPix`；含仓库 `<repo-root>`）
- 判定依据：沿用 [CLEANUP-SCAN-2026-10-21.md](../CLEANUP-SCAN-2026-10-21.md) 分类标准，确认 `tracked=0`、零引用、无未提交重要变更、保留冻结产物与唯一构建源后执行。

---

## 一、第一阶段：项目目录内低风险项清理（18:05:13）

共清理 **5 个目标（15 个文件 + 1 个空目录），合计 331,645 B（323.9 KiB）**：

| 分类 | 相对路径 | 文件数 | 字节 | 核查依据 | 移除验证 |
| --- | --- | ---: | ---: | --- | --- |
| E-system-meta | `.DS_Store` | 1 | 6,148 | Finder 元数据缓存，仓外，零引用 | 已移除 |
| E-runtime-cache | `.pytest_cache/` | 5 | 7,818 | 误在父目录跑 pytest 产生的缓存，仓外，零引用 | 已移除 |
| E-runtime-cache | `3.5pro/.pytest_cache/` | 5 | 9,054 | `.gitignore:36`，`tracked=0`，零引用，自动重建 | 已移除 |
| A-generated-cache | `3.5pro/crates/tinypix-app/gen/` | 4 | 308,625 | `.gitignore:29`（`tauri-build` 每次构建重生 schema），`tracked=0`，零引用 | 已移除 |
| E-empty-dir | `3.5pro/artifacts/ci/` | 0 | 0 | 空目录（2026-10-14 创建），`tracked=0`，零引用 | 已移除 |

逐文件大小、SHA-256、权限位与 mtime 见：
- [cleanup-manifest-20261228-180513.txt](cleanup-manifest-20261228-180513.txt)
- [cleanup-meta-20261228-180513.json](cleanup-meta-20261228-180513.json)

---

## 二、第二阶段：归档、旧 worktree 移除、重复运行时清理与 `cargo clean`（18:14–18:18）

### 1. 归档 `639a/3.5pro` 独有未跟踪文件
- 已将 `UI设计/`、`docs/产品优化实施方案.md`、`docs/产品优化策略.md`、`桌面媒体工具UI设计模式调研报告.md`、`.codex/`、`.workbuddy/` 共 **34 个文件（407,765 B）** 完整归档至 `<project-root>/archive/worktree-639a-2026-12-28/`（附 `ARCHIVE-MANIFEST.json`），逐文件 SHA-256 校验 **100% 一致**。
- 已将 `2026-07-16.md`、`2026-12-28.md` 复制接续至 `<project-root>/.workbuddy/memory/`（零覆盖）。

### 2. 已移除的旧 worktree 与目录外重复项
- 通过 `git worktree remove` 规范移除 4 个已合入 `main` 的 detached worktree（含空父目录与残留 `.DS_Store`）：
  - `<home>/.codex/worktrees/456c/3.5pro`（5.6 MB @ `99b655a`）
  - `<home>/.codex/worktrees/c6f0/3.5pro`（19 MB @ `874fbec`）
  - `<home>/TinyPix-worktrees/tinypix-repair`（5.6 MB @ `99b655a`）
  - `<home>/.codex/worktrees/639a/3.5pro`（951 MB @ `80d1942`，归档校验通过后移除）
- 移除 `<home>/.codex/` 内无引用的重复/旧备份/临时项（确认无活跃 Codex/Cargo/Dotnet 进程）：
  - `backup/20260709-110844/`（438 MB，旧 `logs_2.sqlite` 备份）
  - `downloads/dotnet-sdk-10.0.302-osx-x64.tar.gz` 及同目录 `dotnet-install.sh` / `.sha512`（224 MB）
  - `runtimes/dotnet-10/`（607 MB，与 `<project-root>/.workbuddy/tools/dotnet` 同为 `10.0.302`）
  - `cache/`（89 MB，远程插件目录缓存）
  - `.tmp/bundled-marketplaces/openai-bundled.staging-2267093d-41ea-440c-bfd9-83056b602599/`（67 MB，残留 staging 目录）
- 保留 `<home>/.codex/.tmp/plugins`、`.tmp/bundled-marketplaces/openai-bundled` 与全部 `.lock` / `sessions` / `sqlite` / `skills` / `plugins` / 配置数据。

### 3. `cargo clean`
- 执行 `cargo clean` 移除 **99,015 个文件，15.4 GiB**（清除此前多轮编译累积的 16 组 `ort-sys` 等冗余产物）。

### 4. 体积前后对比

| 位置 | 清理前 | 清理 + 回归重建后 | 净变化 |
| --- | ---: | ---: | ---: |
| `<home>/.codex` | 2.8 GB | **563 MB** | **−2.2 GB** |
| `<repo-root>/target` | 15.4 GiB（`cargo clean` 实删） | **3.0 GB**（干净重建） | **−12.4 GiB** |
| `<repo-root>`（`3.5pro`） | ~13.0 GB | **4.0 GB** | **−9.0 GB** |
| 宿主机 `/System/Volumes/Data` 可用 | 343 GiB | **352 GiB** | **+9 GiB** |

---

## 三、保守保留项（未删除）

| 路径 | 体积 | 原因 |
| --- | ---: | --- |
| `.cache/ffmpeg/ffmpeg-master-latest-win64-lgpl.zip` | 107.9 MiB | F 类保留：唯一本地 FFmpeg 引擎源，VM 直连 GitHub 极慢 |
| `artifacts/TinyPix.exe` / `TinyPix-4.0-Windows-x64-Portable.zip` | 442.0 MiB | P0 冻结 oracle 产物，SHA-256 校验未变 |
| `artifacts/baseline/` | 333.2 MiB | C 类中风险：上一代唯一回退二进制（属主 `root`） |
| `.superpowers/sdd/progress.md` 与历史 `.log` / `vm/logs/` | ~12 KB | 历史台账与取证日志 |
| `<project-root>/new/3.5pro` → `../3.5pro` | 0 B | 兼容符号链接 |
| `<project-root>/.workbuddy/tools/dotnet` | 607 MB | 唯一保留的 `.NET 10.0.302` SDK |
| `artifacts/vm-cleanup-20261021/config.pvs.orig` 与 30 组重复截图 | — | Git 已跟踪设计/审计证据 |

---

## 四、删除后功能与完整性验证

| 检查项 | 结果 |
| --- | --- |
| `cargo test --workspace --offline`（干净重建） | **172 passed, 0 failed**（含全部 8 个库 crate + `tinypix-app` + doc-tests） |
| `crates/tinypix-app/gen/` 自动重建 | 通过（312 KB，被 `.gitignore` 忽略不污染工作区） |
| Python 合同 + 打包测试 | **52 passed** |
| `git worktree list` | 仅剩主仓（`codex/rust-full-rewrite`） |
| `git fsck --connectivity-only` | 通过（仅正常悬空对象，无损坏） |
| WorkBuddy `.NET SDK` (`--list-sdks`) | `10.0.302` 正常 |
| 冻结产物 SHA-256（`TinyPix.exe` / `Portable.zip` / `ffmpeg.zip`） | 全部与基线一致 |
| 归档目录 `archive/worktree-639a-2026-12-28/` | 34 文件 SHA-256 逐一校验通过 |
| 已删路径复核 | 全部确认移除 |
