# S1 证据：Outbox 实际投递与 event_id 消费去重

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 可靠执行下一步中的 Outbox 投递段。  
> 结论：`job.queued` 事件现在由 HostService 实际投递并启动 Worker；重复投递按 `(event_id, consumer)` 去重；Schema 升级到 v3。Lease 心跳与 Worker 隔离已由后续记录补齐。

## 实现

- **Schema v3**
  - `event_deliveries(event_id, consumer, consumed_at_ms)` 以 `(event_id, consumer)` 为主键记录消费去重。
  - 迁移注册于 [schema.rs](../storage/autov-infra/src/schema.rs)；[repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 增加消费状态查询与 `INSERT OR IGNORE` 记录。
- **实际投递**
  - [service.rs](../apps/autov-app/src/service.rs) 的 `dispatch_pending_events`：
    - 读取 pending Outbox；
    - 对 `job.queued` 事件按 job 状态决定是否 spawn；
    - 已在运行/终态的 Job 不重复 spawn；
    - 同一 `(event_id, consumer)` 已消费时只清理 Outbox 的 dispatch 标记，不再执行处理逻辑；
    - 处理成功后在同一事务记录消费并标记 dispatched。
  - `StartJob` 现在提交后通过 Outbox 投递启动 Worker，不再绕过 Outbox 直接 spawn；`recover_on_start` 也会处理 pending 事件。
  - [autov-core-host.rs](../apps/autov-app/src/bin/autov-core-host.rs) 启动后台 Outbox 轮询线程（500ms），为启动后失败/未投递事件提供重试路径。
- **契约**
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 扩展 `OutboxRepository`：`was_event_consumed`、`record_event_consumed`。

## 验证

- 新增 [outbox_delivery_contract.rs](../apps/autov-app/tests/outbox_delivery_contract.rs)：
  - 对已标记消费的 `(event_id, consumer)`，投递器只标记 dispatched，不启动仍为 Queued 的 Job；
  - 新事件被实际投递，Job 经 stub provider 执行成功；
  - 投递后 Outbox pending 清空，`event_deliveries` 记录存在；两个 Job 状态相互独立。
- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**110 passed, 0 failed**；
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过。
- 既有的 [m0_e2e.rs](../apps/autov-app/tests/m0_e2e.rs) 在真实 Host IPC 路径上仍通过（全量环境中执行）。

## 边界

- 目前只为 `job.queued` 注册了消费者；其他事件类型会留在 pending，等待后续消费者。
- Outbox 尚无 attempt/backoff/错误列；游标分页、最新游标与失效游标快照回退已由后续 [事件游标证据](S1-2026-12-16-event-cursor.md) 补齐。后台轮询线程是 host 进程生命周期内的重试机制。
- `event_deliveries` 的去重按 consumer 维度，不等同于通用事件流消费协议。
- Lease 心跳续租已在后续 [Lease 心跳证据](S1-2026-12-16-lease-heartbeat.md) 中实现；Worker 独立进程隔离已在 [Worker 隔离证据](S1-2026-12-16-worker-isolation.md) 中实现。S1 任务 3.5、7.5 与 7.6 已分别随事件游标、类型化启动入口、Job 终态收口补齐勾选；7.7 仍受输入句柄、迟到结果矩阵、OS ACL/网络沙箱等未完成项影响。
