# S1 证据：Worker 自报心跳与 Lease 续租筛选

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 7.6/7.7 中 Worker 自报心跳与 Host 续租联动部分。  
> 结论：Worker 在每个节点执行期间通过 stdout 心跳事件报告存活；Host 将心跳绑定到真实 Job/Node/Attempt/Lease 上下文，并只在 Worker 心跳新鲜时续租。Worker 仍不持有数据库或 lease 写权限。

## 实现

- **协议 v2：心跳事件 + 最终响应（后续多请求会话升级到 v3）**
  - [worker.rs](../contracts/autov-contracts/src/worker.rs) 将协议升级为版本 2，新增 `WorkerHeartbeat { protocol_version, heartbeat }` 和 `WORKER_HEARTBEAT_INTERVAL_MS` / `WORKER_HEARTBEAT_STALE_MS`。
  - [autov-worker.rs](../apps/autov-app/src/bin/autov-worker.rs) 在 Provider 执行期间默认每约 1 秒向 stdout 写入一条心跳 JSON 行（可用 `AUTOV_WORKER_HEARTBEAT_INTERVAL_MS` 调整；测试使用 100ms），执行结束后停止心跳线程，再写最终 `WorkerResponse` 行。
  - [worker_proxy.rs](../apps/autov-app/src/worker_proxy.rs) 的 stdout reader 按行解析心跳与最终响应；响应总量仍受 16 MiB 上限约束。
- **Attempt 上下文**
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 增加 `AttemptContext`（job/node/attempt/epoch/lease）。
  - [job.rs](../components/autov-core/src/job.rs) 在节点执行时从 `ClaimedAttempt` 构造上下文并传入带限制的 Provider 方法。
  - 验证：lease recovery 测试记录 Provider 收到的上下文，并断言其与数据库最新 lease 的 job/node/attempt/epoch/lease 完全一致。
- **Host 心跳注册表**
  - [worker_heartbeat.rs](../apps/autov-app/src/worker_heartbeat.rs) 保存每个尝试的最近心跳；Worker 调用开始/结束时由 guard 注册/清理。
  - [worker_proxy.rs](../apps/autov-app/src/worker_proxy.rs) 在 Worker 进程启动后注册尝试，读取到心跳事件时更新注册表；按 `AttemptContext` 归因，不依赖 worker 自报的 lease。
  - [service.rs](../apps/autov-app/src/service.rs) 的 `heartbeat_active_leases` 在存在 Worker 心跳记录时，只对最近心跳未超过过期阈值的 lease 续租；没有 Worker 记录时保留 Host-only 续租回退（用于非 Worker Provider 和既有测试）。
  - [autov-core-host.rs](../apps/autov-app/src/bin/autov-core-host.rs) 将同一个注册表同时注入 Worker Provider 与 HostService。
- **验证安全的边界**
  - Worker 只发送“我还活着”的信号，不接触 SQLite、lease 或提交权限；租约续写仍由 Host 的 SQL 围栏执行。
  - 陈旧心跳不会删除 lease；只是停止后续续租，由现有 lease 过期、Provider 超时/取消与恢复路径处理。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**124 passed, 0 failed**；
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
- [worker_process_contract.rs](../apps/autov-app/tests/worker_process_contract.rs)（10 项）包含：
  - `worker_heartbeat_lines_reach_host_registry_and_are_cleared`：Host 解析 fixture 心跳行、更新注册表，并在 Worker 结束后清理；
  - `real_worker_emits_heartbeat_while_ffmpeg_composes`：真实 `autov-worker` 在 100ms 心跳间隔下执行 300 帧 720p FFmpeg compose 时发出真实心跳（需要 `AUTOV_FFMPEG/AUTOV_FFPROBE`，未设置时显式 `not_run`）；
  - 既有取消/超时/资源配额/协议/路径测试继续通过；
- [job_cancellation_contract.rs](../apps/autov-app/tests/job_cancellation_contract.rs) 的 heartbeat 测试新增断言：陈旧 Worker 心跳时不续租且 lease expiry 不变，恢复新鲜心跳后继续续租；
- [worker_process_contract.rs](../apps/autov-app/tests/worker_process_contract.rs) 的进程树/取消测试继续证明 Worker 生命周期受 Job Object 管理；
- [lease_recovery_contract.rs](../apps/autov-app/tests/lease_recovery_contract.rs) 断言 Provider 上下文等于真实 lease；
- [m0_e2e.rs](../apps/autov-app/tests/m0_e2e.rs) 真实 Host→Worker→Skia/FFmpeg E2E 通过。

## 边界与未闭合项

- 心跳是 Node 执行期间的存活性信号，不包含阶段进度/百分比；没有独立的 WorkerLease 持久化表。
- 心跳间隔 1 秒、Host 判定陈旧 10 秒、现有 lease 时长 600 秒；陈旧只停止续租，不立即强杀 Worker，强杀仍由取消/超时/进程树路径负责。
- 常驻/复用 Worker 会话池已由 [Worker 会话池证据](S1-2026-12-16-worker-session-pool.md) 实现（协议随后升级到 v3）。
- 测试用 720p PNG 帧资产只属于测试 fixture；真实心跳测试在缺少 FFmpeg 环境时显式跳过。
- 协议版本已升至 2；Host 与 `autov-worker` 必须成对部署，旧版本 Worker 不会被接受。
- 输入句柄传递、迟到结果矩阵、OS ACL/网络沙箱、多 Worker 恢复矩阵仍未实现；S1 任务 7.6 已由 [Job 终态收口证据](S1-2026-12-16-job-terminal-closure.md) 勾选，7.7 仍保持未勾选。
