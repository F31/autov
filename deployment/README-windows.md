# 映序 Core / CLI / 桌面工作台二进制部署包

本包提供已构建的本地 Core Host、CLI 与最小 Tauri 桌面工作台可执行文件，适用于 Windows x64。它不包含 WebView2 安装器、FFmpeg 或模型运行时。

## 包内容

- `bin/autov.exe`：JSON CLI，通过本地 IPC 调用 Core Host；
- `bin/autov-core-host.exe`：唯一可写 Core Host；启动时取得工作区单写会话锁；
- `bin/autov-worker.exe`：由 Host 按需启动的受限 Worker 进程；
- `bin/autov-approve.exe`：可信本地审批入口；
- `bin/autov-backup.exe`、`bin/autov-reconcile.exe`：备份与对账工具；
- `bin/autov-desktop.exe`：最小 Tauri 2 桌面壳（WebView2 运行时需系统已安装）；只通过 `host_request`/`workbench_context` 连接/拉起同目录 Core Host；
- `manifest.json`：版本、目标平台、Git 提交、构建时间与每个文件的 SHA-256；
- `SHA256SUMS.txt`：可用 `Get-FileHash`/`sha256sum` 核对的校验和清单；
- `sbom.cdx.json` 与 `sbom-desktop.cdx.json`：根工作区与桌面独立依赖 SBOM；
- `desktop-cargo.lock`：桌面依赖锁定快照；
- `THIRD_PARTY_NOTICES.md` 与 `licenses/MPL-2.0.txt`：第三方声明与 MPL-2.0 许可文本；
- `install.ps1` / `rollback.ps1` / `uninstall.ps1`：可选的当前用户二进制安装/回滚/卸载脚本（先校验包内 SHA256SUMS；升级前自动备份旧安装；卸载只删除含 Autov 二进制的安装目录，不触碰工作区）；
- `LICENSE`。

同一包目录中的 `autov-approve.exe` 必须与 `autov-core-host.exe` 放在一起，Host 只会从自身同目录寻找可信审批程序。`autov-worker.exe` 也应保持在同目录。

## 解压与校验

```powershell
Expand-Archive .\autov-<version>-<target>.zip -DestinationPath .\autov
$pkg = Get-ChildItem .\autov -Directory | Select-Object -First 1
Get-FileHash "$($pkg.FullName)\autov-<version>-<target>.zip" -Algorithm SHA256
# 与发布页提供的 .zip.sha256 文件核对后，再核对包内 SHA256SUMS.txt
```

## 可选安装

解压并校验后，可运行包根目录的安装脚本（默认装到 `%LOCALAPPDATA%\Autov\bin`）：

```powershell
.\install.ps1
# 或显式把安装目录加入当前用户 PATH
.\install.ps1 -AddToUserPath

# 若升级后需要回到上一次安装版本
.\rollback.ps1

# 卸载二进制（默认不触碰工作区或用户数据）
.\uninstall.ps1 -RemoveFromUserPath
```

安装脚本会先核对包内 `SHA256SUMS.txt` 的所有校验和；默认不修改用户 PATH，不带参数卸载不会删除项目工作区。升级时已有安装会备份到 `<InstallDir>.rollback`，回滚脚本验证备份包含全部预期二进制后才恢复并移除当前安装目录。

## 初次运行

```powershell
# 1. 选择一个本地工作区并启动唯一 Core Host（保持该进程运行）
.\bin\autov-core-host.exe --workspace E:\AutovWorkspace

# 2. 在另一个终端通过 CLI 调用该工作区
.\bin\autov.exe --help

# 3. 或启动桌面工作台（会连接或拉起同目录 Core Host）
$env:AUTOV_WORKSPACE = "E:\AutovWorkspace"
$env:AUTOV_ACTOR = "local-user"
.\bin\autov-desktop.exe
```

不要同时启动两个指向同一工作区的 `autov-core-host.exe`。Host 使用工作区单写锁，第二个实例会被拒绝；请通过 Host 的公开 CLI/Host 请求访问数据，不要直接编辑 `.autov` 下的 SQLite 数据库或 Blob。

权限、备份、恢复与对账仍然按 CLI 输出的结构化错误处理；备份/恢复前请先阅读对应命令帮助。

## 当前边界

- 这是 **Core/CLI/最小桌面壳二进制部署包**，不是完整图形安装器，也不是 Base 正式发布认证。桌面壳当前只提供最小动态工作台与受控 Host 桥接，尚未完成完整四视图画布、辅助抽屉、保存/候选/检查/导出的全部可视化交互与 V096-T05/T07/T08 桌面验收；Windows 安装器/升级/回滚尚未实现。
- 二进制当前未做代码签名；发布页需同时提供 `.zip.sha256`。校验和不代替可信来源和代码签名，正式发行仍需签名与安装/升级/回滚验收。
- FFmpeg 等外部工具、字体、模型与语音/生成能力不在包内；实际生产前按 Host/Worker 能力探测结果准备。基础手工创作路径不依赖模型。
- 包内二进制仅适用于清单中记录的 `target` 与 Git 提交；跨平台/跨架构需分别构建发布包。桌面壳依赖 MPL-2.0 组件，相关声明与许可文本随包提供；完整锁定依赖快照在 `desktop-cargo.lock`。
