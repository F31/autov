# S1 证据：类型化 start_preparation / start_production 启动入口

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 7.5 的独立 `start_preparation` / `start_production` 入口，以及共享启动事务中的 Plan 类型校验、幂等、授权、预算、Job、Outbox 与故障回滚。  
> 结论：两个启动入口已作为独立应用/Host/CLI 入口暴露，并共享同一 SQLite 单事务启动路径。入口会先校验 Plan body 与目标 JobKind；不匹配时不创建 Job、outbox 或预算预留。匹配时 Job kind 固定为 Preparation/Production，重复请求返回原 Job，不重复消费 Grant。任务 7.5 已按现有验收项勾选。

## 实现

- **核心启动入口**
  - [plan.rs](../components/autov-core/src/plan.rs) 将原 `start_job` 重构为共享 `start_job_inner`，并新增：
    - `plan::start_preparation`
    - `plan::start_production`
  - 两个入口在读取 Plan 后、幂等查询与授权消费之前验证 `PlanBody` 与目标 `JobKind`；错配返回 `ValidationFailed`。
  - 匹配时继续使用原有单事务路径：消耗对应 Grant、预留 budget、插入 Job、写 `job.queued` outbox、维护幂等；共享路径中的任何失败全部回滚。
  - 既有 `start_job` 仍保留为通用入口，使用同一内部实现。
- **Host API 与 CLI**
  - [api.rs](../contracts/autov-contracts/src/api.rs) 新增 `StartPreparation(StartJobRequest)` 与 `StartProduction(StartJobRequest)`。
  - [service.rs](../apps/autov-app/src/service.rs) 接入两个 Host 请求；均先完成 UoW 事务并 drop UoW，再调用 `dispatch_pending_events`，外部启动调用位于提交之后。
  - [autov.rs](../apps/autov-app/src/bin/autov.rs) 新增 `start-preparation` 与 `start-production`；保留通用 `start`。
  - 既有通用 `StartJob`、可信 Grant 签发/撤销、预算账本与 Outbox 去重路径不变。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**185 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- 新增核心集成测试（[start_transaction_contract.rs](../apps/autov-app/tests/start_transaction_contract.rs)）：
  - 为 Preparation plan 调用 `start_preparation` 创建 `JobKind::Preparation`，重复调用返回原 Job；
  - 用 Preparation plan 调用 `start_production` 返回 `ValidationFailed`；
  - 通过真实 Project/Revision + `create_production_plan` 创建 Production plan，`start_production` 创建 `JobKind::Production`；
  - 用 Production plan 调用 `start_preparation` 返回 `ValidationFailed`；
  - 两个成功启动只写两个对应 outbox 事件。
- 既有启动事务测试继续覆盖：
  - 本地 Plan 启动写入 Job 与 outbox；
  - 非本地 Plan 缺少 Grant 拒绝、签发后消费 Grant、预留预算、幂等重放不重复消费；
  - outbox 插入触发器故障时 Grant、预算、Job、outbox 全部回滚。
- 其他检查：
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 471 links / 0 broken；`git diff --check` 通过。
- 证据状态：类型化启动测试使用真实 SQLite/Project/Production plan，不依赖公网；两个 ignored 公网测试保持手动 opt-in。

## 边界与未闭合项

- `start_preparation` / `start_production` 解决的是启动契约与类型边界；音频/模型/文档准备计划的实际编译、执行与采用仍属于 5.x/6.x 及后续文档任务。
- Preparation 集成测试使用构造的合法 PreparationPlan Envelope，不是产品级 Preparation 编译器生成的计划。
- 两个新增 Host 请求与 CLI 共享现有启动事务和错误路径；未新增独立的外部服务调用或网络副作用。
- 当前完成的只是任务 7.5 的启动入口与既有单事务验收；7.3 的 PlanEstimate/RouteDecision/审批快照、7.6–7.9 的剩余 Worker/恢复/能力注册项仍未整体完成。
- 4.3（PPTX/PDF）、5.x 创作、6.x 媒体/编译器、8.x 桌面/MCP 与 12.x 发布验收仍未完成。
