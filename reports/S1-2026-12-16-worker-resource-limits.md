# S1 证据：Worker 资源配额与测试 fixture 发布分离

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 7.7 的资源/日志/磁盘边界部分，以及测试 fixture 发布隔离。  
> 结论：Plan 的 `ResourceLimits` 已进入 Job 执行路径并传递到 Worker Provider；Windows Job Object 配置内存、CPU 速率与活跃进程上限，Host 对 staging 执行磁盘巡检，Worker/响应/日志边界保持有界。故障注入 fixture 已从生产 binary 目标移除，只由集成测试在运行时编译。

## 实现

- **Plan 资源限制传递**
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 为 render/probe/compose Provider 增加带 `ResourceLimits` 的默认方法；未实现的直接 Provider 保持旧行为。
  - [job.rs](../components/autov-core/src/job.rs) 在节点执行时传入 `plan.contract.resource_limits`。
  - [worker_proxy.rs](../apps/autov-app/src/worker_proxy.rs) 的 Worker Provider 读取限制并在启动 Worker 前配置 Job Object。
- **Job Object 配额**
  - [process.rs](../kernel/autov-kernel/src/process.rs) 的 `ProcessJob::set_resource_limits`：
    - `memory_mb` → 进程内存与 Job 内存上限（`JOB_OBJECT_LIMIT_PROCESS_MEMORY` / `JOB_OBJECT_LIMIT_JOB_MEMORY`）；
    - `cpu_cores` → 相对逻辑 CPU 的 Job CPU 速率硬上限（`JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP`）；当配额覆盖全部逻辑 CPU 时跳过 CPU 速率限制；
    - `max_workers` → 活跃进程上限 `max_workers + 1`（一个 Worker 加一个媒体子进程的 M0 边界）；
    - 同时保持 `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`。
- **磁盘巡检**
  - Worker 运行期间 Host 每约 50ms 统计 staging 目录大小（render 的 `output_dir`、compose 输出文件父目录），超过 `disk_mb` 即终止 Worker 进程树；退出后再次检查最终大小。
  - 这是 Host 巡检式限额，不是 Windows 文件系统硬配额。
- **既有边界**
  - 请求/响应 16 MiB 上限、stderr 保留 64 KiB 上限、超时/取消与进程树终止保持有效。
- **测试 fixture 分离**
  - 删除 `autov-worker-fixture` 生产 bin 目标；源码移至 [worker_fixture.rs](../apps/autov-app/tests/fixtures/worker_fixture.rs)。
  - [worker_process_contract.rs](../apps/autov-app/tests/worker_process_contract.rs) 在测试运行时用 `rustc` 编译该 fixture 到临时目录；Host runtime 与发布产物不再包含该可执行文件。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**120 passed, 0 failed**；
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
- [worker_process_contract.rs](../apps/autov-app/tests/worker_process_contract.rs)（8 项）：取消/超时进程树、崩溃/无效 JSON/伪造路径、进程数配额、磁盘配额、内存配额、超大响应拒绝、2 MiB stderr 洪泛下无死锁；
- [kernel process.rs](../kernel/autov-kernel/src/process.rs) 单元测试查询 Job Object，确认内存、CPU 速率、活跃进程与 kill-on-close 配置写入；
- [lease_recovery_contract.rs](../apps/autov-app/tests/lease_recovery_contract.rs) 记录 Provider 实际收到的 limits 等于 Plan 的 `resource_limits`；
- [m0_e2e.rs](../apps/autov-app/tests/m0_e2e.rs) 在默认 Plan 资源限制下继续通过真实 Host→Worker→Skia/FFmpeg 路径；
- OpenSpec 8/8、架构依赖 6 package、实验边界 7 manifest 检查通过；Markdown 链接检查 0 失效。

## 边界与未闭合项

- 磁盘配额是轮询巡检，存在快速写入的检测窗口；不是 OS 文件系统配额或沙箱。
- CPU 配额是 CPU rate 硬上限，不是 CPU 时间总量；`cpu_cores` 到逻辑 CPU 的映射在不同硬件上结果不同。
- `max_workers` 到 `ActiveProcessLimit` 的映射是保守 M0 近似；未来一个 Worker 需要多个子进程或常驻 Worker 池时应重新设计。
- Worker 自报心跳已由 [Worker 心跳证据](S1-2026-12-16-worker-heartbeat.md) 实现，常驻/复用 Worker 会话池已由 [Worker 会话池证据](S1-2026-12-16-worker-session-pool.md) 实现；输入句柄传递、迟到结果矩阵、OS ACL/网络沙箱仍未实现；S1 任务 7.7 保持未勾选。
- 资源限制仅在 Windows 生效；非 Windows 的 `ProcessJob` 回退为无操作。测试 fixture 的运行时编译需要测试环境提供 `rustc`。
- Host 可信本地审批通道、生产 `source.fetch` Provider 与授权直链导入 OperationPlan/Job 接线已由 [可信审批通道证据](S1-2026-12-16-trusted-approval-channel.md)、[source.fetch Provider 证据](S1-2026-12-16-source-fetch-provider.md) 与 [授权直链导入证据](S1-2026-12-16-authorized-direct-import.md) 实现；既有 Outbox 重试/游标、多 Worker 恢复矩阵等仍按原边界开放。
