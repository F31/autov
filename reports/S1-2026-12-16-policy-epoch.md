# S1 证据：持久化 Policy Epoch 与旧授权失效

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 7.4 的动态 policy epoch 收口；既有的 Policy 决策、ApprovalGrant 签发/校验/消费/撤销、可信渠道和预算账本证据保持不变。  
> 结论：Policy epoch 现在按工作区持久化，默认为 1，只能由可信 `autov-approve` 在交互确认后推进；Grant 与签发时的当前 epoch 绑定，StartJob 使用当前 epoch 校验。推进 epoch 后旧 epoch Grant 不能启动新 Job（`PolicyEpochStale`），已有 Job、预算与历史记录不被回滚。任务 7.4 已按现有验证项勾选。

## 实现

- **Schema v9**
  - [schema.rs](../storage/autov-infra/src/schema.rs) 新增 `policy_epochs(workspace_id, epoch)`，当前 Schema 升级到 v9。
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 的 `PolicyRepository` 增加 `policy_epoch` 与 `advance_policy_epoch`。
  - [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 实现按工作区读取（缺省为 `INITIAL_POLICY_EPOCH = 1`）与 CAS 式推进（期望值必须匹配，新值更大）。
- **核心 Policy 与 Start 接线**
  - [policy.rs](../components/autov-core/src/policy.rs) 新增 `INITIAL_POLICY_EPOCH`（来自 contracts policy）、`current_policy_epoch`、`advance_policy_epoch`；`issue_grant` 在同一事务中校验 Grant 的 epoch 等于当前工作区 epoch。
  - [plan.rs](../components/autov-core/src/plan.rs) 的启动授权检查改为读取当前工作区 policy epoch，不再使用固定常量；旧 Grant 在 `consume_grant_use` 阶段返回 `PolicyEpochStale`。
  - Host 签发 Grant 时从持久化状态读取当前 epoch，写入 Grant 并继续由可信审批渠道约束。
- **Host / CLI**
  - [api.rs](../contracts/autov-contracts/src/api.rs) 新增 `GetPolicyEpoch` 与受控 `AdvancePolicyEpoch { expected_epoch }`，响应 `PolicyEpoch(u64)`。
  - [service.rs](../apps/autov-app/src/service.rs) 接入查询与推进；`AdvancePolicyEpoch` 加入可信审批 mutation 集合。
  - [autov.rs](../apps/autov-app/src/bin/autov.rs) 新增 `autov policy epoch`。
  - [autov-approve.rs](../apps/autov-app/src/bin/autov-approve.rs) 新增 `advance-epoch --expected <current-epoch>`，交互确认后推进。
- **既有 Policy 证据**
  - 可信审批渠道、计划绑定 Grant、撤销、预算 `reserved/committed/released/unknown` 和 Agent/MCP/Skill/Knowledge/Template 来源拒绝继续由 [可信审批通道证据](S1-2026-12-16-trusted-approval-channel.md) 与 policy 契约测试覆盖。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**184 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- 新增 HostService 集成测试（[approval_channel_contract.rs](../apps/autov-app/tests/approval_channel_contract.rs)）：
  - 初始 policy epoch 为 1；
  - 未可信客户端推进 epoch 返回 `AuthorizationRequired`；
  - 可信渠道推进 1 → 2，签发 Grant 记录 epoch 2；
  - 再次推进 2 → 3 后，旧 Grant 启动 Job 返回 `PolicyEpochStale`；
  - 使用过期 expected epoch 再次推进返回 `PolicyEpochStale`；查询当前 epoch 为 3。
- 既有测试：
  - [policy_contract.rs](../apps/autov-app/tests/policy_contract.rs) 覆盖可信来源、预算账本、撤销、过期与并发消费；
  - [approval_channel_contract.rs](../apps/autov-app/tests/approval_channel_contract.rs) 覆盖可信渠道隔离、计划绑定 Grant、撤销后 Job 拒绝启动和 CLI 非交互失败；
  - [schema.rs](../storage/autov-infra/src/schema.rs) 测试覆盖 v9 迁移表。
- 其他检查：
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 462 links / 0 broken；`git diff --check` 通过。
- 证据状态：policy epoch 测试不依赖公网；两个 ignored 公网源测试保持手动 opt-in。

## 边界与未闭合项

- Policy epoch 当前为本地工作区状态，推进是显式可信操作，不存在自动按时间或配置变化推进的后台任务。
- 已启动的 Job 不会被强制取消；旧 epoch 只阻止新 Job 启动，预算预留记录和已有 Job 历史保留，符合“撤销/epoch 只阻止未来副作用”的边界。
- AgentRun 绑定的 Grant、预授权档位 UI、授权查询列表等增强仍未实现；本次完成的是任务 7.4 现有验收范围所需的动态 epoch、可信通道、签发/校验/消费/撤销与预算账本闭环。
- 4.3（PPTX/PDF）、5.x 创作、6.x 媒体/编译器、7.3/7.5–7.9 剩余项、8.x 桌面/MCP 与 12.x 发布验收仍未完成。
