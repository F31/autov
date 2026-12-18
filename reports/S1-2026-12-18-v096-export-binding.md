# V0.9.6 任务 15.2：导出版本绑定与未采用内容隔离

> 日期：2026-12-18（UTC+08:00）
> 任务：`build-base-v092` 15.2
> 结论：新增导出前准备与版本确认用例，刷新持久 head 和请求 actor 的个人草稿，存在草稿时要求显式确认“继续导出已采用版”，head 前进时要求重新选择；空项目拒绝确认；准备/确认不登记验收或导出记录。生产 Plan 继续只使用固定 Revision 的已采用内容，草稿变化不改变 canonical plan hash。完整测试 **377 passed / 0 failed / 2 ignored**；V096-T08 的契约级验证通过，真实成片对照与完整发布验收未运行。

## 实现

### 合同

新合同模块 `contracts/autov-contracts/src/export_binding.rs`：

- `PrepareExportRequest` 与 `PreparedExport`：返回当前持久 head（ID/序号）、场景数、时长（毫秒）、请求 actor 的个人草稿数、草稿摘要（draft_id/kind/target/draft_seq/base_revision_id/updated_at_ms/stale）、是否需要草稿确认与 empty 标记；
- `ConfirmExportRequest`：显式选择 `revision_id`、`expected_head_revision_id`、`continue_with_drafts`；
- `ExportBinding`：绑定 revision_id/序号、确认时 head、被忽略草稿的 draft_id 列表、是否确认过草稿与确认时间；绑定只是确认回执，不改变 Revision、草稿或交付事实。

### 核心用例

新核心模块 `components/autov-core/src/export_binding.rs`：

- `prepare_export`：在同一 Unit of Work 中读取项目、持久 head 与 actor 的草稿清单；草稿基准落后 head 时标 stale；不使用 EditorContext 或内存输入；
- `confirm_export`：
  - 校验工作区、项目、Revision 归属与 Composition 自身有效性；
  - 若项目 head 已从用户看到的 expected head 前进，则对“选中旧 head”或“选择未见的新版本”返回 `RevisionConflict`（reason=`export_head_changed`）要求重选；明确选择更早的历史版本仍按原版确认，不静默漂移到最新 head；
  - 无场景或无有效时长时返回 `ValidationFailed`（reason=`empty_project`），禁止生成空白任务；
  - 当 actor 有未采用草稿且未传 `continue_with_drafts=true` 时返回 `ValidationFailed`（reason=`unadopted_drafts`、draft_count、revision_id）；
  - 确认后返回只读 `ExportBinding`，记录被忽略的草稿 ID；不删除、不采用、不改写草稿；
  - 准备与确认均不写 AcceptanceReport、ExportReceipt、Job、Plan 或 Revision。
- 当前 Base Host 的明确提交命令均为同步写事务，命令返回时已提交；`prepare_export` 在单事务读取持久 head 与草稿即为当前可用的“等待在途提交”边界，没有异步在途采用队列可绕过该读取。
- Plan 身份隔离沿用固定 Revision 的 Compiler：`CreateProductionPlanRequest.revision_id` 显式传入绑定的 revision；Plan 不读取草稿、EditorContext、检查列表或估算；草稿内容变化不改变 canonical plan hash。新 Revision 不继承旧验收报告由既有 `acceptance_report_contract` 测试覆盖。

### Host API / CLI

- `HOST_PROTOCOL_VERSION` 升至 **9**；新增 `PrepareExport`、`ConfirmExport` 请求与 `ExportPrepared`、`ExportBound` 响应；
- CLI 新增 `export prepare --project <id> [--actor <actor>]` 与 `export confirm --project <id> --revision <revision-id> --expected-head <revision-id> [--continue-with-drafts] [--actor <actor>]`；沿用结构化 JSON 输出与错误详情。

## 测试

新增 `apps/autov-app/tests/export_binding_contract.rs` 三个测试：

1. `export_prepare_and_confirm_bind_version_and_keep_drafts`：准备返回 head/场景数/时长；保存草稿后草稿计数与确认要求变化；不确认继续时返回 `unadopted_drafts`；确认后绑定 revision 与 head、列出被忽略草稿、草稿仍存在、未产生验收或导出记录；
2. `export_head_change_requires_reselection_and_empty_project_is_blocked`：空项目准备标 empty，确认返回 `empty_project`；head 从 r2 前进到 r3 后，选择 r2 或未见过的 r3 都返回 `export_head_changed`；明确选择历史 r2 并以当前 r3 为 expected head 时按原版确认成功；
3. `production_plan_identity_uses_fixed_revision_not_draft_content`：保存/修改草稿前后，对同一固定 revision 编译的生产 Plan 具有相同 canonical plan hash 与 plan_id；PlanBody::Production 的 revision 固定；新 Revision 不改变旧确认绑定。

合同测试新增 `export_binding_requests_round_trip`，覆盖新请求/响应 JSON 往返。

## 验证

| 检查 | 结果 |
|---|---|
| workspace 6 包分别运行测试 | **377 passed / 0 failed / 2 ignored**（kernel 首次链接 LNK1104，重试一次通过） |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | 通过 |
| `cargo check --locked --workspace --all-targets` | 通过 |
| 架构依赖/边界/约束检查 | 通过；39 schema tables / 10 repositories / 7 version surfaces |
| Rust 质量审计 | 通过；113 production Rust files / 3 unsafe files registered / allow exceptions reviewed |
| 安全扫描/供应链 | 通过；540 text files / 113 production Rust files；supply-chain 129 packages；`cargo audit --deny warnings` 通过 |
| OpenSpec strict validation | **8 passed / 0 failed** |
| 现存 Markdown 链接 | **1041 links / 0 broken**（仅检查现存文件；native `check-docs` 因用户已删除但仍在索引中的旧设计文档失败） |
| Base 任务/验收 | Base **61/124**；Requirement 103 / Scenario 233；V096-T08 契约级通过，真实成片对照未运行 |

## 未完成与边界

- 没有新的 UI 导出对话框；“查看草稿”“继续导出已采用版”“取消”由调用方基于 `PreparedExport` 的草稿摘要与确认参数驱动，Tauri 工作台仍在 15.3。
- `confirm_export` 返回绑定回执但不持久化该回执；它是一个确认屏障，不篡改 Plan/Job 的权威输入。`CreateProductionPlanRequest.revision_id` 仍需由调用方显式传入绑定的 revision；旧的无绑定入口保留以兼容已有契约。
- 草稿摘要只针对请求 actor 的个人草稿；其他 actor 的私有草稿不暴露。
- 没有真实渲染成片对照、导出文件与 V096-T08 桌面验收；仅完成契约/集成级测试。
- 项目备份/恢复与素材访问权限沿用 14.7 的独立引用与边界；未新增 schema 表或领域事件。
- 用户新增设计文档仍未跟踪，旧设计文档删除未提交；仓库原生 `check-docs` 仍受此工作区状态影响。
