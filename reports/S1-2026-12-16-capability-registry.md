# S1 证据：CapabilityRegistry 与能力快照

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 7.9 的 Provider/能力/版本/健康/特性/设备类别注册表、声明与实际 Provider 交集、资源忙与未安装区分、可信探测入口与快照 hash。  
> 结论：能力快照现在由完整声明目录与当前 Host 已安装 Provider 求交集生成；缺失 Provider 标记为 `not_installed`，活动 Lease 对应能力标记为 `busy`，未知能力名称不会被 `supports()` 判定为支持。`ProbeCapabilities` 只允许可信本地渠道，快照 hash 以 canonical hash 生成并持久化。任务 7.9 已按现有验收项勾选。

## 实现

- **契约**
  - [capability.rs](../contracts/autov-contracts/src/capability.rs) 新增 `CapabilityHealth`、`CapabilityRegistryEntry`、`CapabilityRegistrySnapshot`：
    - 健康状态：`available`、`busy`、`not_installed`、`unverified`；
    - 能力/Provider/version/build、features、device_class、probe_at、valid_until；
    - `snapshot_hash()` 使用 canonical hash；
    - `supports("capability.id")` 只对健康为 `available` 的已声明能力返回 true，未知名称返回 false。
- **注册表构建**
  - [plan_support.rs](../components/autov-core/src/plan_support.rs) 增加完整能力/Provider 声明目录及 capability→provider 映射。
  - [capability_registry.rs](../components/autov-core/src/capability_registry.rs) 实现：
    - `build_registry_snapshot`：将声明目录与已安装 Provider 集合求交集；对缺失 Provider 输出 `not_installed`，对活动 Lease 对应能力输出 `busy`；加入能力 features、设备类别与有效期；
    - `current_registry_snapshot`：查询活动 Lease，经 Job/Plan 节点映射到能力后生成快照；
    - `persist_registry_snapshot`、`latest_registry_snapshot`、`list_registry_snapshots`。
- **存储**
  - [schema.rs](../storage/autov-infra/src/schema.rs) 升级到 Schema v13（本任务收口时；任务 7.8 后当前为 v14），新增 `capability_registry_snapshots`，按 snapshot hash 主键持久化。
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 新增 `CapabilityRepository` 并加入共享 UoW。
  - [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 实现快照插入与 latest/list 查询，读取时重新校验 hash。
- **Host / CLI**
  - [api.rs](../contracts/autov-contracts/src/api.rs)、[service.rs](../apps/autov-app/src/service.rs) 新增：
    - `GetCapabilityRegistry`：读取当前只读快照；
    - `ProbeCapabilities`：只允许可信本地渠道，生成并持久化快照；
    - `ListCapabilitySnapshots`：列出已持久化快照。
  - Host 的设备类别包含 OS、ARCH 与可用 CPU 并行度；Provider 安装集合来自当前 Host 配置。
  - [autov.rs](../apps/autov-app/src/bin/autov.rs) 新增 `autov capabilities`、`autov capability-snapshots`。
  - [autov-approve.rs](../apps/autov-app/src/bin/autov-approve.rs) 新增 `probe-capabilities`，交互确认后调用可信探测入口。

## 验证

- `cargo test --workspace -- --test-threads=1`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**201 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- 新增 [capability_registry_contract.rs](../apps/autov-app/tests/capability_registry_contract.rs)：
  - 声明目录含 source.fetch 但 Host 未安装时健康为 `not_installed`，`supports("source.fetch")` 为 false；
  - 未知能力名称 `supports("unknown.capability")` 为 false；
  - 活动 Lease 对应 MediaProbe 能力为 `busy`，区别于未安装和可用；
  - `cancel`/`network` 等 features、设备类别、probe/valid_until 与快照 hash 可追溯；
  - 相同输入 hash 稳定，busy 状态变化产生不同 hash；持久化后可 latest/list 读取。
- [approval_channel_contract.rs](../apps/autov-app/tests/approval_channel_contract.rs)：
  - 普通 IPC 调用 `ProbeCapabilities` 返回 `AuthorizationRequired`；
  - 可信渠道调用成功后持久化快照，`ListCapabilitySnapshots` 返回同一 hash。
- 既有 Plan 观察、Policy、Job 与存储测试继续通过；Schema 测试覆盖 v13。
- 其他检查：
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 572 links / 0 broken；`git diff --check` 通过。

## 边界

- 当前 Base 探测是宿主进程内注册表、活动 Lease 与 OS/ARCH/CPU 设备类别检查，不启动外部软件、不枚举 GPU、不执行 FFmpeg 版本探测；`ProbeCapabilities` 的可信渠道门已建立，未来具有副作用的探测必须沿用该门。
- 能力 features 当前来自能力合同声明（如 cancel、network、frame_sequence），尚未做 Provider 实际特性自报与冲突协商；声明与实际 Provider 的交集已体现在健康/安装状态。
- CapabilityRegistry 只登记和查询，不参与编译、调度评分、Policy 签发或项目写入；Plan 观察仍独立引用相关能力快照 hash。
- 7.7 的 OS ACL/网络沙箱与更严格多 Worker 恢复矩阵仍未完成；7.8 的未知远程对账已由 [远程操作对账证据](S1-2026-12-17-remote-operation-reconciliation.md) 实现。
- 4.3（PPTX/PDF）、5.x 创作、6.x 媒体/编译器、8.x 桌面/MCP、9.x/10.x、11.2–11.6 与 12.x 发布验收仍未完成。
