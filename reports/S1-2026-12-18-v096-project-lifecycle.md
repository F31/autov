# V0.9.6 任务 14.2：项目生命周期、命名版本与离线迁移

> 日期：2026-12-18（UTC+08:00）
> 任务：`build-base-v092` 14.2 项目元数据、状态与生命周期；验证 V096-T03 的副本/归档/恢复/迁移行为，非法状态转换与越权拒绝。
> 结论：已实现 active/archived/recycled 项目状态、独立 `metadata_version`、项目改名/状态 CAS、NamedVersion 与 ProjectOrigin、fork/命名版本恢复、归档只读与新增生产门禁、回收站活动任务/未知远端阻断、恢复引用校验，以及 v15→当前基线的离线备份迁移。完整测试 **346 passed / 0 failed / 2 ignored**；V096-T03 的完整发布验收与后续草稿/候选/R4 工作台仍待实现。

## 实现

### 项目状态与元数据并发

- `ProjectState { Active, Archived, Recycled }` 与 `Project` 字段：`state`、`metadata_version`、`recycled_from_state`。
- `metadata_version` 独立于 Revision 的 `aggregate_version`：
  - 改名、归档、移入回收站、恢复使用 `expected_metadata_version` CAS；
  - 命令/采用/新生产不推进 metadata_version，元数据操作不推进 aggregate_version；
  - 过期期望返回 `project_metadata_conflict`。
- 新错误码：`project_read_only`、`project_busy`、`project_metadata_conflict`。
- 状态转换规则：
  - Active ↔ Archived；
  - Active/Archived → Recycled（记录原状态）；
  - Recycled → Active；
  - Recycled → Archived 在恢复前拒绝，必须恢复到 Active 或继续使用原状态流程。

### 只读与回收站门禁

- 归档/回收站项目拒绝新的 `apply_commands`、`adopt_prepared_artifacts`、`create_production_plan`、`start_production`/`start_preparation` 新 Job、命名版本创建与项目改名；幂等重放只返回原结果。
- 归档不取消或改写已经存在的 Job；归档前启动的 Job 保持原状态。
- 移入回收站前检查：
  - 项目 Plan 范围内是否存在非终态 Job；
  - 项目 Job 是否存在 `unknown` 远端操作；
  - 任一存在则返回 `project_busy`，不取消 Job、不释放预算、不改变项目。
- 恢复（Recycled→Active）重新校验：
  - head Revision 存在且属于项目；
  - 组件 Pack 与实例状态有效；
  - 图像/组件 Slot/DataRef 引用的资产存在且哈希匹配，Dataset 引用仍为 DatasetAsset；
  - 缺失时保持归档/回收站状态并结构化拒绝。
- 项目复制/命名版本恢复不复制 Plan、Job、Grant/审批、验收或交付记录；复制主体为项目、初始 Revision、来源关系和新的内容使用记录。

### 命名版本与来源关系

- 新表 `project_named_versions`：`version_id`、`project_id`、`revision_id`、`label`、`created_by`、`created_at_ms`。
- 新表 `project_origins`：`project_id`、`source_project_id`、`source_revision_id`、`source_kind`、`source_named_version_id`、`created_at_ms`。
- 新用例：
  - `rename_project`；
  - `set_project_state`；
  - `name_revision`；
  - `fork_project`（指定来源 Revision 或 head，默认名称可覆盖）；
  - `restore_named_version`（始终创建新项目，原项目和旧 Revision 不变）；
  - `get_project_origin`、`get_named_version`、`list_named_versions`。
- 复制与恢复使用新的 ProjectId、新的初始 Revision（revision_number=1），原样复制固定 Revision 的已采用 Composition 与 adopted artifacts，来源关系写入 `project_origins`；新项目从 Active、metadata_version=1 开始。
- 跨工作区的 fork/restore 被 `WorkspaceMismatch` 拒绝；来源 Revision/命名版本不属于指定项目时拒绝。

### SQLite Schema v16 与离线迁移

- `SCHEMA_VERSION` 从 15 提升到 16；当前基线共 31 张表（`schema_migrations` + 30 张业务表），新增 `project_named_versions`、`project_origins`、项目状态/元数据列及状态查询索引。
- 不恢复运行时逐版本迁移链；当前运行时仍只接受当前基线版本。
- 新增显式离线入口 `migrate_v15_offline(database_path, backup_path)`：
  - 只接受 schema 15；
  - 先使用 SQLite `VACUUM INTO` 创建可读备份；
  - 有非终态 Job 或 unknown 远端操作时拒绝；
  - 在同一立即事务中 ALTER/CREATE 并记录 v16；失败回滚；
  - 测试覆盖成功保留项目数据、备份可读和失败回滚保留备份。
- `Host API` 协议版本从 4 提升到 5，因为 Project 响应新增状态/元数据字段；R4 端点映射仍归任务 14.6。

## 验证

| 检查 | 结果 |
|---|---|
| `cargo test`（6 个 workspace 包分别执行，含新增生命周期/离线迁移测试） | **346 passed / 0 failed / 2 ignored** |
| 新增 `project_lifecycle_contract` | 4 passed |
| 新增 `offline_migration` | 2 passed |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | 通过 |
| `cargo check --locked --workspace --all-targets` | 通过 |
| 架构依赖/边界/约束检查（含 self-test） | 通过；31 schema tables / 10 repositories / 7 version surfaces |
| Rust 质量审计（含 self-test） | 通过；96 production Rust files |
| 安全扫描与供应链检查 | 通过；509 text files / 96 production Rust files；129 packages |
| OpenSpec `validate --all --strict` | 8/8 passed |
| 现存 Markdown 链接（忽略索引中已删除的旧设计文档） | 1004 links / 0 broken |
| OpenSpec 任务勾选 | Base 56/124，总任务 56/218；Requirement 103 / Scenario 227 |

说明：Windows 上单次 workspace 全量 `cargo test` 多次在链接临时测试 exe 时出现 `LNK1104` 输出锁；按 6 个包分别执行全部通过，随后逐包复验无测试失败。该现象属于构建输出锁，不是测试失败。

## 未完成与边界

- 未实现 EditingDraft/CreationProposal（任务 14.3/14.4）；因此回收站忙碌检查尚不包含活动草稿，R4 草稿恢复路径不可用。
- 未实现 Host API 的 `name_revision`/`fork_project`/`set_project_state` 等 R4 端点映射（任务 14.6）；当前只提升协议版本以承载 Project 响应字段。
- 恢复校验了 head Revision、Pack 与资产引用，但没有读取 Blob 文件、外部媒体权限或完整用户 ACL；这些属于后续真实桌面/备份恢复任务。
- 离线迁移只覆盖 v15→v16 的数据库 Schema 变化，先创建数据库备份；Blob 原样保留，完整 workspace 备份/恢复与更旧数据迁移仍由备份和后续发布任务覆盖。
- 未运行 V096-T03 的完整发布验收记录（真实桌面、完整草稿/候选/交付链路和正式证据归档）；当前只完成生命周期与迁移的契约级实现和测试。
- `list_projects` 目前返回所有状态并带 state 字段，R4 “我的项目”过滤/回收站入口仍由工作台任务实现。
- 新设计文档仍为用户工作区未跟踪文件，旧设计文档删除未提交，仓库原生 `check-docs` 仍受该工作区状态影响。
