# 二进制发布与部署包

发布版本必须提供可部署的二进制包，而不是只交付源码或静态设计原型。当前 Base 的发布物是 **Core Host / CLI 部署包**；Tauri 桌面壳与图形安装器尚未实现，不能把当前包称为完整桌面安装器或 Base 正式发布认证。

## 生成

```powershell
./scripts/package-release.ps1
```

脚本执行：

1. `cargo build --locked --release --target <rustc host> -p autov-app --bins`，构建 `autov`、`autov-core-host`、`autov-worker`、`autov-approve`、`autov-backup`、`autov-reconcile` 六个可执行文件；
2. 复制二进制、`LICENSE`、`reports/sbom.cdx.json` 和 [Windows 部署说明](../../deployment/README-windows.md)；
3. 写入 `manifest.json`（版本、目标、Git 提交、构建时间、文件大小与 SHA-256）和 `SHA256SUMS.txt`；
4. 生成 `dist/autov-<version>-<target>.zip` 与同名 `.zip.sha256`；
5. 解压刚生成的 zip 到临时目录，逐项校验 `SHA256SUMS.txt`、manifest 与二进制数量，并运行 `autov.exe --help` 冒烟检查。

只生成非发布的本地验证包时可用 `-AllowDirty`；脚本会把工作区跟踪文件是否脏写入 manifest。正式发布必须从干净的发布提交构建，不得带 `-AllowDirty`。`-SkipBuild` 只用于复验已存在的 `target/<target>/release` 二进制。

## 包布局

```text
autov-<version>-<target>/
  bin/autov.exe
  bin/autov-core-host.exe
  bin/autov-worker.exe
  bin/autov-approve.exe
  bin/autov-backup.exe
  bin/autov-reconcile.exe
  DEPLOYMENT.md
  LICENSE
  manifest.json
  sbom.cdx.json
  SHA256SUMS.txt
```

`autov-approve.exe` 必须与 `autov-core-host.exe` 位于同一目录（Host 只从自身同目录寻找可信审批程序）；`autov-worker.exe` 同样随包提供。部署者将 `bin` 加入 PATH 后，以 `autov-core-host.exe --workspace <dir>` 启动唯一写宿主，再用 `autov.exe` CLI 调用。同一工作区不能同时运行两个 Host 实例。

## CI 与发布附件

`.github/workflows/release-package.yml` 在 `workflow_dispatch` 与 `v*` tag 上运行：干净 checkout → 构建六个应用 release 二进制与 Tauri 桌面二进制（共七个）→ 运行同一打包/解压校验脚本 → 上传 zip 与 `.zip.sha256` artifact；tag 构建还会把这两个文件附加到对应 GitHub Release。源代码提交不包含 `dist/` 二进制（`.gitignore` 已忽略），发布包作为 Release 附件与校验文件分发。

## 发布边界

- 当前 `dist` 包包含 7 个二进制：Core/CLI 六个 + `autov-desktop.exe`，并附 `sbom-desktop.cdx.json`、`desktop-cargo.lock`、`THIRD_PARTY_NOTICES.md` 与 `licenses/MPL-2.0.txt`。2026-12-19 项目所有者要求将 `MPL-2.0` 加入全局 `allowed_licenses`；当前供应链检查通过（161 packages，licenses allowed，SBOM current；桌面 SBOM 458 组件），2027-01-01 所有者/法务确认开源推进，`THIRD_PARTY_NOTICES.md` 覆盖 Windows normal 248 个候选、缺失 0。桌面壳仍是最小工作台，不是完整四视图安装器；Windows MSI/EXE 图形安装器、代码签名与真实 GUI 验收仍待完成。FFmpeg、字体、模型或语音/生成运行时同样不随包分发。
- 包根含 `install.ps1` / `rollback.ps1` / `uninstall.ps1`：安装前校验全部 SHA256SUMS，默认当前用户目录且不改 PATH；已有安装升级前备份到 `<InstallDir>.rollback`，回滚脚本验证备份后恢复；卸载只删除含 Autov 二进制的安装目录。当前验证包安装/升级/回滚/卸载演练 **7/7** 通过（见 [2027-01-02 发布清单复核](../../reports/S1-2027-01-02-v096-release-12.7-base-checklist-recheck.md)）；它们仍不是 MSI/EXE 图形安装器，代码签名与 H0 安装验收仍待完成。
- 当前二进制未做代码签名。`.zip.sha256` 只证明字节完整性，不代替可信来源与代码签名；正式发布仍需签名、H0 目标设备验收与最终发布评审（当前验证包安装/升级/回滚脚本演练已 7/7 通过）。
- 没有 `dist` 附件时不得声称已发布；报告必须记录实际构建的 version/target/commit、zip SHA-256、文件数与校验结果。
- 目标平台与架构由构建目标决定，其他平台需分别构建与校验。
