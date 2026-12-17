# S1 证据：任务 7.6 Job 状态机与终态边界收口

> 日期：2026-12-16（UTC+08:00）  
> 范围：任务 7.6 的 Job/JobNodeAttempt 状态机、唯一 Plan 引用、CAS/Lease/epoch/心跳、取消/提交单终态、恢复重试不改图，以及技术成功与审阅分离。  
> 结论：任务 7.6 的现有验收项均有生产代码和自动化测试证据。Job 只引用 Plan 的不可变 ID/hash 与运行状态；Claim 通过 CAS/Lease epoch 约束；取消与提交竞争由 Job 组件单终态裁定；恢复产生新 attempt 而不改 Plan；技术成功与 acceptance 审阅通过已彻底分离。因此勾选任务 7.6。Worker 输入句柄与租约过期迟到结果围栏已由 [Worker 输入句柄与迟到结果证据](S1-2026-12-17-worker-input-handles-late-result.md) 补齐；OS ACL/网络沙箱与更严格恢复矩阵仍归任务 7.7，未在本轮宣称完成。

## 实现与证据

- **Job / Attempt 状态与唯一 Plan 引用**
  - [job.rs](../contracts/autov-contracts/src/job.rs) 定义 `Job`、`JobKind`、`JobState`、`JobNodeAttempt`、`AttemptState`、`Lease` 和 `ExecutionRecord`；Job 仅保存 `plan_id`/`plan_hash`、运行状态、进度与 terminal reason。
  - [job.rs](../components/autov-core/src/job.rs) 的调度器只从 Plan 图读取节点和绑定；节点 attempt 记录 plan_node_id、attempt_no、lease/epoch、checkpoint 与结果引用，不保存第二份节点合同。
- **CAS、Lease/epoch 与心跳**
  - claim/finalize/cancel/renew 等路径使用事务 CAS 和 lease epoch 围栏；过期 lease 由 `recover_expired_leases` 处理。
  - [lease_recovery_contract.rs](../apps/autov-app/tests/lease_recovery_contract.rs) 验证真实生产计划中断后，恢复同一 Plan/hash、新建 attempt 并最终完成；未替换图或绑定。
  - [job_cancellation_contract.rs](../apps/autov-app/tests/job_cancellation_contract.rs) 覆盖 heartbeat 只续当前有效 attempt，过期/旧 epoch 续租不改变 lease。
  - [Lease 心跳证据](S1-2026-12-16-lease-heartbeat.md)、[Worker 心跳证据](S1-2026-12-16-worker-heartbeat.md) 与 [Worker 隔离证据](S1-2026-12-16-worker-isolation.md)。
- **取消/提交竞争与终态不回退**
  - [job_cancellation_contract.rs](../apps/autov-app/tests/job_cancellation_contract.rs)：
    - 取消信号传播后，最终提交竞争被拒绝，Job 到达唯一终态；
    - 已成功提交的 Job 再取消返回 `CancelOutcome::AlreadyTerminal`，终态不回退；
    - 迟到取消不产生第二个终态。
- **技术成功与人工审阅分离**
  - [acceptance_report_contract.rs](../apps/autov-app/tests/acceptance_report_contract.rs) 验证 Job succeeded 后报告仍为 `review=pending`、`delivery=ready_for_review`；只有可信审阅记录后才是 accepted；技术失败不能通过审阅变为 accepted。
  - [AcceptanceReport 证据](S1-2026-12-16-acceptance-report.md) 和 [可信审批通道证据](S1-2026-12-16-trusted-approval-channel.md)。
- **其他边界**
  - 取消后的 Worker 进程树、资源限制和 staging 输出不提交由 [Worker 进程证据](S1-2026-12-16-worker-isolation.md) 与 [Worker 资源限制证据](S1-2026-12-16-worker-resource-limits.md) 覆盖；这些属于 7.7 的进程/协议边界。

## 验证

- 完整测试：`cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**193 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- 关键回归测试：
  - Lease 过期恢复、同一 Plan/hash、新 attempt 重跑；
  - 取消/提交竞争、终态取消返回 `AlreadyTerminal`；
  - Grant/预算/Job/Outbox 启动事务回滚；
  - AcceptanceReport 技术成功等待可信审阅、失败报告不能 accepted；
  - Worker 取消/超时进程树与输出路径校验。
- 其他检查：
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 522 links / 0 broken；`git diff --check` 通过。

## 边界

- 任务 7.7 的 Worker 输入句柄与租约过期迟到结果围栏已由 [Worker 输入句柄与迟到结果证据](S1-2026-12-17-worker-input-handles-late-result.md) 补齐；OS ACL/网络沙箱和更严格的多 Worker 恢复矩阵仍未因 7.6 收口而完成。
- 本报告是任务 7.6 的收口审计，不新增运行时功能；7.8 的未知远程对账已由 [远程操作对账证据](S1-2026-12-17-remote-operation-reconciliation.md) 实现，7.3 的 PlanEstimate/RouteDecision/审批快照和 7.9 的能力注册分别由后续报告实现。
- 4.3（PPTX/PDF）、5.x 创作、6.x 媒体/编译器、8.x 桌面/MCP 与 12.x 发布验收仍未完成。
