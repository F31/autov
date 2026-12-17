# S1 证据：PlanEstimate、RouteDecision 与审批快照

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 7.3 的 PlanEstimate 刷新、RouteDecision 路线诊断、ApprovalSnapshot 关联与计划身份不变性。  
> 结论：PlanEstimate、RouteDecision 与 ApprovalSnapshot 均作为不可变 Plan 的派生观察实现；估算/诊断记录不修改 Plan 或 Plan hash。RouteDecision 能列出当前绑定的 Provider/能力是否可用并给出结构化 MissingRequirement。ApprovalSnapshot 关联必需动作、Grant 与 policy epoch，但 StartJob 仍实时重校验 Grant；过期或 Plan 不匹配的 Grant 无法启动 Job。任务 7.3 已按现有验收项勾选。

## 实现

- **PlanEstimate**
  - [plan.rs](../contracts/autov-contracts/src/plan.rs) 的既有 PlanEstimate 增加持久化观察路径。
  - [plan_observation.rs](../components/autov-core/src/plan_observation.rs) 新增 `refresh_plan_estimate`、`list_plan_estimates`：
    - 估算时长取 Production RenderScene2D 节点的 frame_count / fps 计算；
    - 峰值内存取 Plan 资源上限，成本取 Plan 成本上限；
    - 记录 estimator version、confidence、静态观察警告与 Plan/capability snapshot 证据；
    - 每次刷新追加新记录，不修改 Plan。
- **RouteDecision**
  - [plan.rs](../contracts/autov-contracts/src/plan.rs) 新增 `RouteDecision`、`RouteSelection`、`MissingRequirement`。
  - [plan_observation.rs](../components/autov-core/src/plan_observation.rs) 新增 `diagnose_plan_route`、`list_route_decisions`：
    - 逐节点检查当前能力快照中的 capability 与 Provider id/version/build；
    - 输出选中路线是否可用、结构化缺口（capability unavailable、provider unavailable、provider build mismatch）及 fallback 不可用警告；
    - 证据引用包含 Plan hash 与能力快照 hash。
- **ApprovalSnapshot**
  - [policy.rs](../contracts/autov-contracts/src/policy.rs) 新增派生只读 `ApprovalSnapshot`，包含必需动作、关联 Grant、缺失动作、complete、policy epoch 与捕获时间。
  - [plan_observation.rs](../components/autov-core/src/plan_observation.rs) 新增 `approval_snapshot`；按 Plan scope、workspace、Grant action/plan hash/project、policy epoch、撤销、期限、剩余次数与签发时间计算覆盖。
  - Grant 的实时校验仍是 StartJob 的权威；ApprovalSnapshot 不替代 Grant 消费与授权检查。
- **存储与 API**
  - [schema.rs](../storage/autov-infra/src/schema.rs) 升级到 Schema v12，新增 `plan_estimates` 与 `plan_route_decisions`。
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 的 PlanRepository 增加估算/路线记录；PolicyRepository 增加按 Plan 列举 Grant。
  - [api.rs](../contracts/autov-contracts/src/api.rs)、[service.rs](../apps/autov-app/src/service.rs) 接入刷新/查询估算、诊断/查询路线、读取审批快照。
  - Host 的路线诊断使用当前已注册 Provider（renderer/probe/compose 恒在，source fetch/local import 按 Providers 可选）生成能力快照。
  - [autov.rs](../apps/autov-app/src/bin/autov.rs) 新增：
    - `autov plan estimate|estimates|route|routes|approvals <plan-id>`。

## 验证

- `cargo test --workspace -- --test-threads=1`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**196 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。默认并行全量运行曾因 Worker 计时测试在并发负载下超时失败；对应 Worker 测试单独串行复跑及全量串行复跑均通过，未隐去该时序波动。
- 新增 [plan_observation_contract.rs](../apps/autov-app/tests/plan_observation_contract.rs)：
  - Production Plan 连续刷新两次估算，Plan hash 前后不变，估算时长为 1000ms，历史按时间保存两条记录；
  - 正常 Probe Plan 路线诊断无缺失；自定义缺失 Provider 的 Plan 诊断出 `provider_unavailable`，路线标记不可用，诊断记录持久化；
  - 过期 Grant 的 ApprovalSnapshot 为 incomplete、缺失 Paid，使用该 Grant 启动 Job 返回 `AuthorizationExpired`；
  - 有效 Grant 的 ApprovalSnapshot complete；将另一个 Plan 的 Grant 用于本 Plan 启动返回 `AuthorizationRequired`。
- 既有关联测试继续覆盖 Policy epoch、撤销、并发 Grant 消费、Plan hash 测试向量与启动事务：
  - [policy_contract.rs](../apps/autov-app/tests/policy_contract.rs)
  - [approval_channel_contract.rs](../apps/autov-app/tests/approval_channel_contract.rs)
  - [start_transaction_contract.rs](../apps/autov-app/tests/start_transaction_contract.rs)
  - [contracts/autov-contracts/tests/plan_contract.rs](../contracts/autov-contracts/tests/plan_contract.rs)
- Schema 测试覆盖 v12 表。
- 其他检查：
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 540 links / 0 broken；`git diff --check` 通过。

## 边界

- PlanEstimate 是静态合同估算：时长仅从 Production RenderScene2D 节点计算，峰值内存与成本是计划上限，不包含实际运行样本、缓存命中或远程账单。
- RouteDecision 使用 Host 当前静态 Provider 注册，不直接消费 CapabilityRegistry 的健康/忙状态；7.9 的能力注册表与可信探测快照已独立实现，二者尚未合并为同一读取路径。
- ApprovalSnapshot 是只读派生视图，不持久化为独立授权事实；StartJob 仍以实时 Grant 校验和消费为准。
- 7.7 的 OS ACL/网络沙箱与更严格多 Worker 恢复矩阵仍未整体完成；7.8 的未知远程对账已由 [远程操作对账证据](S1-2026-12-17-remote-operation-reconciliation.md) 实现；7.9 的静态能力注册表由 [CapabilityRegistry 证据](S1-2026-12-16-capability-registry.md) 实现，外部软件/GPU 主动探测仍是后续边界。
- 4.3（PPTX/PDF）、5.x 创作、6.x 媒体/编译器、8.x 桌面/MCP 与 12.x 发布验收仍未完成。
