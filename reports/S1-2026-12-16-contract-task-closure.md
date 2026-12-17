# S1 证据：SQLite/UoW 与 typed Plan 契约任务收口

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 3.3（SQLite Schema/迁移、Unit of Work 与 Repository 端口）、7.1（typed Plan 与持久化）和 7.2（canonical hash 与默认值排除）。  
> 结论：三项任务的验收项均有生产代码、契约/存储测试与架构依赖检查证据。本轮补充了资源上限拒绝、编译默认值和“工作区 Operation 不创建项目”的回归测试后，勾选 3.3、7.1、7.2。未改变运行时语义。

## 任务 3.3：Schema、迁移、UoW 与类型化仓储

- **实现**
  - [schema.rs](../storage/autov-infra/src/schema.rs) 维护递增 Schema 迁移与版本拒绝；当前 Schema v12。
  - [sqlite mod](../storage/autov-infra/src/sqlite/mod.rs)、[repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 实现共享真实事务的 SQLite Unit of Work 与类型化 Repository。
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 暴露 `UnitOfWork`、`Repositories` 与类型化端口，端口不暴露私有 SQL、连接或 commit。
- **验证**
  - [sqlite_storage.rs](../storage/autov-infra/tests/sqlite_storage.rs)：迁移幂等、未来版本拒绝、提交可见、第二仓储失败/返回错误回滚、Project head CAS、Plan/Job 与 Policy 往返、损坏数据读取拒绝。
  - [project_revision_contract.rs](../apps/autov-app/tests/project_revision_contract.rs)：真实 SQLite 注入失败回滚 Revision/head、并发提交单成功、采用/rebind 原子性。
  - 架构依赖检查：domain/contracts 不依赖 SQLite、Provider SDK、UI；实现所有生产持久化均经 UoW/Repository。

## 任务 7.1：typed Plan 与持久化

- **实现**
  - [plan.rs](../contracts/autov-contracts/src/plan.rs) 的 `PlanEnvelope`、`PlanContract`、`Operation/Preparation/Production` body、Purpose/Scope 与 `ResourceLimits` 校验。
  - [plan.rs](../components/autov-core/src/plan.rs) 的 `create_plan` 与 `validate_plan_scope`：Production 固定 Project/Revision，非法 scope/purpose/body 与资源上限被拒绝；工作区 Operation 不依赖也不创建项目。
  - [compiler.rs](../components/autov-core/src/compiler.rs) 通过 typed compiler 生成并保存不可变 Plan。
- **验证**
  - [compiler_contract.rs](../components/autov-core/tests/compiler_contract.rs)：Production 节点/绑定与显式默认成本、资源、期限及验收规则；Workspace scope/purpose 错配拒绝。
  - [plan_contract.rs](../contracts/autov-contracts/tests/plan_contract.rs)：Preparation typed envelope、scope/purpose/body、资源上限范围拒绝。
  - [start_transaction_contract.rs](../apps/autov-app/tests/start_transaction_contract.rs)：新增 Workspace Operation 持久化后项目列表仍为空。

## 任务 7.2：canonical hash 与身份排除

- **实现**
  - [canonical.rs](../contracts/autov-contracts/src/canonical.rs) 的 canonical JSON、字段排序、数值/集合规则与 SHA-256。
  - [plan.rs](../contracts/autov-contracts/src/plan.rs) 的 Plan 身份排除 `plan_id`、Job、授权凭证、PlanEstimate、ExecutionRecord 与自身 hash；更改成本/目的地/图/期限进入新 hash。
  - 编译器在计算 hash 前把成本、资源、有效期、验收规则与排序解析为明确值。
- **验证**
  - [plan_contract.rs](../contracts/autov-contracts/tests/plan_contract.rs)：C05 固定 hash 向量、相同合同稳定 hash、更改成本/目的地/期限产生新 hash、估算/ExecutionRecord 不改变身份。
  - [compiler_contract.rs](../components/autov-core/tests/compiler_contract.rs)：编译默认成本/资源/有效期/验收规则显式存在；Production body 进入 Plan。
  - 新增资源上限零/超限测试。

## 本轮完整验证

- `cargo test --workspace -- --test-threads=1`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**198 passed, 0 failed, 2 ignored**。
  - 默认并行运行曾因 Worker 计时测试在并发负载下超时；对应测试串行和全量串行复跑通过，时序波动保留在 [Plan 观察证据](S1-2026-12-16-plan-observations.md) 与测试记录中。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过。
- OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过。
- Markdown 链接 558 links / 0 broken；`git diff --check` 通过。

## 边界

- 任务 3.3 的 Schema 包含当前领域表；3.4 的 Blob journal/一致性备份恢复已由 [Blob journal 与备份证据](S1-2026-12-17-blob-journal-backup.md) 补齐。
- 架构静态检查、组件登记 CI、架构约束、Rust 质量与供应链安全门禁已补齐；3.8 的前端门禁仍未完成。
- 7.7 的 Worker 输入句柄与租约过期迟到结果围栏已由 [Worker 输入句柄与迟到结果证据](S1-2026-12-17-worker-input-handles-late-result.md) 补齐；OS ACL/网络沙箱与更严格多 Worker 恢复矩阵仍未完成；7.8 的未知远程对账已由 [远程操作对账证据](S1-2026-12-17-remote-operation-reconciliation.md) 实现；7.9 的 CapabilityRegistry 已由 [CapabilityRegistry 证据](S1-2026-12-16-capability-registry.md) 实现。
- 4.3（PPTX/PDF）与 5.x/6.x/8.x/9.x/10.x/11.2–11.6/12.x 仍未完成。
