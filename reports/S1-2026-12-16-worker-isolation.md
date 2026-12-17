# S1 证据：Worker 独立进程隔离、取消与进程树管理

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 可靠执行下一步中的 Worker 进程隔离段。  
> 结论：M0 节点现在由独立 `autov-worker` 子进程执行；Host 通过有界 JSON 协议、超时/取消、Windows Job Object 进程树终止与输出路径校验进行监管。Worker 不接收数据库路径或存储凭据。

## 实现

- **Worker 协议**
  - [worker.rs](../contracts/autov-contracts/src/worker.rs) 定义 `WorkerRequest/WorkerResponse`、`WorkerTask`（render/probe/compose）与 `WorkerResult`；协议版本已由后续 [输入句柄与迟到结果证据](S1-2026-12-17-worker-input-handles-late-result.md) 升级到 4，并加入显式 `input_handles`。请求和响应均设大小上限。
- **Worker 进程**
  - [autov-worker.rs](../apps/autov-app/src/bin/autov-worker.rs)：从 stdin 读取一个请求，只按请求使用 rust-skia / FFmpeg Provider；stdout 只输出一个有界 JSON 响应；不打开 SQLite、不接收 workspace 数据库路径。
  - [worker_fixture.rs](../apps/autov-app/tests/fixtures/worker_fixture.rs) 是仅用于集成测试的故障注入源码（进程树、无效 JSON、伪造输出路径、非零退出），由测试运行时编译，不进入发布产物，也不被 Host 运行时引用。
- **Host 侧代理**
  - [worker_proxy.rs](../apps/autov-app/src/worker_proxy.rs) 实现进程型 `Scene2DRenderer`/`MediaProbeProvider`/`MediaComposeProvider`：
    - 每个节点启动一个 Worker 进程；创建 Job Object 并 assign 后才发送请求；
    - 请求/响应/stderr 均有上限；
    - 超时、取消、Worker 非零退出与无效协议均转为结构化错误；
    - 校验 render 的 `output_dir`、compose 的 `output_path` 必须等于 Host 指定的 staging 路径；
    - 结束时关闭 Job Object，遗留后代被 kill-on-close 终止。
- **进程树原语**
  - [kernel process.rs](../kernel/autov-kernel/src/process.rs) 新增生产 Windows Job Object 封装，并提供进程存活/退出等待函数；非 Windows 平台提供受限回退。
- **Host 接线**
  - [autov-core-host.rs](../apps/autov-app/src/bin/autov-core-host.rs) 改为使用 Worker-backed Providers；**必须同时部署 `autov-worker`，或设置 `AUTOV_WORKER` 指向 Worker 可执行文件**。
  - 真实 E2E 测试会设置 `AUTOV_WORKER` 并验证 Host→Worker→Skia/FFmpeg 的完整路径。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**114 passed, 0 failed**；
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
- [worker_process_contract.rs](../apps/autov-app/tests/worker_process_contract.rs)（3 项）：
  - 取消信号终止真实 Worker 的 child/grandchild 进程树；
  - 超时终止真实进程树并返回 `worker_failed`；
  - Worker 崩溃、无效 JSON、伪造 compose 输出路径均被拒绝；
- [m0_e2e.rs](../apps/autov-app/tests/m0_e2e.rs) 在真实 Host IPC 路径上通过 Worker 子进程完成渲染、编码与 probe；
- 架构依赖检查 6 个 package、实验隔离检查 7 个生产 manifest 通过。

## 边界

- Worker 自报心跳已由 [Worker 心跳证据](S1-2026-12-16-worker-heartbeat.md) 实现；常驻/复用 Worker 会话池已由 [Worker 会话池证据](S1-2026-12-16-worker-session-pool.md) 实现。
- Job Object 提供生命周期/进程树边界与 kill-on-close，不是文件系统或网络沙箱；OS ACL/网络限制仍需后续。
- 资源配额已由后续 [Worker 资源限制证据](S1-2026-12-16-worker-resource-limits.md) 补入；输入句柄传递与租约过期迟到结果围栏已由 [Worker 输入句柄与迟到结果证据](S1-2026-12-17-worker-input-handles-late-result.md) 补齐；OS ACL/网络沙箱与更严格多 Worker 恢复矩阵仍属后续。
- Worker 输出校验覆盖路径与协议形状；完整媒体输出验证仍由 Job/Provider 合同与后续测试覆盖。
- 测试 fixture 源码不进入发布产物；正式部署只需 `autov-core-host`/`autov-worker`。
