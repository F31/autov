# S1 证据：常驻/复用 Worker 会话池

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 7.7 的 Worker 进程复用部分。  
> 结论：Worker 协议升级为多请求会话，Host 维护按资源限制匹配的空闲 Worker 会话池；同一 Worker 进程可跨任务复用，取消、超时、崩溃、协议错误或池关闭会销毁会话，不绕过 staging/DB/权限边界。

## 实现

- **多请求 Worker 会话**
  - [worker.rs](../contracts/autov-contracts/src/worker.rs) 协议版本升级为 **3**：stdin 为换行分隔请求，stdout 为心跳行与每个请求的最终响应行。
  - [autov-worker.rs](../apps/autov-app/src/bin/autov-worker.rs) 循环读取请求直到 stdin EOF；每个请求独立启动心跳线程，Provider 执行结束后停止心跳再写最终响应。
  - 单请求兼容路径：没有 ResourceLimits 的旧 Provider 调用使用 one-shot 会话，写请求后关闭 stdin，Worker 处理完即退出。
- **Host 会话与池**
  - [worker_session.rs](../apps/autov-app/src/worker_session.rs) 新增 `WorkerSession`：
    - 持有 Worker 进程、Job Object、stdin、 stdout/stderr 读取线程与有界 stderr 缓冲；
    - stdout reader 按行输出心跳/最终响应/协议错误/关闭事件；
    - 每任务预算在请求开始时重置，单行与单任务输出均不超过协议上限；
    - Drop 时终止 Job Object、杀并等待 Worker、回收读取线程。
  - `WorkerSessionPool` 按 `ResourceLimits` 精确匹配空闲会话；同一限制最多保留一个空闲会话，全局最多 4 个空闲会话；池 Drop 销毁所有空闲 Worker。
  - 活跃任务没有空闲会话时按需启动新会话；池只复用空闲会话，不阻塞/限流活跃调用。
- **任务生命周期与安全边界**
  - [worker_proxy.rs](../apps/autov-app/src/worker_proxy.rs) 每个任务独立注册/清理 Worker 心跳 guard，沿用取消、超时、磁盘巡检、staging 路径与响应协议校验。
  - 最终结果在归还池前再次校验：render 输出目录、compose 输出路径和结果类型必须匹配请求；伪造结果直接失败并销毁会话。
  - Worker 仍不接收数据库路径或凭据；租约续写仍由 Host 的 SQL 围栏完成。
- **部署**
  - Host 通过已有 `WorkerProcessClient` 使用池；无额外服务或数据库表。协议 v3 要求 Host 与 `autov-worker` 成对部署。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**126 passed, 0 failed**；
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
- [worker_process_contract.rs](../apps/autov-app/tests/worker_process_contract.rs)（11 项）新增真实 Worker 复用证据：
  - 相同 ResourceLimits 的两次 compose 复用同一 PID，spawn count 为 1；
  - 改变 ResourceLimits 后启动新 Worker，spawn count 为 2，空闲会话为 2；
  - 丢弃 Provider 后空闲 Worker PID 全部退出；
  - 取消/超时进程树测试现在使用带限制的池化会话，并确认错误后没有空闲会话残留。
- App 单元测试（3 项）包含结果路径校验拒绝伪造 render/compose 路径；
- [m0_e2e.rs](../apps/autov-app/tests/m0_e2e.rs) 的真实 Host→Worker→Skia/FFmpeg 路径在池化会话下通过；
- 既有 Worker 心跳、资源配额、路径/协议、lease recovery 与取消竞争测试继续通过。

## 边界与未闭合项

- 池是**空闲会话缓存**：活跃会话并发不受全局池容量约束，`max_workers` 目前仍映射为每个会话的 Job Object 活跃进程上限，而不是全局 Worker 并发上限。
- 空闲会话没有空闲超时/后台回收线程；它们存活到同限制替换、全局空闲上限淘汰或池 Drop。
- Worker 进程跨任务复用，但 Provider 对象仍按请求构造，尚未复用 Provider 内部实例。
- 复用键为资源限制，不含 JobId；相同限制的不同 Job 可能复用同一空闲进程。Worker 不保存 Job 状态或数据库凭据。
- 最终响应必须为单行 JSON；测试 fixture 在写最终响应后退出，因此不会被池复用。
- 真实 FFmpeg 复用测试在缺少 `AUTOV_FFMPEG/AUTOV_FFPROBE` 时显式 `not_run`。
- 输入句柄传递、迟到结果矩阵、OS ACL/网络沙箱、多 Worker 恢复矩阵仍未实现；S1 任务 7.6 已由 [Job 终态收口证据](S1-2026-12-16-job-terminal-closure.md) 勾选，7.7 仍保持未勾选。
- Host 可信本地审批通道、生产 `source.fetch` Provider 与授权直链导入 OperationPlan/Job 接线已由 [可信审批通道证据](S1-2026-12-16-trusted-approval-channel.md)、[source.fetch Provider 证据](S1-2026-12-16-source-fetch-provider.md) 与 [授权直链导入证据](S1-2026-12-16-authorized-direct-import.md) 实现；既有 Outbox 重试/游标仍按原边界开放。
