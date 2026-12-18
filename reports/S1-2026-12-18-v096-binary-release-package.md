# V0.9.6 发布部署进展：Core/CLI 二进制部署包

> 日期：2026-12-18（UTC+08:00）
> 结论：新增可复现的二进制部署打包流程，并从 release 构建实际生成、校验了 Windows x64 Core/CLI 部署 zip。该包是 **Core/CLI 二进制部署包**，不是完整 Tauri 桌面安装器或 Base 正式发布认证。

## 新增

- `scripts/package-release.ps1`：构建 `autov-app --bins` 的 release 二进制，打包 zip 与 SHA-256，生成 manifest/SHA256SUMS，并自动解压复验；
- `deployment/README-windows.md`：部署布局、解压校验、Host/CLI 启动步骤、同目录审批/Worker 约束与边界；
- `docs/development/release-packaging.md`：发布物生成、包布局、CI/附件与发布边界说明；
- `.github/workflows/release-package.yml`：`workflow_dispatch` 与 `v*` tag 构建部署包，上传 zip 与 `.zip.sha256` artifact；tag 构建附加到 GitHub Release；
- 任务 12.7 发布清单进度补记。

## 本次实际构建产物

本地产物在 `dist/`（按 `.gitignore` 不进入源码提交）：

- 版本/目标：`0.1.0` / `x86_64-pc-windows-msvc`
- zip：`dist/autov-0.1.0-x86_64-pc-windows-msvc.zip`（19,687,343 字节）
- zip SHA-256：`1856ea2dc8c6ca9e3ca1a786cd804b72e8b3d787fa0f13c1c5ae621b90c227bc`
- 随包 ZIP 校验文件：`dist/autov-0.1.0-x86_64-pc-windows-msvc.zip.sha256`
- 包内二进制 6 个：
  - `autov.exe` 9,799,680 字节
  - `autov-core-host.exe` 17,006,080 字节
  - `autov-worker.exe` 5,026,816 字节
  - `autov-approve.exe` 8,944,128 字节
  - `autov-backup.exe` 5,829,120 字节
  - `autov-reconcile.exe` 5,721,088 字节
- `manifest.json`（schema_version 1；product autov-base；profile release；rustc/cargo 1.100.1；git commit `a8fca4b04e996e0699754a23dc15b1bd92c3d014`；built_at_utc `2026-12-18T14:18:25Z`；manifest/SHA256SUMS/zipsum 均无 BOM）
- 随包文件：`DEPLOYMENT.md`、`LICENSE`、`sbom.cdx.json`、`SHA256SUMS.txt`、`manifest.json`、6 个 `bin/*.exe`；共 9 个 manifest 列出文件 + manifest = **10 条解压校验和**。
- `git_tracked_dirty = true`：本地工作区存在用户已删除但未提交的跟踪文档，因此本次使用 `-AllowDirty` 生成本地验证包；正式发布必须从干净提交运行脚本（不带 `-AllowDirty`）。该标记已写入 manifest。

## 验证

| 检查 | 结果 |
|---|---|
| release 构建 | `cargo build --locked --release --target x86_64-pc-windows-msvc -p autov-app --bins` 通过（12m37s） |
| 打包复验 | zip 解压成功；10 条 SHA-256 校验全部一致；manifest 列出 9 个文件；二进制数量 6 |
| CLI 冒烟 | 解压包内 `bin/autov.exe --help` 退出 0 并输出 Commands 帮助 |
| 脚本退出码 | 复跑 `-AllowDirty -SkipBuild` 最新一次 `PACKAGE_EXIT=0` |
| 文档 | 新增部署说明、Release 打包规范与工作流；任务 12.7 保持未完成 |

## 未完成与边界

- 无代码签名、安装器（MSI/EXE installer）、升级/回滚与 H0 目标设备安装验收；正式发行需补齐。
- 包内不包含 Tauri 桌面壳/WebView2、FFmpeg、字体、模型或语音/生成运行时；它是 Core/CLI 部署包，不是完整桌面安装器。
- `.github/workflows/release-package.yml` 尚未在 GitHub 实际触发验证；本地已验证同一打包脚本。
- `dist/` 是忽略目录，二进制作为 Release 附件分发，不提交进 Git。
