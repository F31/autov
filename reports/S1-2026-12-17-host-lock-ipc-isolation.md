# S1 证据：单写 Host 锁、工作区隔离与用户私有 IPC

> 日期：2026-12-17（UTC+08:00）  
> 范围：S1 任务 3.2 的 OS 独占锁、工作区状态目录隔离、用户私有 named pipe、workspace/协议/实例 epoch 握手与 CLI 代理连接。  
> 结论：一个工作区的可写 Host 由 OS 锁证明，残留锁文件不作为存活证据；每个工作区有独立锁、epoch 与 pipe；用户私有 IPC 校验 workspace、协议版本与实例 epoch；正常 CLI 通过 `HostClient` 代理连接。任务 3.2 已勾选；桌面与 MCP 尚未实现，它们按 8.1/8.4 接入时必须复用同一 `HostClient`，不得启动第二个核心。

## 实现

- **单写 Host 锁与实例 epoch**
  - [host.rs](../kernel/autov-kernel/src/host.rs)：`HostSession::acquire` 对工作区做 canonicalize，在 `<workspace>/.autov/host.lock` 上取得 OS 级独占字节范围锁。
  - 锁文件在释放后保留；残留 `host.lock` 不代表存活，新 Host 通过重新锁定同一文件恢复启动。
  - Host 成功取得锁后才递增并原子写入 `instance_epoch`；第二个存活 Host 被拒绝且不推进 epoch。
  - 工作区状态目录必须解析后仍位于工作区内，且不能等于工作区根；把 `.autov` 做成指向工作区外的 junction/重解析点会失败关闭，避免状态目录逃逸。
- **用户私有 IPC**
  - [ipc.rs](../kernel/autov-kernel/src/ipc.rs)：pipe 名称由当前用户 SID 与 canonical workspace 路径派生；单实例绑定，拒绝远程客户端。
  - 活动 pipe 使用受保护的 owner-only DACL，测试读取实际 SDDL 校验 owner、保护位与 ACE；客户端连接后必须完成握手。
  - 握手要求 workspace id、协议版本与实例 epoch 一致；不兼容协议、错误 workspace、过期 epoch 均返回结构化错误，不会被当作普通请求。
  - 单连接错误、畸形帧、超大帧与客户端断开只影响该连接；服务端继续接受后续连接。
- **工作区隔离**
  - 每个工作区拥有独立 `.autov`、独立锁路径、独立 epoch 文件与独立 pipe 名称；不同工作区可以同时各自持有 Host。
  - 同一工作区的不同路径表达（例如 `workspace/child/..`）canonicalize 到同一锁与 pipe，并争用同一 writer；不会产生第二个 writer。
  - `.autov` 经 junction 指向工作区外时，`HostSession::acquire` 拒绝启动且不在外部目录创建锁或 epoch。
- **客户端代理边界**
  - [host_connect.rs](../apps/autov-app/src/host_connect.rs)：普通 CLI 先连接现有 Host；仅在连接不可用时按环境拉起 `autov-core-host`，并在握手时使用统一 workspace id 与协议版本。
  - `autov` 与 `autov-approve` 经 `connect_or_start` 使用 `HostClient`，不在 CLI 进程打开 SQLite 或初始化可写状态。
  - `autov-backup` 与 `autov-reconcile` 是 Host 停止后的离线管理工具：它们取得同一 `HostSession` 锁后直接操作数据库，要求 Host 已停止；不把它们当作可并存的客户端入口。
  - 默认不监听 TCP；桌面/MCP 入口尚未实现，后续 8.1/8.4 必须复用 `HostClient` 或等价的 IPC 代理。

## 验证

- `kernel/autov-kernel/tests/host_transport.rs`：**19 项通过**，覆盖：
  - 残留锁文件恢复、第二个存活 Host 被拒绝、epoch 不推进；
  - 子进程持锁被杀死后 OS 释放锁、下一 Host epoch 递增；
  - 两个竞争进程只有一个 Host；
  - 握手往返、workspace/协议/过期 epoch 拒绝、连接/请求超时、畸形/超大帧、断开隔离；
  - owner-only pipe SDDL、watchdog 停止与进程被杀后的锁释放；
  - 新增不同工作区隔离、canonical 路径别名争用同锁、`.autov` junction 逃逸拒绝。
- [host_proxy_contract.rs](../apps/autov-app/tests/host_proxy_contract.rs)：**1 项通过**，验证 `connect_or_start` 复用已存在 Host，握手得到相同 epoch，同时在代理客户端存在时直接申请第二个 writer 被拒绝；服务端停止后锁释放且 epoch 递增。
- 全量串行测试：**226 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check` 与 `cargo clippy --locked --workspace --all-targets -- -D warnings`：通过。
- 架构约束、依赖检查、Rust 质量审计、安全/供应链与文档检查通过；当前 28 张 Schema 表、10 个 Repository、80 个生产 Rust 文件、457 个文本文件、123 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **649 links / 0 broken**。

## 边界

- 桌面（8.1）与 MCP（8.4）尚未实现，因此没有在真实 Tauri/MCP 进程中验证代理连接；本任务完成的是 Host 运行时与现有 CLI 的代理路径，后续入口必须消费同一 `HostClient`。没有桌面/MCP 启动第二个核心的路径在当前仓库中存在。
- 跨用户连接拒绝通过 pipe 的 owner-only SDDL 和 `PIPE_REJECT_REMOTE_CLIENTS` 验证，没有在本机创建第二个 OS 用户登录做实机连接。
- 工作区隔离约束的是 Host 状态目录不能逃逸工作区以及工作区间锁/pipe/epoch 独立；`.autov` 与工作区文件仍继承工作区目录的用户文件 ACL，不宣称同 OS 用户下的文件 ACL 隔离或磁盘加密。
- 离线 `autov-backup`/`autov-reconcile` 直接访问 SQLite 是因为它们在 Host 停止后执行恢复/对账；它们通过同一 OS 锁与 Host 互斥，不构成第二可写 Host。
- 当前 named pipe 实现为 Windows 实现；跨平台 IPC 传输未在 Base 本任务内提供。
