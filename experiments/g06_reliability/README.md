# G06 可靠执行隔离夹具

本 crate 是 S0 G06 的隔离实验代码，验证真实 SQLite/文件系统/进程上的：

- Unit of Work、CAS、幂等重放与失败回滚；
- 单写 Host 工作区所有权（OS 文件锁）、实例 epoch 轮转；
- Lease 发放、心跳续租、过期回收、旧 lease/旧 host epoch 迟到结果拒绝；
- 取消与结果提交的原子竞争、终态不回退；
- 真实多进程锁竞争与持有进程被终止后的锁释放；
- Windows Job Object 下的真实子/孙进程树取消、超时与 kill-on-close；
- Blob staging → 原子 rename → SQLite intent/artifact 提交与启动恢复（崩溃点隔离、
  未登记 Blob 隔离、已登记缺失/损坏报告）。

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

### 5. Windows Worker 进程树取消

- `JobObject` 封装 `CreateJobObjectW`、`SetInformationJobObject`
  （`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）、`AssignProcessToJobObject` 与
  `TerminateJobObject`；`process_is_running`/`wait_for_process_exit` 通过真实的
  `OpenProcess` + `WaitForSingleObject` 查询 PID 生命周期。
- `src/bin/g06_worker_probe.rs` 生成真实 root → child → grandchild 进程树；每个进程写
  独立 PID 文件。root 在父进程把它加入 Job Object 后才通过 gate 创建子进程，避免
  实验中的挂载竞态。
- 测试覆盖：显式 `TerminateJobObject` 杀掉整棵树并验证退出码；关闭 Job 句柄时
  `KILL_ON_JOB_CLOSE` 自动终止整棵树；150 ms 超时窗口后 root/child/grandchild 仍存活，
  随后终止并验证全部退出；root 提前退出但 child/grandchild 存活（部分失败）时，Job 仍能
  回收剩余进程。
- 本切片不是安全沙箱，未设置 CPU/内存/磁盘配额，也未集成 SDK IPC 取消消息。

### 6. Blob staging / rename / 提交 intent 与启动恢复

- `stage_blob` 在 `.autov/staging/<sha256>.part` 写临时文件并 `sync_all`；`record_blob_intent`
  再次校验 staging 哈希后持久化 `staged` intent；`install_staged_blob` 用
  `std::fs::rename` 原子移动到 `.autov/blobs/<sha256>` 并复验哈希；`commit_blob_artifact`
  在同一 SQLite 事务中登记 `artifacts`（ready）并把 intent 更新为 `committed`。
- `recover_blob_store` 是启动恢复：已登记 artifact 重新哈希校验，缺失/不匹配标为
  `damaged` 并报告；未登记的 final Blob、被放弃 intent 的 staging/final 文件移入
  `.autov/quarantine/`（不静默删除）；`staged` intent 变为 `aborted`（未 rename）或
  `orphaned`（已 rename 未登记），绝不产生伪成功 artifact。
- `src/bin/g06_blob_probe.rs` 用真实子进程在 `after_staging`、`after_intent`、
  `after_rename`、`after_registration` 四个点硬退出（无 Rust Drop 清理），父测试重新获取
  Host 后执行启动恢复取证。
- 已覆盖：staging 哈希不匹配拒绝、提交事务 trigger 失败回滚、已登记 Blob 缺失/损坏、
  内容相同但归属不同 artifact 的共享 Blob 不被误隔离、恢复幂等重跑。

## 使用的模式与边界

- 类型化值/错误：`WorkspaceHost`、`HostError`、`LeaseToken`、`ClaimedLease`、
  `SubmitOutcome`、`CancelOutcome`、`LeaseError`、`JobState`、`NodeState`、`AttemptState`。
- 事务内完成围栏判断、状态变更与结果写入；不把锁/租约判断留在 UI 或 Adapter。
- 真实 SQLite 文件、真实 OS 锁、真实进程；未用内存 mock 替代恢复/围栏证据。
- 单节点 Job + 单次 attempt 结构是当前最小切片，不代表完整生产 Job 图。
- Blob 切片只登记 artifact，不把 Blob 提交与 Job attempt/lease 终态或 outbox 放进同一事务。

## 尚未覆盖（不能据此完成任务 1.6）

- 用户私有 SDK 级 IPC 协议与握手（Windows 命名管道、管道安全描述符/ACL、连接认证、
  协议版本协商、请求取消与断线语义）；当前 helper 直接使用 SQLite 围栏，仅作 Host 用例的
  进程级模拟，不是 IPC 实现。
- Worker 的独立 staging、最小权限与 CPU/内存/磁盘限制；Job Object 挂载采用 test gate
  而非生产所需的创建即挂载（suspended/assign/resume）。
- 多节点 Job 调度、checkpoint、重试策略、取消消息传播到 Worker 的 IPC 路径。
- Blob 与 Job attempt/lease 终态、outbox 的原子提交；Worker 独立 staging；
  宽限期 GC 策略（当前恢复立即隔离）、目录 fsync/断电持久性证明、rename 中途崩溃点。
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
进程树与 Blob 恢复证据见
`experiments/reports/G06-2026-12-15-process-tree-blob-recovery.md`。

## 依赖与许可

- 直接依赖 `rusqlite 0.44.0`（MIT，bundled feature）；捆绑 `libsqlite3-sys 0.41.0`（MIT）
  与 SQLite。
- 直接依赖 `sha2 0.10.9`（MIT OR Apache-2.0）用于真实 SHA-256 内容哈希。
- Windows 专用依赖 `windows-sys 0.61.2`（MIT OR Apache-2.0），启用
  `Win32_Foundation`、`Win32_Security`、`Win32_Storage_FileSystem`、
  `Win32_System_JobObjects`、`Win32_System_Threading` features 调用 Job Object 与进程查询 API。
- 其余新增能力使用标准库：`std::fs::File::try_lock`/`unlock`（Rust 1.89+ 稳定 API）、
  `std::process`、`std::thread`、`std::sync`、`std::time`。
- 版本锁定见 `experiments/Cargo.lock`；G06 依赖闭包许可证为 MIT、Apache-2.0、Zlib
  兼容组合（详见报告与 `cargo metadata`）。
