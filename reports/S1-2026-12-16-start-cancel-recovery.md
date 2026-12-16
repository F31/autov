# S1 执行安全证据：授权启动事务、取消与租约恢复

> 日期：2026-12-16（UTC+08:00）  
> 范围：新批准建议的第一步——C06 授权/预算/Outbox 接入 Job 启动单事务、Job 取消传播与取消/提交原子裁定、过期租约恢复。  
> 结论：本轮具体执行安全范围已实现并通过自动化验证；S1 任务 7.5 已由后续 [类型化启动证据](S1-2026-12-16-typed-start.md) 补齐并勾选。任务 7.6 已由 [Job 终态收口证据](S1-2026-12-16-job-terminal-closure.md) 收口并勾选，其技术成功与人工审阅分离由 [AcceptanceReport 证据](S1-2026-12-16-acceptance-report.md) 实现；7.7 的输入句柄、迟到结果矩阵与 OS ACL/网络沙箱仍属后续。

## 实现

- **启动单事务**
  - [plan.rs](../components/autov-core/src/plan.rs) 的 `start_job` 在同一 UoW 事务内：
    - 校验 Plan 与幂等 Job；
    - 按 effects/成本/目的地派生必需的授权 action（Export/Network/Paid），要求每项 action 有对应 grant；
    - 消费 grant、预留一次预算、创建 Job、写入 `job.queued` Outbox 事件；
    - 幂等重放返回原 Job，不重复消费 grant；任一步失败全部回滚。
  - [events.rs](../contracts/autov-contracts/src/events.rs) 定义统一事件信封；[schema.rs](../storage/autov-infra/src/schema.rs) 增加 Schema v2 `event_outbox`；[repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 实现 Outbox 读写与 dispatch 标记。
  - Host API `StartJobRequest` 增加 `grant_ids`；CLI 支持重复 `--grant-id`。
- **取消传播与原子裁定**
  - [job.rs](../components/autov-core/src/job.rs)：
    - `run_job` 接收共享 `CancelToken`，render/probe/compose provider 都使用同一 token；
    - 节点完成/最终提交/失败记录前在事务内检查 `cancel_requested`；
    - 取消路径将 running attempt 记为 `Cancelled`，Job 经 `Cancelling` 进入终态 `Cancelled`；
    - 提交已成功时，后续取消返回 `AlreadyTerminal`，终态不回退。
  - [service.rs](../apps/autov-app/src/service.rs)：Host 维护 Job→CancelToken 注册表；取消先持久化，再通知 token；worker 结束清理注册表；启动时检查重复 spawn。
- **租约恢复**
  - [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 增加最新过期活跃 lease 与 queued job 查询。
  - [job.rs](../components/autov-core/src/job.rs) 的 `recover_expired_leases`：
    - 将过期 running attempt 记为 `Failed`/`LeaseExpired`；
    - 未取消 Job 重置进度并经 `RetryWait → Queued` 重新排队，重新执行同一不可变 Plan；
    - 已请求取消的 Job 优先进入 `Cancelled`；
    - 支持在已完成中间节点后重跑（重新 claim 新 attempt，不改图）。
  - [service.rs](../apps/autov-app/src/service.rs) 的 `recover_on_start` 在 Host 启动时执行恢复并 spawn requeued/queued Job；[autov-core-host.rs](../apps/autov-app/src/bin/autov-core-host.rs) 已接入该启动步骤。

## 实际验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**109 passed, 0 failed**。
- `cargo fmt --all -- --check`：通过；`cargo clippy --workspace --all-targets -- -D warnings`：通过。
- 架构依赖检查：6 个 workspace package；实验隔离检查：7 个生产 manifest；均通过。
- 新增/扩展证据：
  - [start_transaction_contract.rs](../apps/autov-app/tests/start_transaction_contract.rs)：本地启动/Outbox、缺少 grant 拒绝、grant 消费与预算预留、幂等不重复消费、Outbox 触发器故障导致 grant/预算/Job 全回滚；
  - [job_cancellation_contract.rs](../apps/autov-app/tests/job_cancellation_contract.rs)：provider 取消传播、HostService 取消信号阻止最终提交、成功 Job 后取消返回 `AlreadyTerminal`；
  - [lease_recovery_contract.rs](../apps/autov-app/tests/lease_recovery_contract.rs)：生产 Plan 真实转换 fixture 上，render 已成功、encode lease 过期后启动恢复，原 render attempt 保留、新 attempt 重跑、最终成功；验证 Plan hash 未变化；
  - 真实媒体 E2E 仍在全量测试中执行通过。

## 边界与未完成

- Outbox 事务内写入、实际 `job.queued` 投递与 `(event_id, consumer)` 去重已在后续 [Outbox 投递证据](S1-2026-12-16-outbox-delivery.md) 中实现；重试深度、cursor/快照和其他消费者仍开放。
- `start_preparation` / `start_production` 已由后续 [类型化启动证据](S1-2026-12-16-typed-start.md) 作为独立 Host/CLI 入口暴露，并与 `start_job` 共享单事务启动路径。
- Lease 心跳续租已由后续 [Lease 心跳证据](S1-2026-12-16-lease-heartbeat.md) 补齐；Worker 进程隔离/进程树强杀已由 [Worker 隔离证据](S1-2026-12-16-worker-isolation.md) 实现；并发多 Worker 下逐 attempt 恢复仍属 S1 后续。
- Host 可信本地审批通道、生产 source.fetch Provider 与授权直链导入 OperationPlan/受控权利确认/Asset-RightsRecord-ImportReport/Job 接线已分别由 [可信审批通道证据](S1-2026-12-16-trusted-approval-channel.md)、[source.fetch Provider 证据](S1-2026-12-16-source-fetch-provider.md) 与 [授权直链导入证据](S1-2026-12-16-authorized-direct-import.md) 实现；动态 policy epoch 已由 [Policy epoch 证据](S1-2026-12-16-policy-epoch.md) 实现。
- G05/任务 1.8 仍按用户批准延后，不宣称完整 Base。
