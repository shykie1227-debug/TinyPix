# TinyPix Rust 全面重构 · P7 Rust CI 与 Portable 出包

日期：2026-12-28
分支：`codex/rust-full-rewrite`（基于 `399e51d` P6b）

## 📋 阶段档案

- **目标**：用 Rust 出包链路替代自 2026-10-21 起因 `System.Security.Cryptography.Pkcs 8.0.1` NU1902/NU1903 + `TreatWarningsAsErrors` 连续失败的 `.NET/WinUI` `build-exe.yml`；产出符合 `LOCAL_RULES.md` §2 的 Portable ZIP、CycloneDX SBOM、依赖清单、构建清单与 SHA-256。
- **新增**：`.github/workflows/build-rust.yml`、`scripts/package_rust_portable.py`、`tests/test_rust_portable_package.py`。
- **复用既有资产（不重复造轮子）**：`assets/Portable/` 模板、`build/Get-FfmpegEngine.ps1`（构建期受控 LGPL 引擎）、`build/verify-portable-layout.ps1`（Windows 布局门禁）、`THIRD_PARTY_NOTICES`、`Cargo.lock`。打包器只用 Python 标准库（含 `tomllib`），不引入 SBOM wheel。

## 一、CI 结构

| Job | Runner | 门禁 |
|---|---|---|
| `gates` | ubuntu-latest | `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、Python 合同 + 打包器测试、禁用编码器字面量扫描、`cargo audit` |
| `package-win` | windows-latest | `cargo build --release -p tinypix-app` → `Get-FfmpegEngine.ps1 -PortableRoot` → 打包器组装 → `verify-portable-layout.ps1` → 上传 ZIP / SHA-256 / 清单 |

工作流不含 `setup-dotnet`、`dotnet build/test`、`msbuild`；Python 合同测试对此做机读断言，避免旧链路回归。**构建期**下载仅限受控 LGPL FFmpeg 引擎与 Rust crate，运行时零联网。

## 二、打包器行为

`scripts/package_rust_portable.py --exe <release binary> --output <portable root> [--engine ...] [--license ...] [--zip ...]`

1. 拒绝非空输出目录（不覆盖用户成果）；从 `assets/Portable/` 复制模板并创建 9 个必需目录。
2. 用 `tinypix_core::Config` 的形状重写 `Config/settings.json`（`portable_root` / `output_dir` / `max_concurrent_jobs` / `preview_cache_ttl_secs`），避免旧 WinUI `schemaVersion` 设置让 `SettingsStore::load()` 反序列化失败。
3. 复制二进制为 `TinyPix.exe`；`--engine` 放入 `Engines/`，`--license` 与根 `THIRD_PARTY_NOTICES` 放入 `Licenses/`。
4. 从 `Cargo.lock` 生成 `sbom.cdx.json`（CycloneDX 1.5，每包 `pkg:cargo/name@version` purl 与 checksum）、`dependencies.json`。
5. 生成 `build-manifest.json`（`product: TinyPix 4.0`、`runtimeIdentifier: win-x64`、`runtime: rust-2024-tauri-2`、逐文件 SHA-256 + 大小、随包引擎名）。
6. 自检 8 个必需文件 / 9 个必需目录（与 PowerShell 门禁一致）；可选产出确定性 ZIP（排序文件名、固定时间戳）与 `.zip.sha256`。

## 三、验证门禁

| 门禁 | 结果 |
|---|---|
| Python 合同 + 打包器测试 | 52 passed（新增 P7 契约 1 项 + 打包器 4 项） |
| 端到端打包冒烟 | 26 个包内文件、634 个 SBOM 组件、ZIP 与 SHA-256 sidecar 一致 |
| `cargo test --workspace` / Clippy / fmt / audit | 与 P6b 相同门禁保持全绿（172 / 0 警告 / 0 漏洞） |
| `git diff --check` | 通过 |

TDD 顺序：先加 P7 契约 → `1 failed, 13 passed` 红灯 → 实现打包器、测试与 CI → 全绿。

## 📊 阶段复盘卡（P7 → 验收）

- 完成度：P0–P7 主链路闭环（内核 → 40 工具 → IPC → Tauri 壳 → CI/Portable/SBOM）。
- 关键收益：Rust 出包不再依赖 .NET SDK/NuGet；SBOM 直接从锁文件生成，许可证与随包引擎清单可审计。
- 遗留（真正的完成边界，需在 Windows 10/11 干净机验收）：
  1. React UI 1:1 重建与 10 个 UI/设置入口（当前 `frontend/dist/` 仅为离线骨架）；
  2. `capture.record` WGC + Media Foundation 引擎未接线；
  3. 随包 `pdfium.dll` / `onnxruntime.dll` 与 YuNet/MODNet 冻结模型哈希实测；
  4. C# oracle 运行时输出/SHA-256 快照补采，等价通过后才能删 C# 旧栈；
  5. 断网、缩放 100/125/150%、只读目录、注册表与 Portable 根目录门禁。
