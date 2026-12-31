# TinyPix Rust 全面重构 · 进度与安全停止日志

> 隐私约定：仅记录仓库相对路径、分支名、短提交号、备份 ID 与哈希，不含本机绝对路径、账号、邮箱、仓库 URL 或凭据。
> 闭环要求：每个功能/阶段必须执行 **验证 → 备份 → 记录日志 → 提交 → 推送 GitHub → 核验 CI**。

## 历史基线

- **2026-12-28**：完成 P0–P7 主链路（`48edc36`..`d73302f`），详见 `docs/rust-rewrite/HANDOFF.md`。
- **2026-12-28**：`55a805c` 记录缓存与 worktree 清理；`a323f3a` 补齐 `build-rust.yml` Linux Tauri 系统依赖。
- **2026-12-29**：`d59ba48` 补齐 `crates/tinypix-app/icons/icon.ico`。远端 `build-rust.yml` Run #3 **Success**（`gates` 5m46s、`package-win` 10m24s，产物 Portable ZIP 121 MB + manifest 65.9 KB）。

## 执行记录

| 日期 (UTC+8) | 阶段 / 检查点 | 分支 / 短 SHA | 状态 | 验证结果 | 备份 ID / Bundle SHA-256（前 12 位） | 备注 / CI |
|---|---|---|---|---|---|---|
| 2026-12-31 | Phase 0 / `cp-p0-baseline` | `codex/rust-full-rewrite` / `d59ba48` | done | `fmt`/`clippy -D warnings` OK, Rust 172 passed, Python 52 passed, LGPL OK | `20261231-025302Z-cp-p0-baseline` / `2abe48c26588` | 新增 `scripts/backup_checkpoint.py` 与本日志；`git bundle verify` 通过；已推送 `670810e` |
| 2026-12-31 | Phase 1 / `cp-p1-ui-shell` | `codex/rust-full-rewrite` / pending | done | Vitest 3/3、`tsc`/`vite build` OK、0 外部 URL、Python 52 passed、`tinypix-app` 1/1 OK | pending | `crates/tinypix-app/ui/` React 19 离线四区桌面壳，输出至 `frontend/dist` |

## 恢复与安全停止记录

_（触发额度熔断或异常中断时，在此追加 `SAFE-STOP` 小节，写明分支、HEAD、备份目录名、SHA-256、未完成项与恢复命令。）_
