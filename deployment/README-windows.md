# 映序 Core / CLI 二进制部署包

本包提供已构建的本地 Core Host 与 CLI 可执行文件，适用于 Windows x64。它不包含尚未实现的 Tauri 桌面壳、WebView2 安装器、FFmpeg 或模型运行时。

## 包内容

- `bin/autov.exe`：JSON CLI，通过本地 IPC 调用 Core Host；
- `bin/autov-core-host.exe`：唯一可写 Core Host；启动时取得工作区单写会话锁；
- `bin/autov-worker.exe`：由 Host 按需启动的受限 Worker 进程；
- `bin/autov-approve.exe`：可信本地审批入口；
- `bin/autov-backup.exe`、`bin/autov-reconcile.exe`：备份与对账工具；
- `manifest.json`：版本、目标平台、Git 提交、构建时间与每个文件的 SHA-256；
- `SHA256SUMS.txt`：可用 `Get-FileHash`/`sha256sum` 核对的校验和清单；
- `sbom.cdx.json`：随包 SBOM 副本；
- `LICENSE`。

同一包目录中的 `autov-approve.exe` 必须与 `autov-core-host.exe` 放在一起，Host 只会从自身同目录寻找可信审批程序。`autov-worker.exe` 也应保持在同目录。

## 解压与校验

```powershell
Expand-Archive .\autov-<version>-<target>.zip -DestinationPath .\autov
$pkg = Get-ChildItem .\autov -Directory | Select-Object -First 1
Get-FileHash "$($pkg.FullName)\autov-<version>-<target>.zip" -Algorithm SHA256
# 与发布页提供的 .zip.sha256 文件核对后，再核对包内 SHA256SUMS.txt
```

## 初次运行

```powershell
# 1. 选择一个本地工作区并启动唯一 Core Host（保持该进程运行）
.\bin\autov-core-host.exe --workspace E:\AutovWorkspace

# 2. 在另一个终端通过 CLI 调用该工作区
.\bin\autov.exe --help
```

不要同时启动两个指向同一工作区的 `autov-core-host.exe`。Host 使用工作区单写锁，第二个实例会被拒绝；请通过 Host 的公开 CLI/Host 请求访问数据，不要直接编辑 `.autov` 下的 SQLite 数据库或 Blob。

权限、备份、恢复与对账仍然按 CLI 输出的结构化错误处理；备份/恢复前请先阅读对应命令帮助。

## 当前边界

- 这是 **Core/CLI 二进制部署包**，不是完整桌面安装器，也不是 Base 正式发布认证。仓库已有独立的最小 Tauri 桌面壳源码（`apps/desktop`），但本 zip 不包含它；图形安装器、桌面完整四视图与桌面依赖 SBOM/审计尚未完成。
- 二进制当前未做代码签名；发布页需同时提供 `.zip.sha256`。校验和不代替可信来源和代码签名，正式发行仍需签名与安装/升级/回滚验收。
- FFmpeg 等外部工具、字体、模型与语音/生成能力不在包内；实际生产前按 Host/Worker 能力探测结果准备。基础手工创作路径不依赖模型。
- 包内二进制仅适用于清单中记录的 `target` 与 Git 提交；跨平台/跨架构需分别构建发布包。
