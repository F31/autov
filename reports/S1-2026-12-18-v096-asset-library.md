# V0.9.6 任务 14.7：素材库、项目引用与跨项目访问范围

> 日期：2026-12-18（UTC+08:00）
> 任务：`build-base-v092` 14.7 素材库、项目引用与跨项目权限；同时为 14.6 补齐 `attach_asset` 的 Core/Host/CLI 映射。
> 结论：新增按 asset_id/不可变内容哈希寻址的项目资产引用、工作区/项目访问范围、幂等 attach/detach、撤权与生产/编辑写路径校验；项目复制、命名版本恢复与项目备份恢复保持独立引用。完整测试 **369 passed / 0 failed / 2 ignored**；V096-T04 仅完成契约级验证，真实桌面、UI 权限日志与发布验收未运行。

## 实现

### 素材库与访问范围

- 新合同模块 `contracts/autov-contracts/src/content_library.rs`：
  - `AssetAccessScope { Workspace, Project }`：工作区资产可供同工作区项目引用；项目私有资产只允许其 owner project 引用；
  - `AssetAccess`：按 asset_id 保存访问范围与 owner project；
  - `AssetReferencePurpose { Editing, Production }`；
  - `SearchAssetLibraryRequest` / `AssetLibraryEntry`：返回授权资产及当前是否可用；
  - `AttachAssetRequest` / `AttachAssetResult`、`DetachAssetRequest` / `DetachAssetResult`、`ListProjectAssetsRequest` / `ProjectAssetEntry`、`SetAssetAccessScopeRequest`、`RevokeAssetAccessRequest`；
  - `ProjectAssetReference` 绑定 reference_id、workspace、project、asset_id、不可变 content_hash、用途、访问范围快照、attach 者与时间。
- 新核心模块 `components/autov-core/src/content_library.rs`：
  - `search_asset_library` 按项目可见范围过滤；可按 asset_id、内容哈希前缀、显示名检索；默认排除不可用资产，`include_unavailable` 可列出范围内受影响资产；
  - `set_asset_access_scope` 验证 asset 存在、owner project 同工作区且可写；`None` 表示工作区范围；
  - `attach_asset` 验证项目存在/可写/同工作区、asset 版本哈希一致、来源 `Access` 与 `Use` 许可、访问范围允许目标项目；请求键按 workspace/project/actor/request_key 幂等并保存完整回执，复用请求键但参数不同返回 `IdempotencyConflict`；同 asset/版本/用途只建立一条引用；
  - `detach_asset` 只删除指定项目的一条引用，不删除 Asset、Representation 或 Blob，其他项目引用保持不变；
  - `list_project_assets` 返回项目引用与当前可用性，撤权后保留受影响引用供调用方提示位置；
  - `revoke_asset_access` 将资产 `status`、`access_right`、`use_right` 置为 `Rejected`；历史 Revision 不被改写。
- 服务层接入：新增 `content_asset_access`（访问范围）、`content_asset_references`（项目引用）、`content_asset_reference_requests`（引用幂等回执）；Schema 升至 **v21**（39 张表），v15→v21 离线迁移同步建表。
- `ContentRepository` 新增资产更新、访问范围读写、项目引用存取、引用请求回执方法；约束注册表把三张新表归属 ContentRepository。

### 引用校验接入写路径

- 新资产引用/撤权阻塞：
  - `apply_commands` 与 `adopt_prepared_artifacts` 校验应用后 Composition 中所有资产引用；
  - `save_draft` 校验草稿 asset_refs；
  - `preview_change`/`adopt_proposal` 校验候选应用后的资产引用；
  - `create_production_plan` 校验渲染 Composition 的资产引用；
  - 新增 `attach_asset` 严格校验 Access/Use 许可；`fork_project`、`restore_named_version` 与项目备份恢复在复制引用时重新检查访问范围。
- 为保留旧测试/历史数据兼容性，既有编辑/生产路径对**没有访问范围且没有显式撤权**的旧资产仍按保守默认允许；显式撤权（`Rejected`）或显式私有范围越权始终阻止。新 `attach_asset` 始终要求来源许可已授予。此边界是当前 Base 的保守迁移策略，后续若收紧旧资产默认需同步迁移与全部 fixture。
- 撤权阻止新的草稿、候选、命令、attach 与生产计划，但不改写历史 Revision；已交付记录只读保留。

### 项目复制、版本恢复与备份

- 项目复制与命名版本恢复：`copy_revision_asset_references` 按目标 Revision 的资产引用，在目标项目建立新的独立 reference_id；仅复制来源项目存在的引用。来源项目的私有资产若不在目标项目访问范围，复制/恢复返回 `AuthorizationRequired`（`asset_scope_not_inherited`），不继承权限。
- 项目备份：合同新增可选的 `asset_references`（`skip_serializing_if = "Vec::is_empty"` 以保持空引用备份的 manifest 兼容性）；备份收集项目全部引用，恢复时重新校验资产版本、当前访问范围与 Access/Use 许可，并为新项目重建独立引用；恢复结果增加 `asset_references`。
- 备份恢复仍不复制授权、Job、审批、交付；恢复结果包含新项目引用。

### Host API 与 CLI

- `HOST_PROTOCOL_VERSION` 升至 **7**（新增素材库/项目引用请求与响应；协议 6 握手被拒绝）。
- 新 Host 请求/响应：`search_asset_library`、`attach_asset`、`detach_asset`、`list_project_assets`、`set_asset_access_scope`、`revoke_asset_access`。
- CLI 扩展：`asset search|attach|detach|project|scope|revoke`，沿用 JSON 输出与结构化错误退出码。
- 14.6 仍保持未完成：`list_checks`/`recheck`（依赖 15.1）、公开 MCP 私有对象隔离（当前无公开 MCP 工具面）与 Tauri 工作台映射（15.3）尚未实现。

## 测试

- 新增 `content_library_contract` 三个测试：
  1. `asset_library_scope_attach_idempotency_and_revocation`：同名异内容按 asset_id/content_hash 区分、asset_id/哈希检索、工作区与项目范围过滤、私有资产越权拒绝、错误哈希/重复请求键/幂等回执、两种用途独立引用、list/detach、其他项目引用与 GC 根保留、项目复制拒绝继承私有资产权限、撤权后引用不可用且 attach/draft 被拒；
  2. `revocation_blocks_new_revision_and_production_but_keeps_history`：撤权后历史 Revision 可读，新的命令与生产计划返回资产访问撤销错误；
  3. `project_copy_version_restore_and_backup_keep_independent_references`：fork、命名版本恢复、项目备份恢复各自产生目标项目的独立引用；删除源项目引用后副本仍保留。
- 合同测试新增 `asset_library_requests_round_trip`，覆盖新请求/响应 JSON 往返。
- 既有 offline migration rollback 测试同步新表的回滚断言；Schema 自测更新为 39 张表。

## 验证

| 检查 | 结果 |
|---|---|
| workspace 6 包分别运行测试 | **369 passed / 0 failed / 2 ignored**（kernel 首次链接 LNK1104，重试一次通过；infra schema 自测计数在首次运行后已修正并重跑通过） |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | 通过 |
| `cargo check --locked --workspace --all-targets` | 通过 |
| 架构依赖/边界/约束检查 | 通过；39 schema tables / 10 repositories / 7 version surfaces |
| Rust 质量审计 | 通过；109 production Rust files / 3 unsafe files registered |
| 安全扫描/供应链 | 通过；533 text files / 109 production Rust files；supply-chain 129 packages；`cargo audit --deny warnings` 通过 |
| OpenSpec strict validation | **8 passed / 0 failed** |
| 现存 Markdown 链接 | **1030 links / 0 broken**（仅检查现存文件；native `check-docs` 因用户已删除但仍在索引中的旧设计文档失败） |
| Base 任务/验收 | Base **60/124**；Requirement 103 / Scenario 233；V096-T04 仅契约级验证，完整验收未运行 |

## 未完成与边界

- 没有按 actor 的项目成员/角色 ACL；项目范围以 workspace + 项目可写状态 + asset 显式访问范围为准。跨项目权限的协作授权/共享仍是后续能力。
- 没有新增 UI、MCP 工具面或 Tauri command；Host/CLI 是当前唯一映射。
- 素材库没有分页游标、标签/版本历史列表；当前以 asset_id 与内容哈希（不可变版本）寻址。
- 旧资产缺省访问范围视为 workspace；显式撤权后才拒绝旧路径。新增资产引用严格校验来源许可。
- 项目备份里的私有资产引用恢复会被拒绝；跨项目便携备份需显式重新授权，不会静默继承。
- 未新增 outbox/领域事件；沿用既有部分写路径限制。
- V096-T04 只完成契约级验证；真实桌面、引用图/GC/权限日志与完整发布验收未运行。
- 用户新增设计文档仍未跟踪，旧设计文档删除未提交；仓库原生 `check-docs` 仍受此工作区状态影响。
