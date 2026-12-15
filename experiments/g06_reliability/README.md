# G06 可靠执行隔离夹具

本 crate 是 S0 G06 的隔离实验代码，验证真实 SQLite/文件系统/进程上的：

- Unit of Work、CAS、幂等重放与失败回滚；
- 单写 Host 工作区所有权（OS 文件锁）、实例 epoch 轮转；
- Lease 发放、心跳续租、过期回收、旧 lease/旧 host epoch 迟到结果拒绝；
- 取消与结果提交的原子竞争、终态不回退；
- 真实多进程锁竞争与持有进程被终止后的锁释放。

它不是正式存储、Job 状态机、Host 或 IPC 实现，不会被生产 crate 引用。

## 已覆盖

### 1. Unit of Work / CAS / 幂等（既有切片保留）

- `projects`（head revision）、`revisions`、`idempotency` 在同一 SQLite 事务提交。
- `BEGIN IMMEDIATE`、CAS 更新 head、幂等重放、同键不同请求冲突。
- SQLite trigger 注入“更新 head 失败”“写入幂等记录失败”，验证先行写入全部回滚。
- 两个真实文件连接竞争同一 base revision：只有一个成功。

### 2. 单写 Host 与实例 epoch

- `WorkspaceHost::open` 对 `<workspace>/.autov/host.lock` 调用 `std::fs::File::try_lock`
  （Windows 上为 `LockFileEx` 字节范围锁）。锁由 OS 随句柄释放，**不把锁文件存在当作存活证明**。
- 持锁后在 `<workspace>/.autov/workspace.sqlite` 的 `workspace_host` 单行记录中递增
  `epoch`，并写入本次 `instance_id` 与 PID。
- 锁文件在释放后保留，不删除；这样避免删除/重建锁文件造成竞争窗口。
- 同进程或跨进程的第二个 Host 得到 `HostError::WorkspaceLocked`，且不会推进 epoch。

### 3. Lease / 心跳 / 围栏

- `job_nodes` 保存当前 attempt 与 lease epoch；`job_attempts` 保存每次尝试的状态、
  `host_epoch`、`lease_epoch`、到期时间与结果哈希。
- `claim_node_attempt` 在 `BEGIN IMMEDIATE` 中 CAS 认领，签发
  `(job_id, plan_node_id, attempt_no, lease_epoch, host_epoch)`。
- 存活 lease 不可被抢占；过期或属于旧 host epoch 的 lease 可被新 attempt 回收，旧 attempt
  标记为 `expired`。
- `heartbeat` 只为当前 attempt/lease/host 延长到期时间；到期边界（`now >= expires_at_ms`）
  立即失效，被拒绝的心跳不修改数据库。
- `submit_attempt_result` 原子校验 host epoch、当前 attempt/lease、未过期、未取消，然后一次
  事务写入 attempt、node、job 状态；旧 attempt 或旧 epoch 不会覆盖当前结果，重复同哈希提交
  幂等返回 `AlreadySucceeded`，不同哈希返回 `ResultConflict`。
- `cancel_job` 与 `submit_attempt_result` 都是 `BEGIN IMMEDIATE`，赢家决定唯一终态；
  终态不回退，取消后的迟到结果被 `JobCancelled` 拒绝。
- SQLite trigger 在 job 更新点注入失败，验证 attempt/node 的先行成功标记全部回滚。

### 4. 真实多进程证据

`src/bin/g06_host_probe.rs` 是仅用于实验的进程级 helper：

- `hold`：在子进程中获取 Host 锁并保持，供父测试验证锁互斥、进程被杀后 OS 释放锁。
- 竞争测试用共享 start gate 让两个 `hold` 子进程同时启动，恰好一个获得 epoch 1，
  另一个得到 `locked`。
- `submit`：从独立进程携带旧/新 epoch token 提交结果，验证旧 epoch 被拒绝、新 epoch 被接受。

## 使用的模式与边界

- 类型化值/错误：`WorkspaceHost`、`HostError`、`LeaseToken`、`ClaimedLease`、
  `SubmitOutcome`、`CancelOutcome`、`LeaseError`、`JobState`、`NodeState`、`AttemptState`。
- 事务内完成围栏判断、状态变更与结果写入；不把锁/租约判断留在 UI 或 Adapter。
- 真实 SQLite 文件、真实 OS 锁、真实进程；未用内存 mock 替代恢复/围栏证据。
- 单节点 Job + 单次 attempt 结构是当前最小切片，不代表完整生产 Job 图。

## 尚未覆盖（不能据此完成任务 1.6）

- 用户私有 SDK 级 IPC 协议与握手（Windows 命名管道、管道安全描述符/ACL、连接认证、
  协议版本协商、请求取消与断线语义）；当前 helper 直接使用 SQLite 围栏，仅作 Host 用例的
  进程级模拟，不是 IPC 实现。
- Worker 进程树回收（Windows Job Object）、Worker 的独立 staging/最小权限、CPU/内存/磁盘限制。
- 多节点 Job 调度、checkpoint、重试策略、取消传播到 Worker、进程树超时回收。
- Blob staging/rename、DB commit intent/journal、启动恢复、未登记 Blob 隔离/宽限 GC、
  已登记但缺失损坏报告。
- 磁盘不足/损坏、远程未知状态与对账、WAL/并发压力矩阵。
- 跨平台验证（本次仅在 Windows 11 上运行）。

## 检查命令

```powershell
cargo fmt --manifest-path experiments/Cargo.toml --all -- --check
cargo clippy --manifest-path experiments/Cargo.toml -p autov-g06-reliability --all-targets -- -D warnings
cargo test --manifest-path experiments/Cargo.toml -p autov-g06-reliability
cargo test --manifest-path experiments/Cargo.toml
node experiments/tools/check-boundary.mjs
```

完整进程级与竞态证据见
`experiments/reports/G06-2026-12-15-host-lease-slice.md`。

## 依赖与许可

- 直接依赖 `rusqlite 0.44.0`（MIT，bundled feature）；捆绑 `libsqlite3-sys 0.41.0`（MIT）
  与 SQLite。
- 其余新增能力使用标准库：`std::fs::File::try_lock`/`unlock`（Rust 1.89+ 稳定 API）、
  `std::process`、`std::thread`、`std::sync`、`std::time`。
- 版本锁定见 `experiments/Cargo.lock`；当前传递依赖许可证为 MIT、Apache-2.0、Zlib 与
  Unicode-3.0 兼容组合。
