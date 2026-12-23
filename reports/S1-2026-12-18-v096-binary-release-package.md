# V0.9.6 发布部署进展：Core/CLI 二进制部署包

> **范围纠正（2026-12-23）**：用户指出移动端从未设计/批准。M1–M3 移动基线、移动专属 CSS（单列恢复/jobs 行/底部导航）与对应专用报告已回退移除；本页中 mobile/M1–M3 段落仅为撤回前历史记录，**不作为当前验收依据**。见 [范围纠正报告](S1-2026-12-23-v096-r4-ui-scope-correction.md)。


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

## 2026-12-19 补记：桌面壳纳入部署包

- 许可策略更新后，`scripts/package-release.ps1` 同时构建/收集 `autov-desktop.exe`，并复制 `sbom-desktop.cdx.json`、`desktop-cargo.lock`、`THIRD_PARTY_NOTICES.md`、`licenses/MPL-2.0.txt`。
- 重新构建最新 workbench 的桌面 release（4m57s），并重新生成/解压校验部署包。
- 新产物（`dist/`，Git 忽略）：`autov-0.1.0-x86_64-pc-windows-msvc.zip`，25,542,685 字节，SHA-256 `3258026d277daf6758ce7cdf273cadd6c922f80f93f162f6d8e298e5be85f221`。
- manifest：git commit `e32b0f6c326435ccb1c9b1b51ce5a58586b1eb32`，built_at_utc `2026-12-19T01:05:39Z`，`git_tracked_dirty=true`（用户工作区旧文档删除未提交；正式发布仍须从干净提交重建）。
- 二进制 **7 个**：六个 Core/CLI + `autov-desktop.exe`（18,505,728 字节）；manifest 列出 **14 个文件**，加 manifest 共 **15 条解压校验和**，全部一致；`autov.exe --help` 冒烟通过。
- 解压包内 `bin/autov-desktop.exe` 使用临时工作区启动 5 秒保持运行（`AUTOV_NO_AUTOSTART=1`），随后终止并清理。
- 仍未完成：Windows MSI/EXE 安装器、代码签名、升级/回滚、真实桌面四视图交互验收与 H0 目标设备验证。

## 2026-12-19 补记：随包安装/卸载脚本

- 新增 `deployment/install.ps1` / `uninstall.ps1` 并纳入部署包：安装前逐项校验包内 `SHA256SUMS.txt`；默认安装到 `%LOCALAPPDATA%\Autov\bin`；仅显式 `-AddToUserPath` 才修改当前用户 PATH；卸载仅删除含全部预期 Autov 二进制的安装目录，不触碰工作区与用户数据。
- 重新生成 zip：`autov-0.1.0-x86_64-pc-windows-msvc.zip`，25,545,232 字节，SHA-256 `c6fbc76d84b4aabdb9b3a7e119a650b7c7e6b9ae43106d6d0a54531353e334e6`；manifest 列出 16 个文件、加 manifest 共 17 条解压校验和全部通过。
- 解压 zip 后在临时目录执行 install.ps1：安装 7 个 exe、NOTICE/MPL 许可文本存在、安装目录 `autov.exe --help` 退出 0；执行 uninstall.ps1 后安装目录被删除，预置 workspace sentinel 保留。安装/卸载脚本退出码均为 0。
- 仍不是 MSI/EXE 图形安装器：没有开始菜单/桌面快捷方式、系统级安装、签名与升级/回滚验收。

## 2026-12-19 补记：Host 协议 11 重新打包

- Host 协议升至 11（新增项目交付汇总 `list_project_acceptance_reports` 与 CLI `delivery list`）后，重新执行 release 构建与打包：Core/CLI 16m04s、Tauri 桌面壳 14m41s，脚本解压复验与 `autov.exe --help` 通过，帮助中已包含 `delivery list --project <id>`。
- 最新产物：`dist/autov-0.1.0-x86_64-pc-windows-msvc.zip`，25,564,975 字节，SHA-256 `fc7dcd684d02f1005f2f19b86d9b7e6ceb3eb8bf0ce3235f00820b928e8692bf`。
- manifest：git commit `e4dd81aac031c45e2dd45f2f5dd2ee42ef3308f3`，built_at_utc `2026-12-19T02:05:20Z`，`git_tracked_dirty=true`（本地用户工作区旧文档删除未提交；正式发布需从干净提交重建），7 个二进制、16 个 manifest 文件、17 条 SHA-256 解压校验全部一致。

## 2026-12-19 补记：嵌入最新检查定位与导出冲突修复

- 桌面壳增量 release 重建（4m20s）嵌入最新 workbench JS（检查问题定位选区、导出 head 冲突自动刷新 Revision、错误下一步等），Core/CLI 二进制沿用协议 11 release 构建；重新打包并解压校验。
- 最新产物：`dist/autov-0.1.0-x86_64-pc-windows-msvc.zip`，25,568,796 字节，SHA-256 `5a59f21a14648047b64b7dd06a2d34867c007f3229530fc11b4a4193602afdd1`。
- manifest：git commit `7ca2ca89520a2fe1224b26bdc321abbc999f2038`，built_at_utc `2026-12-19T02:17:34Z`，`git_tracked_dirty=true`（本地用户旧文档删除未提交；正式发布需从干净提交重建）；7 个二进制、16 个 manifest 文件、17 条解压校验全部一致。

## 2026-12-19 补记：升级备份与回滚脚本

- `install.ps1` 在已有安装上升级前备份当前安装到 `<InstallDir>.rollback`；新增 `rollback.ps1`，验证备份含全部预期 Autov 二进制后恢复旧安装并清理备份；`uninstall.ps1` 仍不触碰 workspace。
- 重新构建最新桌面资源（3m07s）并打包：最新 `dist/autov-0.1.0-x86_64-pc-windows-msvc.zip`，25,570,046 字节，SHA-256 `d38dc1ecc4305de06c543348e5b3edbac29bc203f95691c2930d102713bd7191`；manifest commit `26d233aa5ff78f2fef5f2d9d1593c4973f4a7f14`，built_at_utc `2026-12-19T02:23:42Z`，7 个二进制、17 个 manifest 文件、18 条校验和全部一致。
- 临时目录实测：首次安装退出 0 → 写入 old-marker → 再次安装生成 `.rollback` 备份 → `rollback.ps1` 退出 0 且 old-marker 恢复、备份清理 → `uninstall.ps1` 退出 0，预置 workspace sentinel 保留。
- 这是脚本级升级/回滚验证，不是 MSI/EXE 图形安装器、代码签名或系统级升级服务验收。

## 2026-12-19 补记：R4 三栏界面打包

- 按 R4 视觉/信息架构重构 workbench 后重新构建桌面壳（3m03s）并打包：最新 zip `dist/autov-0.1.0-x86_64-pc-windows-msvc.zip`，25,572,075 字节，SHA-256 `b6d81eaa2e02e58c7d4eac8bf3d2596f95c3cc05f844635b6cf2121b4d33f04a`；解压校验 18 条全部一致。
- 同时修复 Tauri 桥接对 `list_projects` 的响应变体：Host 实际返回 `project_cards`，不再是 `projects`；桥接与测试已同步。

## 2026-12-19 补记：R4 布局增强打包

- 补齐 rail/storyboard/timeline/transport 与品牌文案后重新构建桌面壳（2m57s）并打包：最新 zip 25,573,462 字节，SHA-256 `02a64a7c830e8bbd41c8cf0a3fefff5dfdf395b1d84189a41a7d84270710f50a`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：动态 Revision 故事板打包

- 接入 `revision_get` 动态 Composition 后重建桌面壳（4m28s）并打包：最新 zip 25,574,238 字节，SHA-256 `cd6515788b5bba6b0aed8aeb2d449b532eedb00081a098a23a81728c94801f5c`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：Canvas 预览层打包

- 加入真实 scene text/image/rect preview layers 后重建桌面壳（3m31s）并打包：最新 zip 25,574,631 字节，SHA-256 `63aa4f756d750bf209ffbcb1cf7996b0b4c1bdcb0e5341ae268fd41dac94a50d`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：动态首页/项目页打包

- 加入首页/我的项目动态页面后重建桌面壳（5m09s）并打包：最新 zip 25,575,245 字节，SHA-256 `ecc77edb46d95c07ae987e9b55b19af19c0c914e1c1ba384e24680635dcd7c70`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：动态交付历史页打包

- 加入交付历史动态页面后重建桌面壳（1m47s）并打包：最新 zip 25,575,808 字节，SHA-256 `af287382aa87909f66288c7946fcf4ea21fd49667fb0a87a1e05a895260a49cc`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：动态素材库页打包

- 加入素材库动态页面后重建桌面壳（4m18s）并打包：最新 zip 25,576,998 字节，SHA-256 `c95a56325d9f00b3faa94ce3d7de2a4bccfb97c69fd0e646ba0a86c23aa811c0`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：Host 协议 12 与任务中心页打包

- 新增 Host `ListProjectJobs`/`Jobs` 与 CLI `jobs list` 后，重建 Core/CLI release（5m04s）与 Tauri 桌面 release（14m27s）并打包：最新 zip 25,587,781 字节，SHA-256 `0e756cea747ea9fafaecc7e13d6cf635e322b71ae4863b07f4217d3d83452cd0`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：素材引用操作打包

- 加入素材引用/移除项目引用 UI 后重建桌面壳（2m40s）并打包：最新 zip 25,589,193 字节，SHA-256 `926048d9feec4150cb21b2b2e6b3dc14eb36f69a36f0730802ba9b19eddc1a2b`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：设置页打包

- 加入运行时设置页与 workspaceId 注入后重建桌面壳（4m12s）并打包：最新 zip 25,589,611 字节，SHA-256 `f8be1552fd647e0f5433865aa4f345c75c03b06993fcf820678bc4e568149186`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：Inspector 文本预演打包

- 加入选中 Text 图层预演/差异/采用后重建桌面壳（3m52s）并打包：最新 zip 25,590,400 字节，SHA-256 `1a3fd617764e3352eadf07c47b8415a6c99a60c29b4c5fe2509c929e1ae3a307`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：可点击时间轴图层打包

- 把时间轴真实 layer 项改为可选按钮，点击更新稳定 object 选区并打开文本预演 Inspector；重建桌面壳（2m55s）并打包：最新 zip 25,590,807 字节，SHA-256 `42a823f59346a0623dca55a0214e70239c1d921eba409021ba80cdd7a61d2d49`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：画布层直接选择打包

- 画布真实 Text/Image/Rect 预览层改为可点击选择并按真实文本颜色/字号渲染；重建桌面壳（5m01s）并打包：最新 zip 25,590,963 字节，SHA-256 `70b2632ad6c93e58725b54a0eee7d086fef14ac6b9fe7b6abdb15cf6c6c7a522`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：任务取消打包

- 加入任务中心取消动作后重建桌面壳（4m59s）并打包：最新 zip 25,590,873 字节，SHA-256 `1b380048af71b6d8d7d98b49e3407651c6e0867387ba66557dbf0f79e39d784f`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：Job Kind/进度展示打包

- 任务卡补充真实 kind、节点进度与 phase 后重建桌面壳（5m58s）并打包：最新 zip 25,591,315 字节，SHA-256 `b5e0874687a4f935ddffff71fa418ee3049dba72ae2beccdbc2037b97373babb`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：视频检查详情打包

- 检查问题面板补充 severity/message/suggestion/evidence/missing_evidence 与 counts 分项后重建桌面壳（6m16s）并打包：最新 zip 25,591,975 字节，SHA-256 `cca50e06cbd5ff0ae0a5e6c44d84ea2c6ae33439957c603c7130d4a03fa4ba3e`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：Inspector 文本选区替换打包

- 加入文本选区局部替换后重建桌面壳（5m09s）并打包：最新 zip 25,592,448 字节，SHA-256 `4778d9fe220fea1fa4bd9a3cc65105681c14795b8391a535c1379bb0176b7003`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：命名版本保存/恢复打包

- 项目菜单补齐 name_revision / restore_named_version 操作后重建桌面壳（6m06s）并打包：最新 zip 25,593,198 字节，SHA-256 `8530af6553d578e83c9bac05b5b223ce7c81615ab60df4a9cd4dbbe46ddb3ec7`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：项目改名/复制/归档还原打包

- 我的项目加入 rename_project/fork_project/set_project_state 操作后重建桌面壳（5m57s）并打包：最新 zip 25,595,814 字节，SHA-256 `a1ebf973c6a7db92246e20a6b10de3d225cf7529f2f16681538809c97cc48484`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：项目备份面板打包

- 加入备份 JSON 生成/恢复副本后重建桌面壳（5m21s）并打包：最新 zip 25,598,110 字节，SHA-256 `65519ead23f35aa665b7964839051d55c64111b791228579f1eb5bc61c8490c0`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：Host 草稿回填打包

- 修复 Host 草稿文本回填与旧基准警告后重建桌面壳（4m42s）并打包：最新 zip 25,598,848 字节，SHA-256 `50b74ad652dc642bc4ca256964f9acfa3070c54d3ea2976eeddff29678af2403`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：场景固定时长预演打包

- 加入 Scene 固定时长预演/差异后重建桌面壳（5m36s）并打包：最新 zip 25,598,917 字节，SHA-256 `ccf628044b2ae5cda41d5000dedff696344fac1d4d9d6ff60a0189d92cedff7b`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：导出查看草稿聚焦打包

- 修复导出警告“查看草稿”真实聚焦后重建桌面壳（5m19s）并打包：最新 zip 25,598,964 字节，SHA-256 `839ed73f32c05fbe3ab67f8b9f08a90d6758696c08e0e9e5aaa5d622f71f1d7f`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：四视图 Inspector 差异打包

- 加入创作方案目标信息与动画面板图层属性后重建桌面壳（3m05s）并打包：最新 zip 25,599,757 字节，SHA-256 `9ccdecc87ea3bd86e4a1baf24ad42a6d1a0a7540e282f6d1162fd5d406842ad3`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：时间轴轨道 Inspector 打包

- 加入 PrimarySceneTrack/tracks Inspector 后重建桌面壳（2m35s）并打包：最新 zip 25,600,507 字节，SHA-256 `ffc58cccbc9592c8d6068a372e77c135811a495bd5e1aa1735f8d8ed29e0843c`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：顶部检查计数/AI 抽屉打包

- 加入工作台顶栏检查计数与 AI 助手抽屉边界后重建桌面壳（5m21s）并打包：最新 zip 25,601,150 字节，SHA-256 `a81780f1616ec4af6ccdc368d274d72430ab098af1dac2e8c978e66292cb31cc`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：我的项目筛选打包

- 加入全部/进行中/归档/回收站与有草稿筛选后重建桌面壳（5m23s）并打包：最新 zip 25,601,659 字节，SHA-256 `accd72a0561c155437190c6dcfb01fc159df796599e6d0ddb9e6b6f52f9c94fc`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：素材身份/不可用保护打包

- 素材卡显示资产 ID/内容版本并禁用不可用素材新引用后重建桌面壳（3m25s）并打包：最新 zip 25,601,523 字节，SHA-256 `76435e3ddea01d8afdbf004a1cc056831149455e7bd81f05c12d84fd1f7e64b1`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：跨项目交付历史打包

- 加入全部项目交付聚合并显示所属项目后重建桌面壳（2m58s）并打包：最新 zip 25,601,902 字节，SHA-256 `87a4764d63465a73d8e33418693c6cf73eca786f60495118fa17ae60370e8d04`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：交付详情展开打包

- 交付记录新增可展开真实 details 后重建桌面壳（3m05s）并打包：最新 zip 25,602,329 字节，SHA-256 `7f6763b74a7ce3fad228b14a907e1729fcb2d9a15bdb83e153175803187bf461`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：任务 JobResult 详情打包

- 任务中心接入 get_job_result 详情后重建桌面壳（5m21s）并打包：最新 zip 25,603,313 字节，SHA-256 `a8d992e0bc4c999e0bd425cfdd6f5e43819e55dfa341affc4fe0494b40561a4b`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：当前项目范围提示打包

- 素材/任务/交付页显示当前项目名后重建桌面壳（5m04s）并打包：最新 zip 25,603,380 字节，SHA-256 `c28ce28160874091bf6e1e9b337158e9b5123879a4d165322b3786bcaf3596eb`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：transport 时间码/scrub 打包

- 加入真实场景时长驱动的 timecode 与 playhead scrub 后重建桌面壳（4m03s）并打包：最新 zip 25,603,864 字节，SHA-256 `9a0b9c26c5863df7fe2ff4773018ac15e1447df83e9aeec676cf8c37b75600d6`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：场景导航打包

- 加入上一场景/下一场景真实 navigation 后重建桌面壳（3m37s）并打包：最新 zip 25,604,321 字节，SHA-256 `0b66a508a3aed8262089927da0ed6a3224c73563a060537e44d2a0147d14a1c4`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：左侧场景列表打包

- 左侧加入真实 Composition 场景列表后重建桌面壳（4m33s）并打包：最新 zip 25,604,784 字节，SHA-256 `cce786b59c61af053f6f0083dfd24b37873db063dd4240ea245e074005c6dffb`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：本地播放/暂停 playhead 打包

- 加入 transport 播放/暂停与定时推进 playhead 后重建桌面壳（3m15s）并打包：最新 zip 25,604,956 字节，SHA-256 `da6e971f8b7b811638ac80af786ea161523ba0768100a12f5e7823b6fa4713c6`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：动态画布尺寸/比例打包

- transport/canvas 读取真实 Composition canvas 尺寸与 aspect-ratio 后重建桌面壳（4m59s）并打包：最新 zip 25,605,212 字节，SHA-256 `e4da95b4a9a1818d31d8b43be8ac155b7a5e2624cb0a00ddc41cde55f92f3e46`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：Rect 预览真实样式打包

- Rect 预览层接入真实 width/height/color/corner_radius/opacity 后重建桌面壳（5m06s）并打包：最新 zip 25,605,330 字节，SHA-256 `60098fb3537339f1ccaefc481d13428e3c9ca9f137b9b7eec7ecff1ab02a99ec`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：预览层 Transform 打包

- Text/Image/Rect 预览层接入真实 translate/scale/rotate 后重建桌面壳（4m56s）并打包：最新 zip 25,605,581 字节，SHA-256 `7730d578fb52cebab6091f119c0521f1a06e793545e61fce25a6a9605d3ea0fa`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：图层 opacity 预演打包

- 动画 Inspector 接入 set_layer_opacity 预演后重建桌面壳（4m41s）并打包：最新 zip 25,605,737 字节，SHA-256 `5855a78eb7e754568a4b7e5782e42f3af229ae40d5203afc884397bad13eea94`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：图层 Transform 编辑预演打包

- 动画 Inspector 接入 set_layer_transform 预演后重建桌面壳（3m57s）并打包：最新 zip 25,606,621 字节，SHA-256 `14ac612cf3a89d9100bae619feb00416c0e69d087e2ea428e71647ed85659179`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：新建项目表单打包

- 首页/我的项目新增 create_project 新建表单后重建桌面壳（5m22s）并打包：最新 zip 25,607,117 字节，SHA-256 `42f3b5bbc9d38c496208cac5072c62de53067f8960e1225030eb67086d720139`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：Esc 关闭菜单/抽屉打包

- 加入 Escape 关闭菜单/抽屉与焦点恢复后重建桌面壳（5m19s）并打包：最新 zip 25,607,187 字节，SHA-256 `a532eecf67da9dede274a5dd902e3e06b9cff889b6603efdbc9feccd41ec9139`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：项目卡片目标/更新时间打包

- 首页与项目卡片显示真实 goal 标题和 updated_at 时间后重建桌面壳（5m11s）并打包：最新 zip 25,607,310 字节，SHA-256 `d43108bab784927526f283f8c71bb6d363f4432bb4b6f2a8d7da5948b4d95fb7`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：最近项目排序打包

- 首页最近项目按真实 updated_at_ms 降序后重建桌面壳（5m31s）并打包：最新 zip 25,607,395 字节，SHA-256 `2db2b9761b858396f838d48895a6494b34fcbeaede328e9db4238f722ef2e20d`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：人工验收审阅打包

- 交付详情接入 record_acceptance_review 后重建桌面壳（2m51s）并打包：最新 zip 25,608,446 字节，SHA-256 `7508a020b3d39bf76e8c5fa4fbc827f62956d0dd9dee6bb5df537b829019852f`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：任务状态筛选打包

- 任务中心按真实 job.state 筛选后重建桌面壳（2m13s）并打包：最新 zip 25,608,544 字节，SHA-256 `2a4e19202b66a26e4c7a818c031d9ab3dcaef9f8e9e87764fca5c0c22b8127ba`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：交付状态筛选打包

- 交付历史按真实 delivery_status 筛选后重建桌面壳（4m07s）并打包：最新 zip 25,609,001 字节，SHA-256 `0d10a4274d053a2d34cf984d15d04117cf9d72c4b8a9e23ae6398da8a8d78390`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：素材可用性筛选打包

- 素材库按真实 available 筛选后重建桌面壳（4m51s）并打包：最新 zip 25,609,270 字节，SHA-256 `49cb2a01849409cb9d33f5ed4cedb77d3ac47e03f111ac7410cc05c17a833cad`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：素材访问范围筛选打包

- 素材库按真实 access_scope.kind 筛选后重建桌面壳（4m11s）并打包：最新 zip 25,608,951 字节，SHA-256 `f4114867b7eafb25ae4ddf5c731c314f11f8112eb56127f627abd170945b873f`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：素材结果数与清空搜索打包

- 素材库显示筛选结果数量并支持清空搜索后重建桌面壳（5m00s）并打包：最新 zip 25,609,323 字节，SHA-256 `c7d6bf717d8f56b1f91e1cfdff4f6fae3fb6cb0ded1488540524784051c1adab`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：素材引用用途选择打包

- 素材卡支持 editing/production 引用用途后重建桌面壳（5m12s）并打包：最新 zip 25,609,342 字节，SHA-256 `b4dc121d44f1ab0e305166dbd5309119cc3ece86facee0e879d747576f313f74`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：项目结果数/清空搜索打包

- 我的项目显示筛选结果数量并支持清空搜索后重建桌面壳（4m23s）并打包：最新 zip 25,609,362 字节，SHA-256 `4a507ac1ba30457751d08cdf6b0840080bee93b6fdbe57a310a68f16743911fa`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：顶部保存状态徽标打包

- 项目栏新增真实保存状态徽标后重建桌面壳（4m25s）并打包：最新 zip 25,609,445 字节，SHA-256 `b6e3d9fc25f9d1143f231bbb0834392a8245c6b354621bb95af8e638fcccdcc2`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：项目私有素材所属项目打包

- project scope 素材卡显示真实 owner project 名后重建桌面壳（5m15s）并打包：最新 zip 25,609,324 字节，SHA-256 `a3068b81802f1a66222ea2d3b92cdac54349e274aa8c1ca00f50eab2e060cd5a`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：素材清除全部筛选打包

- 素材库加入一键清除筛选并重新查询后重建桌面壳（2m39s）并打包：最新 zip 25,609,446 字节，SHA-256 `1007c6555d17e9489e78082f84111f4f3da205ac13c069b430fe08dca5c35c4e`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：任务/交付清除筛选打包

- 任务/交付筛选加入一键清除后重建桌面壳（3m19s）并打包：最新 zip 25,609,458 字节，SHA-256 `976d7e572b2857d731f3eb9032dae0fd01c71b17b0929d2d45a0a058b0178dee`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：检查定位按钮打包

- 检查问题行加入独立 Locate 按钮后重建桌面壳（3m20s）并打包：最新 zip 25,609,522 字节，SHA-256 `466e6ae6f8c210cce49375adbf623db44be3a5ecea0ca7490c86d2564cbd9c09`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：Revision 变化重读 checks 打包

- 候选采用/导出冲突刷新 Revision 后自动重读 checks 快照后重建桌面壳（4m31s）并打包：最新 zip 25,609,581 字节，SHA-256 `629f677b8d1af613ce5603fe3a8a48e501b323c230dcf28442ddd127a5621fdd`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：顶部 stale 检查状态打包

- checks.stale 时顶栏显示待复查而非旧数量后重建桌面壳（2m19s）并打包：最新 zip 25,609,878 字节，SHA-256 `dc3415ec1d2558cb2fdf469a1cb917a8ff903935110fbd83c5d8ef8b31be0084`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：设置页恢复副本存储状态打包

- 设置页显示本地恢复 storage 可用性后重建桌面壳（4m44s）并打包：最新 zip 25,610,316 字节，SHA-256 `6122ef8471c44d8d04e7140afe30cf19a661d7e89f3265b4af85d806f611c177`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：任务结果 Job 元数据打包

- JobResult 详情补充 plan_hash/cancel_requested/updated_at 后重建桌面壳（4m37s）并打包：最新 zip 25,610,742 字节，SHA-256 `75f1726bb762e49290e3e83dfc4e181cc2b817e202eaab7d846139b572dde5cf`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：检查证据哈希列表打包

- 检查问题详情显示 evidence_refs 哈希后重建桌面壳（4m45s）并打包：最新 zip 25,610,699 字节，SHA-256 `383c35c7d2bd0c45de03a5cca0f1401c0295762c7f922a7171ff3345af12ee4b`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：素材 GetAsset 详情打包

- 素材卡可展开 GetAsset 真实 representations/usages/relations 后重建桌面壳（5m10s）并打包：最新 zip 25,613,125 字节，SHA-256 `bf7496780396c05dbc8507244b575360e6f9cd3c8517a9e4fc6d99f42714b853`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：我的项目清除筛选打包

- 我的项目状态/有草稿筛选加入一键清除后重建桌面壳（5m55s）并打包：最新 zip 25,612,998 字节，SHA-256 `3eb4a67c1e5281819f7c87cebf499c099d72634b96cab61497a8d4ef8806c0af`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：添加场景候选打包

- 空白项目添加场景 preview_change 后重建桌面壳（5m57s）并打包：最新 zip 25,613,596 字节，SHA-256 `f07d2c209369365972a4a0139a95f71b86c84114905f777a98c79c82081307e5`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：添加首个文本层打包

- 场景区添加文本层 add_layer preview_change 后重建桌面壳（6m16s）并打包：最新 zip 25,614,395 字节，SHA-256 `883a608d4cb3c328429757065f5c8d1678acde40742a8ef4aae388b5b2f69f0a`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：添加 Rect 图层打包

- 场景区添加矩形层 add_layer RectLayer 后重建桌面壳（3m08s）并打包：最新 zip 25,614,745 字节，SHA-256 `0e03244ad09ac2e45c5fd40b6779466525c7b4410afbbc7968aebfe62feabfde`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：删除图层候选打包

- 动画 Inspector 加入 remove_layer 删除图层候选后重建桌面壳（1m57s）并打包：最新 zip 25,614,712 字节，SHA-256 `c0d1851aaabfcc57edf6870e02f0455d380ef40e58650d118bba41a4d89cd9fb`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：删除场景候选打包

- 场景区加入 remove_scene 删除场景候选后重建桌面壳（2m36s）并打包：最新 zip 25,614,877 字节，SHA-256 `744ab75638ce4b4b89f4ca4e284b7e40f41f195e9909806ec93b1d672180a04b`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：添加 Image 图层候选打包

- 场景区使用 attached AssetRef 添加 ImageLayer 候选后重建桌面壳（2m24s）并打包：最新 zip 25,615,121 字节，SHA-256 `69a2760d59de5410681f0b10839c1c1ebb9dec6aa9f09c75f02411973fb62d12`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：项目菜单关闭焦点恢复打包

- 项目菜单关闭按钮恢复 project.menu 焦点后重建桌面壳（1m49s）并打包：最新 zip 25,615,129 字节，SHA-256 `d883df8ba95fa5d92eccc2f8b2243441517f3859064d08fc6b8d69272c85f6cf`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：详情展开按钮稳定焦点打包

- 素材/任务/交付详情展开按钮加入稳定 data-focus-key 后重建桌面壳（1m46s）并打包：最新 zip 25,615,129 字节，SHA-256 `59b5531d73f0373deb428adeb4d9db6ef95ced72d224bc2dfc0e0ce55067cbc0`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：故事板场景时长打包

- 故事板场景卡显示真实固定时长后重建桌面壳（5m04s）并打包：最新 zip 25,614,998 字节，SHA-256 `66585693ad74effb2347cd2be3c710174b452e222c740cb9488d2888c289e642`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：左侧场景列表元数据打包

- 左侧场景列表补充真实图层数/固定时长后重建桌面壳（6m02s）并打包：最新 zip 25,615,108 字节，SHA-256 `ed22b898fbe8d83b5fb502ac3e729e33fa2efb704a0861afc947d787b182f58e`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-19 补记：场景/transport 稳定焦点打包

- 场景列表、故事板与 transport 控件加入稳定 focus key 后重建桌面壳（5m20s）并打包：最新 zip 25,615,102 字节，SHA-256 `5fde3e580d8b8a0a505190cce492f6efa6510f1c65610a4cc1687bf2701e4569`，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：前端分层重构打包
- 抽出 format.mjs 与可复用 components/filter-bar.mjs，并记录 docs/architecture/workbench-ui-layers.md；桌面壳重建 5m15s，最新 zip 25,615,952 字节，SHA-256 68f2855d0c496a24e98f048c406d31eb30b47eada97f320f92da8c59bc50129d，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：设置页 view 模块化打包
- 设置页抽为 apps/workbench/src/pages/settings-page.mjs 并注入 workspace/actor/storage/locale 依赖；桌面壳重建 5m15s，最新 zip 25,616,423 字节，SHA-256 61293123147f2baec09a0bf086c30f7881fb37ca8fbfb7bea4e475ea6f5ddfd7，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：首页与新建项目表单模块化打包
- 抽出 pages/home-page.mjs、components/new-project-form.mjs，删除旧 appendNewProjectForm 与 stage.ready/stage.ratio 废弃 i18n；桌面壳重建 5m16s，最新 zip 25,617,848 字节，SHA-256 f50fb20c8c718278e91c6422d2ef84b89678e86ff1d8b818dc670208375d1657，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：我的项目 view 模块化打包
- 抽出 pages/projects-page.mjs 并删除旧内联项目页实现；桌面壳重建 6m00s，最新 zip 25,618,634 字节，SHA-256 b055d246bf1ce9eaae88e4242edf9837017242bc11ee7dd28dae42c2d0683936，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：交付 view 模块化打包
- 抽出 pages/delivery-page.mjs 并删除旧内联交付页实现；桌面壳重建 5m37s，最新 zip 25,619,630 字节，SHA-256 765078880015a4595ece97b917fed94d3325deab87247897709e75548c2394fb，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：任务 view 模块化打包
- 抽出 pages/jobs-page.mjs 并删除旧内联任务页实现；桌面壳重建 6m21s，最新 zip 25,621,192 字节，SHA-256 ab42560e9caa263a8789d0dfbdbbc39c889e006b90bdd7f34f0dc2572687079a，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：素材 view 与 asset-card 模块化打包
- 抽出 pages/materials-page.mjs 与 components/asset-card.mjs 并删除旧内联素材页实现；桌面壳重建 6m38s，最新 zip 25,622,048 字节，SHA-256 92ab6c082e6aeecda6d4e5798f81e4f450b74b4bc5f062471e5713daf3ddbb6e，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：验收详情组件模块化打包
- 抽出 components/delivery-detail.mjs 并删除旧 appendDeliveryDetail 函数体；桌面壳重建 5m41s，最新 zip 25,622,770 字节，SHA-256 b8de401c2938334a074638d47d4c249f0581d6657cc9b84b02b2c4e39cb9dbdc，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：项目菜单组件模块化打包
- 抽出 components/project-menu.mjs 并删除旧内联项目菜单代码；桌面壳重建 6m23s，最新 zip 25,623,434 字节，SHA-256 3dcc55059d725a2a9a0f8b03ef76a45c704462fd4bac84069f5fee527a7b7888，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：故事板/时间轴组件模块化打包
- 抽出 components/storyboard.mjs、components/timeline.mjs 并删除旧内联 view；桌面壳重建 6m53s，最新 zip 25,624,908 字节，SHA-256 535c3fd74aa7443ea4d8a37f4cb963512a4e79c5eab8ab973dcf0d7abb3da01a，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：stage 预览组件模块化打包
- 抽出 components/stage-canvas.mjs 并删除旧内联 canvas 构建；桌面壳重建 4m59s，最新 zip 25,625,795 字节，SHA-256 8324431d6c37464bccf44c0160cd214053d3880f27b33c54caaae6e68751df68，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：transport 组件模块化打包
- 抽出 components/transport.mjs 并删除旧内联 transport 构建；桌面壳重建 5m47s，最新 zip 25,626,595 字节，SHA-256 8e93f5223266f2cf36ebb7086855c30a4db1e2738061ed374c1cb48fe429bf8c，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：Brief/Timeline Inspector 组件模块化打包
- 抽出 components/brief-inspector.mjs、components/timeline-inspector.mjs 并删除旧内联代码；桌面壳重建 4m13s，最新 zip 25,628,477 字节，SHA-256 2222e37d3f184860f56defcdb84aa2df8d572881e6c24efc2c71dd808ed97a5a，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：Animation Inspector 组件模块化打包
- 抽出 components/animation-inspector.mjs 并删除旧内联动画面板；桌面壳重建 5m19s，最新 zip 25,630,231 字节，SHA-256 5ec1b392156b3c05adeedc9e526122f75be8c82d6e857254e655246227424f33，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：Scene Duration/Text Inspector 组件模块化打包
- 抽出 components/scene-duration-inspector.mjs、components/text-inspector.mjs 并删除旧内联代码；桌面壳重建 5m16s，最新 zip 25,631,659 字节，SHA-256 96bef4ad93d640a108580f5f146a922b2b0144225ea5d214450d2c457e93581f，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：候选命令面板组件模块化打包
- 抽出 components/candidate-panel.mjs 并删除旧内联候选面板；桌面壳重建 5m31s，最新 zip 25,631,814 字节，SHA-256 e6feb004726a3a3f8b5d23a4c9ee064c197f05d46603c25f2c8b0128ef961870，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：视频检查面板组件模块化打包
- 抽出 components/checks-inspector.mjs 并删除旧内联检查面板；桌面壳重建 5m24s，最新 zip 25,632,667 字节，SHA-256 77ad5d1983f34612a579fe3f85ec5d193f8b70a512aeb42b2582307152fcfb60，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：导出/助手边界面板模块化打包
- 抽出 components/export-panel.mjs、components/assistant-drawer.mjs 并删除旧内联代码；桌面壳重建 5m45s，最新 zip 25,633,326 字节，SHA-256 48f1f421ffcfed587d2b5f3582a032e7d3a42bd79b3c54bffc24cb1e8f44b48d，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：工作台左栏组件模块化打包
- 抽出 components/workbench-left-pane.mjs 并删除旧内联左栏代码；桌面壳重建 4m05s，最新 zip 25,634,559 字节，SHA-256 999b8561ff82a296e6341571ca4b744efff6f8264fd42ecfb8bc4f803d7a543e，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：工作台项目头组件模块化打包
- 抽出 components/workbench-project-bar.mjs 并删除旧内联项目头/tabs 构建；桌面壳重建 1m50s，最新 zip 25,634,817 字节，SHA-256 39db5769e22d76e35f3f766a74aee0bd147c62a28a8aacc8d33e90a77ec81dce，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：共享 app shell 组件模块化打包
- 抽出 components/app-shell.mjs 并删除旧 header/rail 内联构建与 rail.notImplemented 废弃键；桌面壳重建 6m00s，最新 zip 25,635,649 字节，SHA-256 a262fca08690be462d7935de75bd1ca7c26fa1d43faecbe609ed606cca981ed7，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：共享 DOM element 工厂去重打包
- 新增 apps/workbench/src/dom.mjs 并删除 app/components/pages 中 27 份重复 element 工厂实现；桌面壳重建 3m08s，最新 zip 25,634,996 字节，SHA-256 fe8f8b71ff63f91c3a7572b20dac70e159e4ef0ebbd19f270e6b2b3616035e02，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：架构边界守卫与未使用导入清理打包
- 新增 architecture-boundaries 源码守卫测试并清理 app 中未使用的 transformSummary/createFilterBar 导入；桌面壳重建 6m08s，最新 zip 25,635,411 字节，SHA-256 45550232e364be2a2591bd1fd0f1dd5b8aabe631f244d1fb745b6ea0a00f991d，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：Inspector 默认值同步纯模块打包
- 抽出 inspector-defaults.mjs 并删除 render 中分散的 opacity/transform/duration/text 初始化；桌面壳重建 6m00s，最新 zip 25,636,849 字节，SHA-256 1c4e65d40acb4ba2b67a73180eab132814e035c61bb41224d4c639c2826a5361，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：preview_change 请求构造纯模块打包
- 抽出 preview-requests.mjs，将 text/duration/scene/layer/opacity/transform 请求构造与校验移出 app.mjs；桌面壳重建 5m40s，最新 zip 25,638,262 字节，SHA-256 e213b32c01fe3b45f460dd8a69ece10a7df3ffc1fa00a7c07000c0b5f108afc5，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：播放状态切片与旧 helper/i18n 清理打包
- 新增 playback-controller.mjs 功能切片并删除 app 内旧 isPlaying/playbackTimer/playbackRefs 与 stopPlayback/togglePlayback；清理未使用 i18n/helper；桌面壳重建 5m07s，最新 zip 25,639,469 字节，SHA-256 bc5d786cd5f3f6828cc29e06408f094d3c6045b64ecf3da051ab241c69721453，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：素材详情 action/state 功能切片打包
- 新增 asset-detail-controller.mjs 并删除 app 内 assetDetailId/assetDetail/assetDetailState 与 toggleAssetDetail；桌面壳重建 5m31s，最新 zip 25,640,136 字节，SHA-256 184d43faa2565c3626f93983cb5d1982b00408645c5d8b6b3a1918c176da4a51，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：交付人工复核 action/state 功能切片打包
- 新增 delivery-review-controller.mjs 并删除 app 内 deliveryReviewNotes/deliveryReviewState/deliveryReviewAcceptanceId 与 reviewDelivery；桌面壳重建 5m47s，最新 zip 25,640,862 字节，SHA-256 7b212e7e6da0367a6397a62ee02b2891e5ddf908815bd233a0016ed2ce0ed0d7，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：任务中心 action/state 功能切片打包
- 新增 jobs-controller.mjs 并删除 app 内 jobs/jobsState/jobFilter/jobCancelState/jobCancelOutcome/jobDetailId/jobDetails/jobDetailState 与 loadJobs/cancelJobAction/toggleJobDetail；桌面壳重建 6m32s，最新 zip 25,642,648 字节，SHA-256 629d92fc2a663cb4d359c123ea3e44e80d68fade739d2be2317b37025003930f，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：素材库/项目引用 action/state 功能切片打包
- 新增 assets-controller.mjs 并删除 app 内 assetLibrary/assetsState/assetQuery/assetAvailabilityFilter/assetScopeFilter/assetPurposes/projectAssets/assetActionState 与 loadAssetLibrary/loadProjectAssets/toggleAssetReference；桌面壳重建 6m09s，最新 zip 25,644,500 字节，SHA-256 2aa7f15b10b743c425fc4b63e43150374b42749dfc91522b40f24ac2a530f4c8，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：交付历史 action/state 功能切片打包
- 新增 deliveries-controller.mjs 并删除 app 内 deliveries/deliveriesState/deliveryScope/deliveryStatusFilter/allDeliveries/allDeliveriesState/deliveryDetailsOpenId 与 loadDeliveries/loadAllDeliveries；桌面壳重建 6m05s，最新 zip 25,647,147 字节，SHA-256 046fc7cead41f96c2bc3097b41f48b172f387d95cd1a7daa5b24b4810383ea13，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：项目菜单/命名版本/备份 action/state 功能切片打包
- 新增 project-menu-controller.mjs 并删除 app 内 projectMenuOpen/namedVersions/versionLabel/versionActionState/backupJson/backupState 与 loadNamedVersions/saveNamedVersion/restoreNamedVersion/createProjectBackup/restoreProjectBackup/toggleProjectMenu；桌面壳重建 4m43s，最新 zip 25,648,649 字节，SHA-256 4a494ba33dc691aa9bcd882424df83df828355ccb8c82fcda68e9de1b696aa8e，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：项目操作 action/state 功能切片打包
- 新增 project-operations-controller.mjs 并删除 app 内 projectQuery/projectStateFilter/projectDraftsOnly/newProjectName/newProjectState/projectActionState/renameProjectId/renameProjectValue 与 renameProject/copyProject/changeProjectState/createNewProject；桌面壳重建 5m50s，最新 zip 25,649,744 字节，SHA-256 b15ea8c20abc8d7c514ff4b234abc063795805c8009682a50ecffa736e5ed5d9，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：候选编辑 action/state 功能切片打包
- 新增 candidate-controller.mjs 并删除 app 内全部 candidate*/inspectorReplacement 状态、preview_* / adopt / dismiss / replaceInspectorSelection 旧函数；桌面壳重建 5m00s，最新 zip 25,651,995 字节，SHA-256 f5bc1521680c6dee983293761e00ec6ac429b02c1f0dd7ad1b670551ca454b25，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：草稿保存/恢复 action/state 功能切片打包
- 新增 drafts-controller.mjs 并删除 app 内 drafts/draftText/saveState/recoveredNotice/draftStale 与 loadDrafts/saveDraftNow/discardRecoveryCopy；桌面壳重建 5m27s，最新 zip 25,653,824 字节，SHA-256 fcb2621742ec702e9c34d9fb6d30609c483349deb8a918cbed8e450ec8aebdd9，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：检查/导出/反馈状态切片与旧 helper 清理打包
- 新增 checks-controller.mjs、export-controller.mjs、interaction-feedback.mjs；删除 app 内 checks/checkDetail/exportPrepared/exportBound/interactionError 与 loadChecks/revalidateIssue/prepareExport/confirmExport；清理 beginRequest 未引用导出并收紧 helper export；桌面壳重建 4m52s，最新 zip 25,655,813 字节，SHA-256 94005916ae7e27c72253a6654f357d0c5b5be93958251bb9bc1453c0034be42d，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：工作台 UI 开关与 Revision 状态切片打包
- 新增 workspace-ui-controller.mjs、revision-controller.mjs，删除 app 内 activePage/assistantOpen/newLayerText/revision 状态与 loadRevision；清理未引用导出后再次扫描无确定残余；桌面壳重建 4m16s，最新 zip 25,657,183 字节，SHA-256 76f712b5e4a363188b47e42c28d9935529f87ce344223f566ac03a784c517e21，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：工作区 projects/status 投影切片打包
- 新增 workspace-projects-controller.mjs 并删除 app 内 projects/status 与 load/reloadProjects 旧函数；桌面壳重建 5m54s，最新 zip 25,658,012 字节，SHA-256 b153cca8c8e016ad428649eb12eeced7b92bd0dc80b18a4fa5e3df8891a1a5e9，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：未使用 preview-requests 导入清理打包
- 删除 app.mjs 中已迁入 candidate-controller 的 11 个未使用 request-* 导入；全量 workbench 源文件未使用 import 扫描无残余；桌面壳重建 6m15s，最新 zip 25,658,187 字节，SHA-256 a034b305b1a8e23dfc65b187bfce4df97a5909cb4f65e2b8710fb9b25501c1ea，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：检查覆盖元数据 UI 打包
- 检查面板展示 CheckSnapshot scopes coverage/complete/rule_set_version/input_digest/stale_reason/draft_counts，并补充 coverage/scope 中英文标签；桌面壳重建 6m19s，最新 zip 25,658,530 字节，SHA-256 067a52234a7715d488c989a4c77c63b8a9356a63a865b1441684ae88e0560098，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：导出预检真实元数据 UI 打包
- 导出面板展示 PreparedExport 的 head_revision_number/scene_count/duration_ms/empty 与 ExportBinding 的 ignored_draft_ids 数量，补充中英文 summary/empty/boundMeta 文案；桌面壳重建 5m28s，最新 zip 25,659,016 字节，SHA-256 d0256b3b8800c290dac7cc4f2541461292dc49ffc61483b50c3ff03c08ec19e6，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：交付验收详情真实依据 UI 打包
- 交付验收详情逐项展示 RequiredOutput 满足/缺失与产物数量、losses、warnings、evidence_refs、ReviewRecord 决策/actor/时间/备注，新增中英文 delivery.outputItem/outputSatisfied/outputMissing/lossItem/warningItem/evidenceItem/reviewRecord/reviewRecordNote/decision 文案；桌面壳重建 5m32s，最新 zip 25,659,657 字节，SHA-256 683006438ee5096274ce75b513be2a522469d6d7c77e3380af281c52529c36ae，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：受控媒体只读协议与默认关闭本地 AI 适配打包
- 用户明确批准受控媒体协议与仅本地用户配置 OpenAI 兼容端点；新增 V09-ADR10 与 local-media-adapters 规格。Tauri autov-media 只读协议、CSP、前端真实媒体预览已加入，桌面 Rust media_protocol 2 passed；Node 测试 115 passed / 0 failed；最终桌面壳重建 8m19s（修复新增 dead_code 警告后为无警告构建），最新 zip 25,686,579 字节，SHA-256 370cfe4c3b4a15446135073ea1348c061c6b7d979d1e7b88f227998c2a392015，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：本地助手建议闭环打包
- 助手抽屉在用户显式配置本地回环端点并点击生成后才调用本地 OpenAI 兼容 Provider；结果仅作为建议，需再次显式采用才写入候选文本；默认关闭不调用，含迟到响应隔离/超时/网络/HTTP/空响应错误映射；桌面壳重建 5m59s，最新 zip 25,689,768 字节，SHA-256 662c73e4908ef937a36cf01ed693cdec44622893b4495dc60e5c3e2756273e53，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：草稿自动保存与切项目 flush 打包
- 草稿默认 350ms 输入防抖自动保存；切镜头/导航/切项目/pagehide/beforeunload flush；in-flight 版本化回执隔离，保存成功保留输入并清理恢复副本，保存失败保留输入与恢复副本；切项目保存失败不切换并显式提示。桌面壳重建 5m56s，最新 zip 25,690,900 字节，SHA-256 ad79cc88957331675233c67d589c1ef210225be4671001b2e751f4ef2390677b，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：右侧唯一选区 Inspector 与工具抽屉打包
- 右栏按当前视图+选区只显示唯一编辑器；检查/导出/候选改由 project bar 入口打开互斥临时工具抽屉（dialog、关闭、工具面板重置）；桌面壳重建 5m39s，最新 zip 25,692,284 字节，SHA-256 f5c843886de9149f40130795ede49484ed85326889113c4f910d7c070050081d，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：工作区位置与上次项目重启恢复打包
- 新增 workspace-session.mjs 仅存 workspace+actor+project 的 view/selection/playhead 与 lastProjectId，加载自动恢复上次项目/视图/选区，切项目与重启不串位置；桌面壳重建 6m01s，最新 zip 25,694,708 字节，SHA-256 cb081db06e4c9923e909660f5f77246f7669c7337a8ff66e27910e637544e3c7，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：失效稳定选区回所属镜头提示打包
- 新增 selection-recovery.mjs 与 Revision 加载后校验：失效 object 回所属 scene 或 none、clip 回 none、scene 缺失回首个可用 scene，并同步回退持久化位置与 editor.targetMissing 提示；桌面壳重建 6m21s，最新 zip 25,696,208 字节，SHA-256 f9dee59a75db2cfb0764ecb07a0a6c08b7509f22ac6c993a826bc100fec063fd，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：草稿并发/存储风险提示与首页上次编辑标识打包
- 草稿保存失败按错误码显示 conflict/storage/busy 风险并保留可复制输入；首页卡片显示上次编辑标记；桌面壳重建 6m14s，最新 zip 25,696,697 字节，SHA-256 7c653bf3e017bc15e36c706a422f337022d6a797e842a34a9096275a62b18340，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：脚本分镜口播摘要与局部检查角标打包
- storyboard 分镜卡展示真实口播摘要、文本/图片/矩形图层数、动画数；check-issue-index 按稳定 target 归属 scene/layer issues 角标（忽略 draft/其他 target）；创作方案编辑因无 Goal 更新 Command 记录为合同缺口；桌面壳重建 6m16s，最新 zip 25,697,908 字节，SHA-256 58d2c569d53f7286d26ad2766e518f68dacb66c06a29e0349cb788d8bacf7715，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：时间轴真实只读多轨投影打包
- timeline-model + timeline 改为真实 primary_scene_track（sequential/free/gap）与真实 overlay/audio/caption tracks/items 投影，不再把场景图层当作三轨；缺失 audio/caption 显示 unbound 缺口；桌面壳重建 6m04s，最新 zip 25,702,303 字节，SHA-256 50fe484f40ea2dbaaffcdc45f4a0c8d6a08d03e99cdb389235682dd389a401e0，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：分镜脚本列表行与进入动画入口打包
- storyboard 新增真实 text 图层脚本列表行（稳定 scene/layer ID 选中、aria-pressed）与按场景进入动画编辑入口；桌面壳重建 5m39s，最新 zip 25,702,894 字节，SHA-256 dcbf6e9996f67c9c7de6f0a1b6c825e0378b48652c66976eb55bbbad14074d7f，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：动画/轨道 Inspector 真实数据明细打包
- animation Inspector 展示当前 layer 的真实 animations/keyframes；timeline Inspector 展示真实 track item 来源/开始/时长；桌面壳重建 4m58s，最新 zip 25,703,322 字节，SHA-256 20aea94f14caad0fef91fdbcbcf1be955692e66b01be4d9f73f5a34392b09f91，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-20 补记：动画候选预览（AddAnimation）打包
- 新增 previewAddAnimation/requestAddAnimation 与动画 Inspector 属性/结束秒/结束值/预览按钮，经既有 preview_change/adopt 生成两关键帧 add_animation；桌面壳重建 6m26s，最新 zip 25,704,798 字节，SHA-256 b7410f775a7c6c9cd93e382e075ca7c2894e0e6628f1b41192ef77d962e83b38，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：RemoveAnimation 候选预览打包
- 新增 requestRemoveAnimation/previewRemoveAnimation 与动画 Inspector 按稳定 animation id 的移除预览按钮；桌面壳重建 5m50s，最新 zip 25,705,063 字节，SHA-256 3fc89194e5e7a46f504ca47acd56af4b424cebafd6078146a175e512582d03b9，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：AI 建议目标/源文本/Revision 绑定并进入共享候选预览打包
- assistant 生成绑定 stable text target/source/revision；目标或源文本/版本变化标 stale 不套用；采用后触发现有 previewTextRewrite→Host preview_change；桌面壳重建 4m10s，最新 zip 25,706,113 字节，SHA-256 847491092fca4b40f4f658adfe1c30e409413b3cff8c97d2aba86e1c6d7000a7，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：本地 AI 口播快捷动作打包
- assistant 新增 rewrite/colloquial/concise/expand 四组受控提示词与助手抽屉快捷按钮，仍走同一目标绑定/stale 校验/preview_change；桌面壳重建 4m01s，最新 zip 25,706,728 字节，SHA-256 9e0a213e40b1bdbf54f16257d6949720cc57de94f79ee626322efb75a6494cd5，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：工具抽屉 Escape 关闭与触发按钮回焦打包
- 工具抽屉支持 Escape 关闭并把焦点恢复到 tool.checks/tool.export/tool.candidate，关闭不取消候选预览；桌面壳重建 5m10s，最新 zip 25,706,662 字节，SHA-256 ce18d18b735168e106ba42ff910071a456929a74a2be563459b0e8c147fa70dd，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：场景作用域预览 targets 收紧打包
- scene-scoped preview 命令 targets 由 project_root 收紧为真实 scene 目标，ProposalRecord 目标/影响范围更准确；桌面壳重建 3m59s，最新 zip 25,706,713 字节，SHA-256 efd19a5489e849b291d5fadf6c0974cc59fd858c5458b00f63601a648a187e05，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：AI 选区级改写与 animation props 接线修正打包
- 文本 Inspector 上报选区范围；AI 有选区只改写选区、无选区改整段口播，选区变化 stale；修正 animation candidate props 误传 text Inspector；桌面壳重建 4m33s，最新 zip 25,707,649 字节，SHA-256 0cbfaeed3b5741cedd50018883bd2b9f5a47b94cf3a235c883c9ec6308ee3ca0，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：场景顺序前移/后移预览打包
- storyboard 新增 sequential placement 前移/后移按钮，previewMoveScene 保留 constraints 并经既有 set_primary_placement 命令预览/采用；桌面壳重建 5m24s，最新 zip 25,709,001 字节，SHA-256 5d847725fb3ab53e744d26c82c286274e6d2544df1cc89d2eadb0879bbc8cfe6，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：舞台真实 Image 图层媒体预览打包
- stage-canvas Image 图层通过 mediaUrl(content_hash) 渲染真实 autov-media img；桌面壳重建 4m05s，最新 zip 25,709,306 字节，SHA-256 0556d5484af4dd717f3352fca6f07321b5ba1ab057787009946e734550174777，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：真实时间轴轨道片段可选择打包
- timeline 真实 track clips 可点击选择 kind=clip 选区，Timeline Inspector 显示所选 track/clip/来源；桌面壳重建 4m55s，最新 zip 25,709,485 字节，SHA-256 70377823b1e411d73e22ca9968786233865fdd3cad2bf7b99b9a5764ea765158，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：Host 恢复位置 Save/Get 齐套接入打包
- tauri-bridge 新增 save_resume_position/get_resume_position 映射，工作台优先读 Host resume_position 并按 revision 匹配覆盖本地，视图/选区/播放头 250ms 防抖写 Host、切项目/离页立即 flush，本地为回退；桌面壳重建 3m02s，最新 zip 25,710,891 字节，SHA-256 40be29384d24ce94ca4c30c76c943d08f8fa3fcb346f9e52cbaafaf0d04d8446，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：Host ProjectCard 恢复位置归一化与最近项目自动恢复打包
- host-adapter 归一化 resume_position；启动自动恢复按 Host 项目卡 updatedAtMs 最新项目；项目卡显示上次视图；桌面壳重建 5m10s，最新 zip 25,711,376 字节，SHA-256 a552102e52005e4bba09ae3a1fa7ec2b44b1354c58f273cdea481d1abab3f022，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：AI 建议主动 stale 失效打包
- render 前 checkStale 主动校验 pending 目标/源文本/Revision，变化即 stale 并隐藏旧结果；桌面壳重建 3m53s，最新 zip 25,711,777 字节，SHA-256 dccdf68f0813caf5d0d7189132b31d4e6eea2bed419e4060126f91716c4043e7，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：真实 GUI 验收修复打包（project_create / epoch 回执 / document 级 Escape / add_scene placement）
- 用户批准 CUA 后完成真实 Autov 窗口验收；发现并修复 5 个真实 GUI 阻断/缺陷（详见 reports/S1-2026-12-21-v096-r4-real-gui-acceptance.md）。桌面壳重建 5m13s，最新 zip 25,712,776 字节，SHA-256 fbe84e0cf230e0f220b890f00462ba1cc5a676216a9f4e01adfd317ca6baaae8，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：检查状态文案修正与命名版本真实 GUI 验收打包
- 真实 GUI 发现并修复 checks 状态误报：passed=false/blocking=0/complete=false 原显示“发现阻断问题”；现区分阻断/覆盖不完整/非阻断问题并补测试（Node 155 passed）。真实 GUI 验证命名版本保存（送审前-验收-20261221 · rev-a8fc2c4f5ffd-6）与恢复为独立副本（项目页 3 个项目、原项目保留草稿），视频检查面板覆盖/草稿预检 draft.base_stale/复查“问题仍存在”。桌面壳重建 3m23s，最新 zip 25,712,825 字节，SHA-256 05b09867efe89a61fca205c344cde411a3ce70a466b302c7ca7da73f0ee1b153，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：项目作用域回执判定（加载/adopt/dismiss）打包
- 新增 app 项目作用域 isCurrentProjectResponse，修复 assets/checks/deliveries/jobs/project-menu/workspace-projects 的加载/动作回执与 candidate adopt/dismiss 写回执被选区 generation 误丢弃（preview 保持严格 generation）。Node 测试 157 passed。真实 GUI 追加验收时间轴视图主场景轨/镜头 clip aria-pressed true、项目菜单生成项目备份真实 JSON（format_version 1/source_project_id/source_head_revision_id/name/goal）；修复后重启冒烟正常。桌面壳重建 4m52s，最新 zip 25,713,042 字节，SHA-256 093ce0f3699054605d26661f49c3dfcca93660fd6cce0422dec82187ae764d11，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：助手 applied 自 stale、设置页矛盾文案与 CORS 说明打包
- 真实 GUI 用本机 OpenAI 兼容传输桩验证完整链路并发现/修复：assistant.checkStale 仅对 state=ready 生效（applied 后源文本改写不再自判 stale）；settings-page configured 时不再输出 aiNotConnected（只显示 aiReady）；aiScope/assistant.error.network 注明回环端点需允许 http://tauri.localhost 的 CORS 预检与 POST（真实 WebView OPTIONS 预检 + POST 已验证）。验收后关闭 AI 设置并清空地址模型，stub 已停止。Node 测试 159 passed。桌面壳重建 5m14s，最新 zip 25,713,231 字节，SHA-256 27ccc7ad134df9a73cc167eb87a3d6af7f168970dc6f864e108a5c41a3080917，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：死导出与旧时间轴 i18n 清理打包
- localChatCompletionsUrl、AUTOV_MEDIA_PROTOCOL、writeWorkspaceSession 收紧为模块内部；删除 timeline.audio/timeline.caption 4 个旧中英文键（i18n TOTAL 526→524）；未使用导出扫描 none，Node 测试 159 passed。桌面壳重建 5m57s，最新 zip 25,713,254 字节，SHA-256 eec4cacc5de0f623f8617a7c9089e92f62f0adf7e2a105c40f885b5120553eb7，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：恢复命名版本副本独立命名
- Host RestoreNamedVersionRequest.name 已支持但前端未传；tauri-bridge.restoreNamedVersion 现支持可选 name，project-menu-controller 以 copy(menu.versionCopyName) 传“{label}（副本）”，app 注入 copy。真实 GUI 再次恢复为副本显示“送审前-验收-20261221（副本）”，项目页 4 个项目，原项目仍 1 份草稿。Node 测试 159 passed。桌面壳重建 4m45s，最新 zip 25,713,227 字节，SHA-256 6029a7c17532672b0824a0ab83e94bf15901a50582ce58b4b76c1530ed1535f9，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：草稿回执丢失对账
- drafts-controller 保存异常后尽力 listEditingDrafts 对账：Host 已有同 payload/base 的 project_root script 草稿时恢复 saved、清理恢复副本（回执丢失）；新增测试；Node 测试 162 passed。重建后真实 GUI 草稿自动保存正常（序号 2→3/已保存/草稿已存本机·未采用）。桌面壳重建 5m50s，最新 zip 25,714,786 字节，SHA-256 689986a497fdd1afe15349d1f637319f9afddee76818fb267546a8f636147f98，17 个 manifest 文件/18 条校验和全部一致。

## 2026-12-21 补记：双窗口草稿冲突后的刷新草稿入口
- 真实双窗口并发发现冲突错误文案要求“刷新草稿”但无按钮。workbench-left-pane 新增仅 errorConflict 显示的“刷新草稿”（onRefreshDrafts→draftsController.load，i18n drafts.refresh）；app 注入；新增 controller/left-pane 测试；Node 测试 165 passed。重建后真实 GUI：B 冲突→刷新草稿 seq 同步 6 输入保留→再保存成功 seq7/已保存。桌面壳重建 5m23s，最新 zip 25,715,916 字节，SHA-256 c311536d796fa971b7f15783c24c64baa8726601567a63029387e7be245cd7e8，17 个 manifest 文件/18 条校验和一致。

## 2026-12-21 补记：导出 head 变化错误提示修复
- export-controller：export_head_changed 时先 await reloadProjects/reloadChecks 再 feedback.set，避免 checksController.load() 的 feedback.clear() 抹掉“版本已变化，请重新选择导出版本”；测试 reloadChecks 改为真实 feedback.clear；Node 测试 165 passed。重建后真实 GUI 重验：错误提示持续显示→准备导出刷新 Revision11→继续导出已绑定 Revision 11。桌面壳重建 5m03s，最新 zip 25,716,162 字节，SHA-256 e80ef33eda6140782c2dcb165b0e00bebbb78db04323e3175b917563ff191f0b，17 个 manifest 文件/18 条校验和一致。

## 2026-12-22 补记：forkProject 项目复制参数修复 + 生命周期验收
- tauri-bridge.forkProject 重复解构 projectId 将 newProjectId 默认等同源 id → Host 创建冲突；修为 newProjectId 独立参数并补 bridge 断言。真实 GUI：副本改名→复制成功（项目 4→5，生命周期验收-20261222 副本）→归档→已归档筛选1个→还原→全量5个进行中。Node 测试 165 passed。桌面壳重建 4m09s，最新 zip 25,716,231 字节，SHA-256 ffd89fe344d03718a304a2c8ea9fa50f01e981f76407adf073e583d4ff0316f5，17 个 manifest 文件/18 条校验和一致。

## 2026-12-22 R4-UI-01/02 四视图真实版式与左栏折叠打包
- 新增 brief-workspace / script-workspace；按 view 渲染不同主内容；右栏标题对齐；workspace-ui-controller 按视图 left pane 折叠（脚本分镜默认收起）；projectbar left.toggle；删除旧 storyboard.mjs。真实 GUI 四视图与左栏切换验证通过；Node 测试 168 passed。桌面壳重建 5m44s，最新 zip 25,719,928 字节，SHA-256 baad660d93cb16cdcaf4e6a791cfc8f8c7eb7f79c8757da58dde58f895bf6278，17 个 manifest 文件/18 条校验和一致。

## 2026-12-22 R4-UI-03 项目条分组重构打包
- 移除重复项目下拉，保留唯一项目名 ▾ 菜单；新增返回我的项目按钮；Revision/保存状态分组 projectcrumb-meta；工具组 projectbar-actions；left.toggle 保留；新增 CSS 与 i18n editor.backToProjects。真实 GUI 验证项目 ComboBox 数 0、返回项目页/继续编辑回原项目、项目菜单 Expand/Esc 回焦。Node 测试 169 passed。桌面壳重建 6m02s，最新 zip 25,720,340 字节，SHA-256 15ad96373d8565aabf653e3cc2160da9be718764214acd47dc020afbe27d600b，17 个 manifest 文件/18 条校验和一致。

## 2026-12-22 R4-UI-04/05 细化打包
- brief-workspace 新增只读标记/描述画幅帧率缺失字段 notSet/查看脚本分镜；script-workspace 镜头序号、仅当前镜头动画入口与顺序按钮；新测试，Node 170 passed。桌面壳重建 5m50s，最新 zip 25,721,337 字节，SHA-256 b776d2303eedf93ffa4f155ad5ba12be3eb640916e477a8263b429fa9c566d2b，17 个 manifest 文件/18 条校验和一致。

## 2026-12-22 R4-UI-06/07 时间轴视觉层与动画 Inspector 分组打包
- timeline 增加标尺/等比例 clip/playhead refs 并修复 track clip onSelectClip；animation-inspector 分区；candidate-panel 高级 JSON details；新增 3 项测试，Node 173 passed。桌面壳重建 6m03s，最新 zip 25,723,285 字节，SHA-256 517349b287c1997e770ce21025fd0cefe3bd5c94f0f36cf0b5f5449f7a0a979f，17 个 manifest 文件/18 条校验和一致。

## 2026-12-22 R4-UI-09 状态栏与反馈 toast
- 新增 statusbar/feedback-toast 组件并接入页面与工作台；feedback 从 center inline 移到全局可关闭 toast；shell 增第4行状态栏；i18n 键。app 测试覆盖状态栏/taost 关闭；Node 174 passed。桌面壳重建 5m27s，最新 zip 25,725,061 字节，SHA-256 6b537aad99a36833b3575818c949327cda5b2a866fe63f0d211b9cfeb8ba67b4，17 个 manifest 文件/18 条校验和一致。

## 2026-12-22 R4-UI-11 助手固定右侧
- assistantPinned 状态与固定按钮（assistant.pin/unpin，aria-pressed），pinned 时作为 editorbody 第四列压缩画布，未固定保留 overlay；关闭/项目切换重置。真机验证画布预览 x 1486→1126、滑块宽 308→181 为压缩非覆盖；Esc 回焦、重开未固定。新测试，Node 177 passed。桌面壳重建 4m54s，最新 zip 25,725,851 字节，SHA-256 91191cdb19041fc2466fdfc353a1abcab4b16bc2a9a9088d523979d1cbba15d8，17 个 manifest 文件/18 条校验和一致。

## 2026-12-22 R4-UI-12/13/14 公共页面/图标/响应式
- 页面密度：page-content padding/1370 max-width/29px h1/卡片 gap14；rail data-icon + CSS mask 原型 SVG；1360/1100/950 响应式。App shell data-icon 测试；真机首页/项目页正常。Node 177 passed。桌面壳重建 5m23s，最新 zip 25,726,641 字节，SHA-256 40cba85c6d59edcfcef8dff979c9c2a139e2a03d73c855781fffd10c65eccf1c，17 个 manifest 文件/18 条校验和一致。

## 2026-12-22 P3 UpdateProjectGoal（协议 13）
- 新增 VideoGoalSpec 可选字段 + UpdateProjectGoal CAS 合同/仓储/服务/桥接 + brief 可编辑表单；Node 180 passed，Rust 382 passed / 2 ignored。桌面 release 18m01s，后重建 autov-app --bins 15m18s 使 Host/CLI 与 desktop 同协议 13；最终 zip 25,734,652 字节 SHA-256 ab7ecb8b25d9ba2aa973cc4e41e5f808ede5a7fe6ba8932045d7397f32a33726，17 manifest/18 checksum 一致。真机保存目标成功，metadata_version 1→2、head Revision 11/aggregate 11 未变。

## 2026-12-22 ResolvedTimeline 只读解析
- 新增 ResolveTimeline 合同/core/bridge/timeline-controller，时间轴改为只消费 Host 解析并仅用 Host total_duration；Node 182 passed，Rust 383 passed / 2 ignored。两段构建：app bins 15m20s、desktop 13m38s；span 修正后 desktop 2m22s。最终 zip 25,884,311 字节 SHA-256 a472fdf7b399fae019bfc58504c805029c5f52e6ee6fb76dfd220c37e01a043e，17 manifest/18 checksum 一致；真机时间轴 span 5.0s、刻度 0.0/1.3/2.5/3.8/5.0s。

## 2026-12-22 R4-UI-18 助手 composer / 自由指令 / 影响摘要
- assistant-controller 自定义 instruction 走现有 messages，空/超长本地拒绝；drawer composer；candidate-panel 显示 changed_objects/affected_scene_ids/warnings 真实摘要；Node 184 passed。真机以回环 stub 验证 composer→建议→采用→候选（1 对象/1 场景/0 警告），随后恢复 AI 未启用。desktop 重建 5m18s，最新 zip 25,886,912 字节 SHA-256 d9496388de2a9e66cce44ae90215bcf5864f0c9e1832b861a0c9eacc80aa6c38，17 manifest/18 checksum 一致。

## 2026-12-22 R4-UI-16a SetTrackItemTiming（协议 14）
- 新增 track clip start/duration 可写命令、preview builder、candidate clip timing 草稿、timeline inspector 时间字段/预览 diff；Node 188 passed，Rust 384 passed / 2 ignored。app bins 14m55s、desktop 14m55s，最新 zip 25,926,835 字节 SHA-256 2693fd9728aaf6f52a789ca2c0368d38564ad01b6fc43aeb42e0842cc2d021f4；真机验收副本 rev1→rev2 时间从 0/2s 变为 1.5/2.25s，旧 revision 未变。

## 2026-12-22 R4-UI-16b SetTrackItemSourceRange（协议 15）
- 新增 source_range 可写命令/core/validation/builder/candidate 草稿/inspector 入出点字段与 range diff；Node 191 passed（Rust 384+source test）。app bins 11m59s、desktop 13m49s；zip 25,969,669 字节 SHA-256 8bc3563bde945e29f891e0960ef0e7d11530a66c6b7ac7b6f63ec37eb5d62c8d；真机 Rev2→3 source_range 0.25–1.75s，旧 Revision 未变。

## 2026-12-22 R4-UI-16c SetTrackFlags（协议 16）
- 新增 track flags 可写命令（muted/locked，可解锁）+ builder/candidate/sets inspector + app/i18n；Node 194 passed。真机验收副本 Rev3→Rev4 muted=true/locked=true→Rev5 muted=true/locked=false，items/source_range 未变。app bins 13m12s、desktop 14m02s，zip 25,993,014 字节 SHA-256 3fe1a0fe37f095305cc4d817fbf772b8ba2f9135cdec72e3057b4cf7a1224b57。

## 2026-12-22 R4-UI-16d 轨道增删（协议 17）
- 新增 AddTrack/RemoveTrack 合同+core；builder/candidate/inspector/app 增删轨道按钮与 preview。Node 197 passed，Rust 387 passed / 2 ignored。真机 Rev5→Rev6 增加空字幕轨→Rev7 删除，audio track 不变。app bins 日志 67m31s（休眠/时钟跳跃）、desktop 16m31s；zip 26,048,080 字节 SHA-256 a6ad38d1e6bd353bc15634039ba52c8fbb202c1684191d0f50fa7d97b51726ce。

## 2026-12-22 R4-UI-16e AddTrackItem / 素材绑定 UI（协议18）
- 新增 AddTrackItem 合同/core 与 command_asset_refs 采集；preview builder/candidate previewBindTrackItem；app asset library 过滤 audio/caption；inspector 绑定候选按钮与空态。Node 201 passed，Rust 388 passed / 2 ignored；真机空态确认（无资产，不伪造）。app bins15m59s、desktop16m23s，zip 26,080,044 字节 SHA-256 d39951c71c5d9588c114d52da8ffa24471d1fa705ebe04e86131f06e128aae62。

## 2026-12-22 R4-UI-16f RemoveTrackItem（协议19）
- 新增 RemoveTrackItem 合同/core（item 移除、锁轨/缺失拒绝）、builder/candidate/inspector/app 移除所选片段按钮；Node 204 passed，Rust 389 passed / 2 ignored。真机 fork Rev1→2 移除 acceptance-clip、原 Rev7 仍保留。app bins15m12s desktop16m29s，zip 26,098,345 字节 SHA-256 9d7c32cb79dad7b8d2b6a93495e77dc1e65ff5d7f0d03e9ef6bbacc3eaf1a20b。

## 2026-12-22 R4-UI-16g timeline clip 拖拽移动
- pointer 拖拽只改 draft start（不写 Host），Preview timing 发 set_track_item_timing；app 集成+timeline 单测，Node 205 passed，Rust 389 passed（未改 Rust）。真机 fork Rev1 start1500→Rev2 start2000（拖拽 +81px 约 0.5s），duration/source_range/flags 未变，原 Rev7 不变。desktop 5m09s、app bins0.68s，zip 26,100,315 字节 SHA-256 06a14e816169804815f87eb3ad8f3046131253c3ed2c9315ec75a2d163efe438。

## 2026-12-22 R4-UI-16h timeline clip 键盘微调
- ←/→ 0.1s，Shift 0.5s，仅改 draft start 并保持 focus；markFocusable/aria-keyshortcuts；Node 206 passed，Rust 389 passed（未改）。真机 Rev2 start2000→Right2.1→Shift+Right2.6→Left2.5→采用 Rev3 start2500；duration/source_range/flags 未变。desktop 5m13s、app bins0.26s，zip 26,101,101 字节 SHA-256 05abefd89a24b558772cbd67152887c5913e61a3e02924f25c6dfaf7bc4e6649。

## 2026-12-22 R4-UI-19a 时间轴撤销/重做（会话内逆命令栈）
- 新增 inverseTimelineCommands、candidate undo/redo 栈（preview/adopt 新 Revision）、projectbar ↶/↷；修复 Undo/Redo 后草稿 sync 滞后（revision-aware）。Node 213 passed，Rust 389 passed。真机 Rev9 2.7→Undo Rev10 2.6→Redo Rev11 2.7，Spinner/标签同步，CLI 验证；其他字段不变。最终 zip 26,103,668 字节 SHA-256 57c5faec4b9770a8debb4e1cde295649c59ed8398fb6a730bf6d02465a6a7d28；desktop6m10s、app bins0.76s。

## 2026-12-23 R4-UI-19b 扩大 Undo/Redo 覆盖（场景/图层/动画，共16类）
- 逆命令新增9类并修复 revision-aware syncDefaults；Node 216 passed，Rust 389 passed。真机 scene1 duration 5→6 Rev12→Undo Rev13 5→Redo Rev14 6，CLI 验证。最终 zip 26,104,782 字节 SHA-256 c2edeea0145f3b80c35d025056acffd6b56b525012531d267e77bce04f216f4b；desktop2m58s、app bins0.47s。

## 2026-12-23 R4-UI-19c Undo/Redo 快捷键/场景增删逆命令/多步修复
- Ctrl/Cmd+Z、Ctrl/Cmd+Shift+Z、Ctrl+Y；输入框内不拦截；add_scene+placement 可逆，空 remove_scene 可逆；修复多步 undo redo 的 revision 期望。Node 218 passed，Rust 389 passed。真机 Rev23→24→25→Ctrl+Z Rev26→27，CLI 验证 scenes/duration。最终 zip 26,105,283 字节 SHA-256 c4d7e3c6bec29e064b095e978f40dfae7b3c350d7e3d81886868c76a391014a1；desktop3m50s、app bins0.11s。

## 2026-12-23 R4-UI-19d remove_scene 完整恢复逆命令
- remove_scene 逆命令支持含 layers/animations 的 fixed scene：add_scene→add_layer…→add_animation…→set_primary_placement。Node 218 passed，Rust 389 passed。真机 fork 新建 scene+文本层→删除→Undo，CLI 对照 scene JSON/placement 完全恢复。最终 zip 26,105,133 字节 SHA-256 be8a28b2839b74a8c2e0678a1cce38a247f9b80b5c85a1c8e519e170041f0c95；desktop4m32s、app bins0.42s。

## 2026-12-23 R4-UI-19e Undo/Redo 本地持久化与重启 hydration
- edit-history-session（workspace/actor/project，最多20，校验/损坏安全）+ candidate persist/hydrate（revision精确匹配）+ app render hydration。Node 222 passed，Rust 389 passed。真机两次重启：Rev6 dur8→Undo 自动启用→Rev7 dur7→再重启→Redo→Rev8 dur8；CLI确认。最终 zip 26,107,086 字节 SHA-256 76b9f5651bd2a3b572d999c62e997a33c84a741ea6a4c7fbdc610d287021fecf；desktop3m23s、app bins1.03s。

## 2026-12-23 R4-UI-19f 剩余非组件命令逆覆盖
- set_canvas/set_layer_asset/add_manual_lock/remove_manual_lock 逆命令；22 类非组件 CompositionCommand 全有逆向。Node 223 passed，Rust 389 passed。真机候选 JSON set_canvas 1280×720 Rev9→Undo Rev10 1920×1080→Redo Rev11 1280×720；CLI确认 scenes/tracks 不变。最终 zip 26,107,088 字节 SHA-256 90b67d51af780bedfcc3749a91a82e8f8beb2524c3ac601d45702fc64cc3d774；desktop3m02s、app bins0.61s。

## 2026-12-23 R4-UI-19g 组件属性命令逆覆盖
- 新增 8 类组件属性逆命令（slot/dataRef/override/style/intent）；Instantiate/Detach 仍不支持。Node 224 passed，Rust 389 passed。仅单测（无组件 UI 入口）。最终 zip 26,108,132 字节 SHA-256 1de40f72f6fd393919a26e4118a0cf7a0a5df30a12bfad639fb7e945265c1e92；desktop2m42s、app bins0.31s。

## 2026-12-23 R4-UI-19h RemoveComponentInstance（协议20）
- 新增 RemoveComponentInstance 合同/core 与 InstantiateComponent 逆命令；core roundtrip/missing/locked测试，Node 224，Rust 390。真机只读确认 protocol20 正常加载；组件无 UI 入口未做 GUI 操作。最终 zip 26,131,267 字节 SHA-256 fad2215d83fea78bf362f3ae62ceb781bf96d23a394315ebf22f05ff60dc0a26；desktop18m34s、app bins6m54s。

## 2026-12-23 R4-UI-19i Undo/Redo 成功反馈
- 新增 toast 成功反馈，并修复 checksController.load 无条件清 feedback 导致 toast 消失。Node 225 passed，Rust 390。真机 Rev14→Undo Rev15 显示“已撤销一步…”，Redo Rev16 显示“已重做一步…”，1s后仍在；CLI确认。最终 zip 26,131,555 字节 SHA-256 f957ea35f2ce62400e6338233f2c8d89c0356552357188dc709426c0483a4179；desktop4m57s、app bins0.56s。

## 2026-12-23 R4-UI-17b 导出渲染阻塞预警
- export-panel 在 revision tracks>0 时显示真实渲染不支持 non-primary tracks 的阻塞警告（count）；Node 226 passed，Rust 390。真机 Rev16 导出抽屉确认警告显示。最终 zip 26,132,393 字节 SHA-256 e5fe69b35faa81e364156b15ab7f544f4c004ff50ea253df67c91fa78e5da935；desktop5m38s、app bins0.60s。

## 2026-12-23 R4-UI-17c muted audio 渲染支持与真实 Rev16 成片
- provider renderer 允许空轨道和 muted audio；未静音 audio/overlay/caption 仍拒绝；工作台 warning count 同步 helper。Node 227、Rust 391。Rev16 对 2 个 CJK 文本层 + muted audio 真实渲染成功 job-76d1f28c…，mp4 16104 bytes hash 845f3412…，ffprobe 1920×1080 30fps 10s 300 frames。构建：app bins5m43s、desktop6m53s；zip 26,133,554 字节 SHA-256 e4c442759edc18f829476f1c0e742dced164b7b306df01066e559bb08692c29f；Host53680/desktop39328。

## 2026-12-23 交付审阅审批提示与真实交付绑定
- delivery review authorization_required→approvalRequired 文案；Node 229/Rust 391。Rev16 export binding+acceptance report ready_for_review；trusted approval 未代签，报告 pending。最终 app bins1m39s、desktop4m36s；zip 26,134,191 字节 SHA-256 a969bc5c14dc9d00602e6f718ec05ccdd70c4cfe39041e342021df2531bf4b2f；Host35548/desktop7196。

## 2026-12-23 R4-UI-20a shell
- desktop4m37s；zip 26,134,916 字节 SHA-256 a6608448e3eaaaefc2a9c43f01cff2911795c7cbe6d9740d34ccfa16a700eda0；Host36696/desktop46568。Node229/Rust391/OpenSpec8。

## 2026-12-23 R4-UI-20b topbar
- desktop5m11s；zip 26,135,597 字节 SHA-256 3ed135cc573cb44cf4cc79a7780a86db6ec71179d0bbd6765a294432d53cad5b；Host35520/desktop55644。Node229/Rust391/OpenSpec8。UIA 1280/960 CSS 顶栏验证通过。

## 2026-12-23 R4-UI-20c left pane
- desktop5m03s；zip 26,137,890 字节 SHA-256 7ca8de3500bd1cadf662e91e92f766bc0042f979f088b562ec815f8b326ddf6c；Host53644/desktop50148。Node230/Rust391/OpenSpec8。CUA 验证结构/草稿 tabs、层树、折叠恢复。

## 2026-12-23 R4-UI-20d stage chrome
- desktop4m25s；zip 26,138,396 字节 SHA-256 aed87e368c130b604ef441887118e66d2c20eb9eeb0148429c6f4cc95f079246；Host55512/desktop45856。Node231/Rust391/OpenSpec8。preview-status/overlay/container stage 已实装。

## 2026-12-23 R4-UI-20e shot cards
- desktop5m08s；zip 26,139,198 字节 SHA-256 99a37d3505a6e2a7e2999010a9a75f894d0f9493c943447df6176f633b0a253a；Host50500/desktop12152。Node232/Rust391/OpenSpec8。真机3列shot card。

## 2026-12-23 R4-UI-20f inspector
- desktop4m48s；zip 26,139,758 字节 SHA-256 90d88403bda985a6c80cbbe0104e6f3b59c01669719c3378dad4783323f6a66e；Host13916/desktop21028。Node232/Rust391/OpenSpec8。

## 2026-12-23 R4-UI-20g timeline chrome
- desktop6m16s；zip 26,140,369 字节 SHA-256 b9f047e11ae29153277065703d4b0848404c0721331240c1ca777e8625bebfb7；Host37048/desktop3736。Node233/Rust391/OpenSpec8。

## 2026-12-23 R4-UI-20h pages
- desktop6m02s；zip 26,142,354 字节 SHA-256 d922760c98fdf65518b5e067ff5ea70fffd79cdd8448e094bfe7e1c316d02ebd；Host33096/desktop21092。Node234/Rust391/OpenSpec8。

## 2026-12-23 R4-UI-20i settings
- desktop5m34s；zip 26,143,005 字节 SHA-256 204c81450bc368388a352446d77bbe38d3b5be6045d6367c1395b80f3faf8646；Host23716/desktop50720。Node234/Rust391/OpenSpec8。

## 2026-12-23 R4-UI-20j theme/expert
- desktop5m54s；zip 26,146,720 字节 SHA-256 383f9904bf88e8cf00ece9e9a6274fa531b3f9cc06444d074f76fc0e087e7d2e；Host40892/desktop44196。Node237/Rust391/OpenSpec8。

## 2026-12-23 mobile recovery
- desktop2m52s；zip26,146,975 字节 SHA-256 3f3a1b6e488dbc621a831d9bb17e12d3d9f7fa0884d14be9a57a942123998a25；Host18980/desktop2556。Node237/Rust391/OpenSpec8。

## 2026-12-23 R4-UI-24 projects view toggle
- desktop4m13s；zip 26,148,191 bytes SHA-256 b6b67e73107abcff14f077c340dfc040258f8784ef50d83f5f6a7980c9d4b388；Host38328/desktop41036。Node238/Rust391/OpenSpec8。Rev21 baseline recapture（external adopter）。

## 2026-12-23 R4-UI-25 jobs progress
- desktop5m24s；zip 26,149,018 bytes SHA-256 5e864dd9ef1b734e1671a2d8ae470c3c741c5291843be9cbef889966caec2e7e；Host39888/desktop46960；Node239/OpenSpec8。

## 2026-12-23 R4-UI-26 home entries
- desktop3m12s；zip 26,150,853 bytes SHA-256 85731d6391ea20fd2aab4adf02e8bcd9e0b03e6e424bd41af16c3f5f53d0ef77；Host35048/desktop23924；Node240/OpenSpec8；variants axe0/0。

## 2026-12-23 R4-UI-27 left context
- desktop3m10s；zip 26,151,931 bytes SHA-256 d4746df1c08b870b35feda964d3b19fbf6658a331e1b34b7d710234e274df2ea；Host53172/desktop28152；Node241/OpenSpec8。

## 2026-12-23 R4-UI-28 candidate preview
- desktop4m29s；zip 26,154,862 bytes SHA-256 8913abda4317347a3cbebd6e04a73702122f7e13d08f239ebcd6dacb22f293dc；Host39216/desktop52220；Node243/OpenSpec8。

## 2026-12-23 R4-UI-29 confirm modal
- desktop5m23s；zip 26,156,939 bytes SHA-256 d4d140b6df7e1266cd6b3fdcf0703968c5f94778ae8d0cd0dfa5bce694db700f；Host10660/desktop47752；Node244/OpenSpec8。

## 2026-12-23 R4-UI-30 axe incomplete
- desktop6m18s；zip 26,157,153 bytes SHA-256 0910f2cfbeaf7be50f1ea57796a0997476acfddaf48772a369659bfaee3c3bec；Host46824/desktop19788；Node244/OpenSpec8。

## 2026-12-23 R4-UI-33 state panels
- desktop4m14s；zip 26,160,397 bytes SHA-256 cc464b3c8f20d2fe1bfd4bc8b848dc5dd0435dc3aa9feebad0a36295cff628e5；Host2600/desktop27972；Node246/OpenSpec8。

## 2026-12-23 R4-UI-34 partial asset thumbnails
- desktop5m06s；zip 26,162,158 bytes SHA-256 b8b5767d50b359a5f6faada661058d7214f879cd8b829a32ef4b4385a279f5d6；Host25348/desktop7952；Node248/OpenSpec8。
