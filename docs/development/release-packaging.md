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

`.github/workflows/release-package.yml` 在 `workflow_dispatch` 与 `v*` tag 上运行：干净 checkout → 构建六个 release 二进制 → 运行同一打包/解压校验脚本 → 上传 zip 与 `.zip.sha256` artifact；tag 构建还会把这两个文件附加到对应 GitHub Release。源代码提交不包含 `dist/` 二进制（`.gitignore` 已忽略），发布包作为 Release 附件与校验文件分发。

## 发布边界

- 当前 `dist` 包只包含 Core/CLI 六个二进制，不包含已新增的最小 Tauri 桌面壳（`apps/desktop`）/Windows 安装器。桌面独立 lock 的 440 包 SBOM 已生成到 `reports/sbom-desktop.cdx.json`，`cargo audit --file apps/desktop/src-tauri/Cargo.lock` 为 0 漏洞；但许可门禁发现 `cssparser`、`cssparser-macros`、`dtoa-short`、`option-ext`、`selectors` 5 个 `MPL-2.0` 包不在允许清单内，桌面壳暂不能纳入发布 zip，须先完成许可评审/例外批准或替代依赖。评审事实、构建期/运行期依赖分类与待批准事项见 `docs/security/license-review-desktop-mpl.md`。FFmpeg、字体、模型或语音/生成运行时同样不随包分发。
- 当前二进制未做代码签名。`.zip.sha256` 只证明字节完整性，不代替可信来源与代码签名；正式发布仍需签名、安装/升级/回滚与 H0 目标设备验收。
- 没有 `dist` 附件时不得声称已发布；报告必须记录实际构建的 version/target/commit、zip SHA-256、文件数与校验结果。
- 目标平台与架构由构建目标决定，其他平台需分别构建与校验。
