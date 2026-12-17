# S1 证据：Worker 输入句柄与迟到结果围栏

> 日期：2026-12-17（UTC+08:00）  
> 范围：S1 任务 7.7 的 Worker 输入句柄、协议版本、路径/哈希校验、迟到结果围栏与错误路径 staging 清理。  
> 结论：Worker 协议升级到 v4，Host 为 probe source、render font 文件和 compose frame 目录生成显式输入句柄，Worker 解析并校验这些句柄后才执行 Provider；old-lease 迟到 render 结果在租约恢复后被 `LeaseExpired` 围栏拒绝。任务 7.7 仍保持未勾选，因为 OS 文件 ACL/网络沙箱和更严格的多 Worker 恢复矩阵尚未实现。

## 实现

- **Worker 输入句柄**
  - [worker.rs](../contracts/autov-contracts/src/worker.rs)：
    - `WORKER_PROTOCOL_VERSION` 从 3 升到 4；
    - 新增 `WorkerInputHandle::{File, Directory}`；
    - `WorkerRequest` 携带显式 `input_handles`；
    - 文件句柄包含路径、内容哈希与可选字节数；目录句柄用于 frame 目录。
  - [worker_proxy.rs](../apps/autov-app/src/worker_proxy.rs)：
    - Host 在序列化前把任务路径替换为 handle id；
    - probe source、每个 render font 与 compose frame 目录分别生成 handle；
    - 已存在路径先规范化，避免 Worker 依赖 Host 当前目录。
- **Worker 解析与校验**
  - [autov-worker.rs](../apps/autov-app/src/bin/autov-worker.rs)：
    - 只接受绝对、无 `..` 的 handle 路径；
    - 文件必须存在、为普通文件，SHA-256 与句柄声明一致，可选字节数一致；
    - 目录必须存在且为目录；
    - handle id 必须非空、非重复且不含控制字符；
    - probe source 还必须与请求中的哈希/字节数一致；
    - render font 还必须与字体声明的 SHA-256 一致；
    - output 目录/输出文件路径必须绝对且无 `..`；
    - 缺少 handle、类型不符、哈希不符或路径越权均返回结构化 `worker_failed`。
- **迟到结果矩阵**
  - [job.rs](../components/autov-core/src/job.rs) 在 claim/finalize 失败路径清理 staging 目录，避免迟到结果失败后遗留临时产物。
  - [lease_recovery_contract.rs](../apps/autov-app/tests/lease_recovery_contract.rs) 新增阻塞 renderer + ManualClock 测试：
    - 节点执行中租约过期；
    - 另一事务执行 `recover_expired_leases`；
    - 旧 renderer 延迟返回后 `run_job` 以 `LeaseExpired` 失败，attempt 为 Failed，Job 回到 Queued。
  - 既有取消/终态测试继续覆盖迟到取消、取消与提交竞争、超时/取消进程树。
- **测试与 fixture**
  - Worker binary 单元测试覆盖句柄解析、哈希不匹配、缺失句柄、目录句柄和相对输出路径拒绝。
  - Worker proxy 单元测试覆盖 Host 将 probe source 重写为 handle id。
  - worker fixture 响应/心跳更新到协议 v4。

## 验证

- `cargo fmt --all -- --check`：通过。
- `cargo clippy --locked --workspace --all-targets -- -D warnings`：通过。
- `cargo test --locked --workspace -- --test-threads=1`：**218 passed, 0 failed, 2 ignored**。
- 专项验证：
  - `autov-worker` 二进制单元测试 3 项通过；
  - worker proxy 单元测试 2 项通过；
  - worker process contract 11 项通过；
  - m0_e2e 1 项通过（真实 Host→Worker→Skia/FFmpeg 路径）；
  - lease recovery 2 项通过；
  - job cancellation 4 项通过。
- 生产 Rust 质量审计、架构约束与安全扫描通过；安全扫描覆盖 453 个文本文件和 79 个生产 Rust 文件；OpenSpec strict **8/8**；Markdown 链接 **627 links / 0 broken**。

## 边界

- 任务 7.7 仍保持未勾选：Windows Job Object 只提供进程生命周期/资源边界，不等于文件系统或网络沙箱；OS ACL、网络限制和更严格的多 Worker 恢复矩阵尚未实现。
- 输入句柄为协议级授权，不替代 OS 权限隔离；同用户权限下的恶意 Worker 仍可能访问未列入句柄的文件。
- 当前句柄覆盖 probe source、render font 文件和 compose frame 目录；RenderSpec 仍不携带图像 asset 路径，Worker renderer 的 image resolver 尚未接入。
- Worker 输出路径由 Host 指向 staging，Worker 只拒绝相对/含 `..` 输出路径；没有独立 OS 输出根 ACL。
- 迟到结果测试覆盖租约过期恢复、迟到取消、取消/提交竞争和超时/取消进程树；未覆盖多 Host/多 Worker 全组合。
