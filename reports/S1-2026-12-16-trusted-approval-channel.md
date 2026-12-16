# S1 证据：Host 可信本地审批通道

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 7.4 的 Host 审批接线与可信本地审批通道；生产 `source.fetch` Provider 与授权直链导入由后续证据补齐。
> 结论：普通 Host IPC/MCP/Agent 调用不能签发或撤销 `ApprovalGrant`；只有受控本地 `autov-approve` 可执行文件在交互终端确认后可签发/撤销计划绑定的授权。签发由核心 Policy 规则与 SQLite 持久化执行，不绕过已有 StartJob grant 消费。

## 实现

- **传输层客户端身份**
  - [ipc.rs](../kernel/autov-kernel/src/ipc.rs) 在连接建立后通过 Windows `GetNamedPipeClientProcessId` 与 `QueryFullProcessImageNameW` 取得客户端可执行镜像路径，并通过 `RequestContext` 传给应用 handler（`HostServer::serve_with_context`）。
  - 普通 `HostServer::serve` 保持兼容；身份信息是传输元数据，授权判断仍由应用层完成。
- **Host 审批接线**
  - [api.rs](../contracts/autov-contracts/src/api.rs) 增加 `GetPlan`、`IssueApprovalGrant`、`RevokeApprovalGrant` 与 `HostResponse::Grant`。
  - [service.rs](../apps/autov-app/src/service.rs) 增加 `HostService::with_trusted_approver`、`handle_for_client`：
    - 普通 `handle` 没有可信客户端身份，审批变更返回 `AuthorizationRequired`。
    - 只有配置的受控审批可执行镜像可以签发/撤销；普通计划读取 `GetPlan` 仍可用。
    - `IssueApprovalGrantRequest` 只指定 grant id、plan、actor、action、uses、expiry；Host 从持久化 Plan 推导 workspace/project、plan hash、目的范围、成本上限、资源限制、policy epoch 和可信签发来源。
    - 签发仅允许 Plan 实际要求的 action；撤销校验 grant 所属工作区后写入撤销状态。
- **受控审批可执行文件**
  - 新增 [autov-approve.rs](../apps/autov-app/src/bin/autov-approve.rs) 与 `autov-approve` bin target。
  - 必须使用真实交互终端；显示 Plan hash、用途、节点数、effects、目的地、成本、资源限制和请求的 grant 范围，并分别要求输入 `APPROVE` / `REVOKE`。
  - [autov-core-host.rs](../apps/autov-app/src/bin/autov-core-host.rs) 仅信任与 Host 同目录的 `autov-approve`；缺失时记录警告并禁用审批变更。
  - `autov-approve` 与服务共享 [host_connect.rs](../apps/autov-app/src/host_connect.rs) 的本地 Host 发现/自动启动逻辑。
- **既有证据保持**
  - StartJob 继续按 effects/成本/目的地派生必需 action、消费 grant、预留预算并以幂等方式创建 Job/Outbox；新审批通道不改写该事务。
- `policy_epoch` 已由后续 [Policy epoch 证据](S1-2026-12-16-policy-epoch.md) 改为按工作区持久化并由可信渠道推进；旧 epoch Grant 启动新 Job 被拒绝。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**129 passed, 0 failed**；
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
- [approval_channel_contract.rs](../apps/autov-app/tests/approval_channel_contract.rs)（3 项）：
  - 真实 HostServer/Client IPC：可信镜像上下文可 `GetPlan`、签发 plan-bound grant，随后 StartJob 消费；错误 action 与过期 expiry 被拒绝；撤销后的 grant 不能启动 Job；
  - 无客户端上下文与非可信镜像路径的签发请求返回 `AuthorizationRequired`；
  - 真实 `autov-core-host` 从非受控的测试进程收到审批签发请求时返回 `AuthorizationRequired`（同目录 `autov-approve` 已构建存在）；
  - `autov-approve` 在非交互终端中拒绝执行。
- [m0_e2e.rs](../apps/autov-app/tests/m0_e2e.rs) 与既有 S1 测试继续通过。
- 审批通道依赖真实的 Windows 可执行镜像路径比较；测试使用测试进程自身镜像模拟可信客户端，生产使用同目录 `autov-approve`。

## 边界与未闭合项

- 信任边界是**同一 OS 用户下的受控可执行镜像路径 + 交互 TTY 确认**，不是签名校验、Windows Hello 或进程沙箱；同用户恶意进程仍可能替换/自动化受控程序，若要更强边界需可信 UI/签名/OS 隔离。
- 审批 CLI 只支持 Plan-bound grant；AgentRun-bound grant、预授权档位 UI、撤销入口 UI、授权查询列表仍属后续增强；动态 policy epoch 已由 [Policy epoch 证据](S1-2026-12-16-policy-epoch.md) 补齐。
- 新增 Host 协议方法是版本 1 的增量方法；Host 与 CLI/MCP 仍应作为同一套构建部署；旧客户端不会知道审批方法。
- 生产 `source.fetch` Provider 已由 [source.fetch Provider 证据](S1-2026-12-16-source-fetch-provider.md) 实现并装配进 Host Provider 容器；授权直链的 OperationPlan、受控权限入口、SourceAsset/RightsRecord/ImportReport 与 Job 执行接线已由 [授权直链导入证据](S1-2026-12-16-authorized-direct-import.md) 补齐。审批通道自身仍不直接发起网络请求。
- `httpbin.org/image/png` 真实公网正向验收与 GLink 40 项测试已通过，任务 4.4 已按现有验证项勾选；自有固定公网源与完整公网失败矩阵仍未执行。任务 1.7、7.4 已勾选；7.5/7.7/8.3 仍未整体勾选。
