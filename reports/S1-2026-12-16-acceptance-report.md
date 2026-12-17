# S1 证据：AcceptanceReport 与审阅/交付状态分离

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 11.1 的 AcceptanceReport、Goal/Revision/Plan/Job 关联、必需产物、技术/政策/损失/警告状态、可信审阅与证据引用。  
> 结论：Job 技术成功现在只把报告推进到 `ready_for_review`，不会自动 accepted；`autov-approve acceptance-review` 是当前唯一审阅入口，普通 Host 请求、非可信渠道和 Agent 文案不能替代可信审阅记录。报告绑定具体 Job/Plan/Revision，Revision 修改后需要新 Job 与新报告。任务 11.1 已按现有验收项勾选。

## 实现

- **领域契约**
  - [delivery.rs](../contracts/autov-contracts/src/delivery.rs) 新增 `AcceptanceReport`、`RequiredOutput`、`ReviewRecord`、`ReviewDecision` 及 `TechnicalStatus` / `PolicyStatus` / `ReviewStatus` / `DeliveryStatus`。
  - 报告记录：
    - `goal`、`project_id`、`revision_id`、`plan_id`、`plan_hash`、`job_id`；
    - 每个终态生产节点的必需产物及实际 `ArtifactRef`；
    - technical、policy、review、delivery 四个状态；
    - 转换损失、警告、内容证据 hash 和审阅记录。
  - `AcceptanceReport::validate` 强制状态一致性：只有技术通过且政策满足的审阅通过报告才能是 accepted；reviewed 报告必须有匹配的 `ReviewRecord`；delivery 状态由技术/政策/审阅状态推导。
- **存储**
  - [schema.rs](../storage/autov-infra/src/schema.rs) 升级到 Schema v10，新增 `delivery_acceptance_reports`，按 job_id 唯一绑定报告。
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 新增 `DeliveryRepository`，加入共享 UoW 的 `Repositories::delivery`。
  - [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 实现 JSON 报告的插入、更新与按 Job 查询；报告仍使用共享事务，不提供私有 SQL 或提交入口。
- **应用用例**
  - [delivery.rs](../components/autov-core/src/delivery.rs) 实现：
    - `create_acceptance_report`：只对终态 Production Job 生成报告；校验 Plan hash、项目/Revision 归属与终态产物；
    - `get_acceptance_report`：按 Job 读取同一份报告；
    - `record_acceptance_review`：可信审阅记录入口，支持 accept/reject 并重算 delivery 状态。
  - 必需产物取 Plan 图的 terminal 节点，并核对最新 attempt 已成功、Artifact 存在、hash/kind/media type 与节点输出合同一致。
  - 技术状态只在 Job 为 succeeded 且全部终态产物满足时为 passed；政策状态按是否需要授权检查预算账本证据；转换损失来自 Production plan，警告包含缺失产物、失败原因与缺失政策证据。
  - 未通过技术或政策证据的接受会被拒绝；已 accepted 的 Revision r1 报告不会迁移到 r2。
- **Host / 可信审阅 / CLI**
  - [api.rs](../contracts/autov-contracts/src/api.rs) 新增 `CreateAcceptanceReport`、`GetAcceptanceReport`、`RecordAcceptanceReview`。
  - [service.rs](../apps/autov-app/src/service.rs) 接入查询/生成；`RecordAcceptanceReview` 加入可信审批 mutation 集合，普通 IPC 和 Agent 路径不能记录审阅。
  - [autov.rs](../apps/autov-app/src/bin/autov.rs) 新增 `autov acceptance get|create <job-id>`。
  - [autov-approve.rs](../apps/autov-app/src/bin/autov-approve.rs) 新增 `acceptance-review --job <job-id> --actor <actor> --decision <accept|reject> [--note <text>]`，交互确认后执行。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**189 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- 新增集成测试（[acceptance_report_contract.rs](../apps/autov-app/tests/acceptance_report_contract.rs)）：
  - 成功的 Production Job 生成报告后为 `technical=passed, policy=not_required, review=pending, delivery=ready_for_review`；普通 Host 审阅请求返回 `AuthorizationRequired`，可信审阅 accept 后才变为 accepted，查询接口返回同一报告；
  - Revision 修改并创建新 Job 后，新报告与原报告有不同的 acceptance/revision 标识，旧报告保持 accepted，未继承到新 Revision；
  - 失败 Job 的报告为 technical failed、delivery blocked，accept 返回 `ValidationFailed`，reject 可记录且保持 blocked；
  - 付费 Production plan 消费 Grant 并预留预算后，报告记录 policy satisfied。
- 既有关联测试继续覆盖 Job/Plan/Revision、Grant/预算、启动事务与 Artifact：
  - [start_transaction_contract.rs](../apps/autov-app/tests/start_transaction_contract.rs)
  - [approval_channel_contract.rs](../apps/autov-app/tests/approval_channel_contract.rs)
  - [project_revision_contract.rs](../apps/autov-app/tests/project_revision_contract.rs)
- Schema 测试覆盖 v10 表创建。
- 其他检查：
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 486 links / 0 broken；`git diff --check` 通过。

## 边界与未闭合项

- 当前 AcceptanceReport 仅支持 Production Plan；Operation/Import/Probe 的非生产验收不在本次范围内。
- 技术检查目前验证 Job 终态、Plan/Revision 归属、terminal 产物及 Artifact hash/kind/media type；Q0/Q1 质量检查、缺字/溢出/遮挡等 IssueRecord 仍未实现（11.2）。
- 报告当前只保存一条当前 ReviewRecord，未实现审阅历史链；再次审阅会更新当前记录。DeliveryProfile/DeliveryRevision 与 PublishKit 仍属 11.3/11.4 后续任务；外部路径导出已由 [外部导出证据](S1-2026-12-16-external-export.md) 实现。
- 没有 Agent Runtime，因此“Agent 声明不能替代报告”通过不提供 Agent 审阅入口、非可信 Host 审阅被拒绝及无可信审阅不自动 accepted 来验证，未验证真实 AgentRun 文本路径。
- 任务 11.1 已勾选；7.6 的 Job 状态机/恢复边界已由 [Job 终态收口证据](S1-2026-12-16-job-terminal-closure.md) 收口并勾选。7.7 的输入句柄与租约过期迟到结果围栏已由 [Worker 输入句柄与迟到结果证据](S1-2026-12-17-worker-input-handles-late-result.md) 补齐；OS ACL/网络沙箱与更严格多 Worker 恢复矩阵仍属后续。
