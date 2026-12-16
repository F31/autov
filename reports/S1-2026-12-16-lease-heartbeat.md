# S1 证据：Job Lease 心跳续租

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 可靠执行下一步中的 Lease 心跳续租段。  
> 结论：Host 现在为本进程拥有的运行中 Job 周期性续租当前最新 attempt lease；旧 epoch/已完成 attempt 的续租会被 SQL 围栏拒绝。Worker 独立进程隔离随后由 [Worker 隔离证据](S1-2026-12-16-worker-isolation.md) 补齐。

## 实现

- **仓储与围栏**
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 增加 `list_active_leases` 与 `renew_lease`。
  - [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 在 SQL 中校验：
    - lease id/job/node/attempt/epoch 匹配；
    - attempt 仍为 `Running` 且 epoch 一致；
    - 该 lease 仍是该 node 的最新 epoch/attempt。
  - 更新只延长 `expires_at_ms`，不改变 lease identity。
- **心跳**
  - [job.rs](../components/autov-core/src/job.rs) 提供 `ATTEMPT_LEASE_DURATION_MS = 600_000`，claim 与心跳使用同一时长。
  - [service.rs](../apps/autov-app/src/service.rs) 的 `heartbeat_active_leases` 只处理当前 Host 注册表中的活跃 Job；不会为未知或已完成 Job 续租，并将新到期时间设为旧值与本机当前时间+租期中的较大值。
  - [autov-core-host.rs](../apps/autov-app/src/bin/autov-core-host.rs) 启动每 1 秒运行一次的 Lease 心跳线程。
- **恢复关系**
  - 服务正常运行时由心跳续租；若 Host 失效，心跳停止，后续启动的 `recover_expired_leases` 按过期租约重新排队。

## 验证

- [job_cancellation_contract.rs](../apps/autov-app/tests/job_cancellation_contract.rs) 新增 `heartbeat_renews_only_the_active_owned_attempt_lease`：
  - 阻塞中的 stub 端口测试 Job 被 Host 启动并进入 Running；
  - 心跳后 lease id/epoch 不变、`expires_at_ms` 严格增加；
  - 随后取消仍到达 `Cancelled`。
- 全量 `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：111 passed, 0 failed。

## 边界

- 心跳由 Host 后台线程按当前注册表续租；独立 Worker 协议与进程树隔离已在后续 [Worker 隔离证据](S1-2026-12-16-worker-isolation.md) 实现，资源配额已在 [Worker 资源限制证据](S1-2026-12-16-worker-resource-limits.md) 实现，Worker 自报心跳已在 [Worker 心跳证据](S1-2026-12-16-worker-heartbeat.md) 实现。
- 尚未实现每次心跳失败的重试/退避指标与 UI 展示。
- 过期租约恢复目前按单 runner 串行假设处理；并行多 Worker 下逐 attempt 恢复仍需设计。
