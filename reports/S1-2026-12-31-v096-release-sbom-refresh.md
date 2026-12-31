# 12.7 发布包 SBOM 刷新与打包验证（partial）

## 修复内容

- 上轮发现桌面 SBOM 落后于 desktop lock：
  - `reports/sbom-desktop.cdx.json` 440 components；
  - `apps/desktop/src-tauri/Cargo.lock` 478 packages；
  - 缺 34 个包（aes、arbitrary、chrono、lopdf、rayon、zip 等）。
- 执行 `cargo fetch --locked --manifest-path apps/desktop/src-tauri/Cargo.toml`
  补齐缺失 registry 缓存（arbitrary/derive_arbitrary 等）；
- 使用仓库官方生成/校验脚本：
  - `node tests/security/check-supply-chain.mjs --manifest-path apps/desktop/src-tauri/Cargo.toml --sbom reports/sbom-desktop.cdx.json --write-sbom`
    → 写入 **478 packages**，许可检查通过；
  - `node tests/security/check-supply-chain.mjs --write-sbom`
    → 写入主 SBOM **187 packages**，许可检查通过；
- 再次校验：
  - desktop：`478 packages, licenses allowed and SBOM current`（exit 0）；
  - main：`187 packages, licenses allowed and SBOM current`（exit 0）。
- SBOM 更新提交：`cc45a3c5 chore(security): refresh SBOMs for current dependency locks`。

## 重新打包

- 工作树干净下重新运行 `scripts/package-release.ps1 -SkipBuild`；
- 新验证包：
  - `dist/autov-0.1.0-x86_64-pc-windows-msvc.zip`
  - 35,011,468 字节
  - SHA-256：`602d9db3a8dcbd4838d3e820546fbb8e365ae59eb68ed1e4d48a0bca2bfbfbdb`
  - manifest：`git_commit=cc45a3c58fe38f30838974a87ab2de8e1767c2ff`、
    `git_tracked_dirty=false`、7 binaries / 17 files
  - 18 项 checksum 验证通过（脚本解压校验）；
- 包内 SBOM 核验：
  - `sbom-desktop.cdx.json` 哈希与仓库报告一致，
    478 components；
  - `sbom.cdx.json` 哈希与仓库报告一致；
  - 两份 SBOM 均包含在 zip 中。

## 尚未完成（12.7 不勾选）

- 12.7 要求的完整发布评审、B01–B10 对照、R4 约束证据、
  S/D/G/P1 独立门禁核对、ADR/基线迁移/BOM/许可清单逐项评审；
- 12.4 安全与分发审计、12.5 blocking 用例、12.6 用户测试；
- 真实桌面 GUI 验证与自然语言目标路径；
- 因此 12.7、12.2 均保持未完成；整体进度仍 104 / 124。
