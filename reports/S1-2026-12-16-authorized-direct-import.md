# S1 证据：授权直链导入闭环

> 日期：2026-12-16（UTC+08:00）
> 范围：S1 任务 4.4 的 OperationPlan、受控用途/权利确认、Host/Job 执行、SourceAsset/RightsRecord/ImportReport 登记与失败清理。
> 结论：Base 授权直链导入已形成可执行闭环，使用现有生产 `source.fetch` Provider 和受控 `autov-approve` 入口；退出 VPN/代理后，使用 `https://httpbin.org/image/png` 完成真实公网 DNS、TLS、下载、Blob、Asset/RightsRecord/ImportReport 验收，GLink 隔离夹具 40 项亦通过。任务 4.4 已按现有验证项勾选；桌面 UI、下载进度、速率/并发限制与秘密引用存储仍是后续改进项。

## 实现

- **OperationPlan**
  - [compiler.rs](../components/autov-core/src/compiler.rs) 新增 `compile_import`：Workspace scope、`purpose=import`、`operation_kind=import`，固定单 `source.fetch` 节点。
  - Plan 记录 `DirectUrl` 输入、用途、访问/使用权利确认、声明者、取得时间、大小上限与规范化目标 origin；`approved_data_destinations` 只包含该 origin，因此 Network grant 与重定向范围有明确边界。
  - `source_fetch_origin` 位于 [capability.rs](../contracts/autov-contracts/src/capability.rs)，与 Provider URL 解析在 origin 规则上有一致性测试；URL 仍使用 GLink 的最终边界校验。
  - SourceFetch 节点绑定 `autov-providers-source-fetch` Provider build，并在相关能力快照中加入 `source.fetch` 描述；原 Probe/Production 计划快照与既有计划 hash 不改变。
  - Job 执行前把 Plan 中的逻辑 staging 标签替换为受管 per-attempt staging，并拒绝非受控标签或逃逸 staging 的输出路径。
- **受控用途/权利入口**
  - [autov-approve.rs](../apps/autov-app/src/bin/autov-approve.rs) 新增 `import-url`：交互终端显示 origin、用途、大小上限与声明者，必须输入 `CONFIRM` 后才创建导入计划。
  - Host 只允许受控 `autov-approve` 可执行文件调用 `CreateImportPlan`；普通 Host IPC/MCP 与一般 CLI 返回 `AuthorizationRequired`。
  - 只接受 `access_right_confirmed` 与 `use_right_confirmed` 均为真的计划；Network grant 仍由单独的受控 `grant --action network` 签发。
  - [autov.rs](../apps/autov-app/src/bin/autov.rs) 新增通用 `start --plan` 与只读 `import report <job-id>`；命令行 `--plan`/`--grant-id` 已纳入参数契约。
- **Host / Job / Content**
  - Host API 新增 `CreateImportPlan`、`GetImportReport`；`JobResult` 增加可选 `ImportReport`。
  - [job.rs](../components/autov-core/src/job.rs) 执行 `source.fetch` 后校验输出存在、位于 attempt staging 内、Blob hash/长度与 Provider 结果一致。
  - 成功时在同一个 SQLite 事务里提交 SourceAsset（当前以 `Asset` 表达）、RightsRecord 与 ImportReport，并把 Job/attempt 推进到成功；不创建项目或 Revision。
  - 失败或 Provider 报错时不写 Asset/ImportReport；Job attempt 保留错误并通过 `job.terminal_reason` 暴露失败原因。
  - RightsRecord 扩展了 `access_right`、`use_right`、`commercial_right`、`distribution_right`、`attribution_right`，以及来源 URL、取得时间、声明者。导入只将访问/使用标记为 `declared`；商用、分发、署名保持 `unknown`，原有 `commercial_use`/`distribution` 保持 false。
  - 新增 schema v4 表 `content_import_reports`，保存按 job 查找的报告 JSON；导入报告包含脱敏 requested/final URL、重定向次数、Asset/内容信息、权利记录、purpose 与 warnings。
- **Provider**
  - `SourceFetchRequest` 增加 purpose、访问/使用确认、声明者、取得时间；`SourceFetchResult` 增加脱敏 requested/final URL 与重定向次数。
  - Provider 现在要求明确的权利确认和声明者，不再把未确认输入当作完成；继续由 GLink 规则负责 PublicOnly、逐跳 DNS/IP、重定向、TLS、限制、取消与 staging 清理。
- **签名 URL**
  - 交互式入口不打印完整 URL；计划和执行结果只在受控本地状态中保留所需 URL。
  - Provider 返回和 ImportReport/Asset rights 使用脱敏 URL；普通 CLI `job result` 与 `import report` 输出不包含查询串。
  - 尚未引入独立的秘密引用存储；Plan 原始 URL（含可能的签名查询）仍存放在本地 Plan JSON 中，属于待完善边界。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**146 passed, 0 failed, 2 ignored**；ignored 项为 opt-in 公网验收测试；
- [import_contract.rs](../apps/autov-app/tests/import_contract.rs)（4 项，含 1 项 ignored 公网测试）：
  - 未受控客户端不能创建导入计划；未确认权利被拒绝；计划为 Workspace/Import、包含目标 origin 和 Network effect、无项目；无 Network grant 不能启动；
  - 真实 HostService Job 线程 + 假 SourceFetch Provider：成功登记 Asset、RightsRecord、ImportReport，Blob 存在，JobResult/GetImportReport 可读取，URL 为脱敏值且无项目；
  - Provider 失败时 Job Failed，无 Asset、无 ImportReport、无 Blob；
- 真实公网测试（本机退出 VPN/fake-IP 后）：
  - 系统 DNS：`httpbin.org` A `54.172.45.38`、`44.209.237.184`、`3.221.253.123`；AAAA `2600:1f18:2da1:d401:3bc4:1b7d:6e3d:8acb` 等；
  - `cargo test -p autov-providers --test public_source -- --ignored --nocapture`：通过，`image/png`、8090 bytes、SHA-256 `541a1ef5373be3dc49fc542fd9a65177b664aec01c8d8608f99e6ec95577d8c1`、0 次重定向；
  - `cargo test -p autov-app --test import_contract public_source_import_registers_asset_and_report -- --ignored --nocapture`：通过，真实 HostService Job 登记 Asset/ImportReport，Blob 存在，媒体类型与哈希与 Provider 结果一致；
  - GLink 隔离夹具：`cargo test --manifest-path experiments/g_link/Cargo.toml --offline`，**40 passed**。
- [approval_channel_contract.rs](../apps/autov-app/tests/approval_channel_contract.rs)（4 项）：新增真实 Host 二进制拒绝一般进程 `CreateImportPlan` 的 IPC 用例，以及 `autov-approve import-url` 拒绝非 TTY 的用例；
- [source_fetch/mod.rs](../providers/autov-providers/src/source_fetch/mod.rs) 生产 Provider 23 项单元测试继续覆盖 PublicOnly、解析地址、HTTPS 无根失败、重定向、超限、取消、URL 脱敏与 origin 解析一致性；
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
- schema v4 迁移由现有 SQLite 迁移测试与导入闭环真实读写验证；OpenSpec strict 8/8、架构依赖检查 6 package、实验边界检查通过、Markdown 链接 362 links / 0 broken、`git diff --check` 通过。

## 真实公网验收（2026-12-16）

- 按用户确认使用 `https://httpbin.org/image/png`，并在本机退出 VPN/fake-IP 后重试；系统 DNS 返回真实公网 A/AAAA 地址。
- 新增 opt-in ignored 测试 [public_source.rs](../providers/autov-providers/tests/public_source.rs) 和 [import_contract.rs](../apps/autov-app/tests/import_contract.rs) 的 HostService 公网用例，均通过。测试未放宽 PublicOnly 或接受 benchmarking/fake-IP 地址。
- `httpbin.org` 是公共测试服务，内容可能更新；本次哈希、字节数与 DNS 结果作为 2026-12-16 的验收证据，长期回归仍使用隔离 loopback/GLink 夹具。
- 任务 4.4 的 GLink 安全夹具与真实测试源验证项现已通过，并已勾选。

## 后续改进与未运行项

- 这次真实公网验收覆盖一次成功正向直链；真实公网重定向/失败/取消/超限矩阵仍以 GLink loopback 夹具验证，尚未在公共网络重复。长期使用固定自有公网源有助于持续回归。
- Base 当前只有受控 CLI 入口；没有桌面 UI。权限声明仍是本地用户输入 + 受控可执行文件/TTY，不是签名或 OS 强认证。
- 下载进度（实际字节/未知长度不确定进度）、速率/并发限制、完整 FFprobe 媒体探测尚未实现；Provider 的 Content-Type/签名检查承担当前导入类型探测。
- 导入失败不生成 ImportReport；失败原因只在 Job attempt/terminal_reason 中，尚未提供独立失败报告接口。
- 未引入独立签名 URL/令牌秘密引用；原始 URL 仍进入本地 Plan JSON，命令行本身也可被 shell 历史记录。ImportReport 与 Asset rights 已脱敏。
- 跨 origin 重定向仍采取拒绝策略；复杂鉴权/连接器、动态 policy epoch、完整 SBOM/漏洞扫描与真实公网审计仍开放。

## 后续变更

- 任务 4.1 在导入成功事务中追加 Original Representation，并将内容模型推进到 Schema v5；资产种类记为 SourceAsset。实现、迁移与测试见 [Content Hub 核心证据](S1-2026-12-16-content-hub-core.md)。
- 任务 4.2 为导入尝试增加 ImportSession 失败/成功生命周期，并把 ImportReport 扩展为 DirectUrl/LocalFile 共用报告；直链导入仍不生成 Proxy/Thumbnail。实现与测试见 [本地导入证据](S1-2026-12-16-local-import.md)。
