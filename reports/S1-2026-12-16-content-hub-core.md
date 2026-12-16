# S1 证据：Content Hub 核心模型与显式 rebind

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 4.1 的 Content Hub 领域/持久模型、资产读 API、Representation 用途约束、AssetUsage、血缘与显式 rebind。  
> 结论：SourceAsset/MediaAsset（后续增加 DatasetAsset）、Artifact、Representation、AssetUsage、血缘与 RightsRecord 已进入契约和 Schema v5/v6；显式 rebind 不改变旧 Revision，生产计划拒绝仅带 Proxy/Thumbnail 表示的图像输入。任务 4.1 已按现有验证项勾选；后续任务 4.2 已补齐本地导入、ImportSession/ImportReport 与必要预览，任务 4.5 已补齐 CSV/JSON DatasetAsset；后续任务 4.6 与 4.7 分别补齐 Rights/GC 与 KnowledgeEntry；文档导入 4.3 不因此视为完成。

## 实现

- **内容契约**
  - [content.rs](../contracts/autov-contracts/src/content.rs) 新增 `AssetKind`（`source_asset`/`media_asset`）、`RepresentationKind`（Original/Mezzanine/Proxy/Thumbnail/Delivery）、`AssetUsage`、`AssetRelationKind` 与 `AssetRelation`。
  - `Asset` 持有内容哈希、媒体类型、字节数、权利与资产种类；`Representation` 显式关联资产，并可携带可选 Artifact 和表示种类。`production_input_allowed` 只对 Original/Mezzanine 返回真。
  - `AssetUsage` 记录资产/表示在某项目 Revision 中的非破坏性使用；`AssetRelation` 记录 DerivedFrom、ProxyOf、ThumbnailOf、ReboundFrom 血缘，并校验两端资产不同、时间为正。
- **持久模型（Schema v5）**
  - [schema.rs](../storage/autov-infra/src/schema.rs) 新增 `content_representations`、`content_asset_usages`、`content_asset_relations`，并为既有 `content_assets` 增加 `asset_kind` 默认列；迁移保留既有资产为 SourceAsset。
  - [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 提供资产列表、Representation、AssetUsage、AssetRelation 的读写 API；所有资产/表示/关系记录在同一 SQLite Unit of Work 内提交。
  - 新增 v4→v5 迁移测试，验证既有资产行获得 `source_asset` 种类且三张新表存在。
- **公开 API**
  - [api.rs](../contracts/autov-contracts/src/api.rs) 新增 `GetAsset`（返回资产、表示、使用与血缘的 `AssetDetail`）和 `ListAssets`。
  - [service.rs](../apps/autov-app/src/service.rs) 实现 Host 读 API；[autov.rs](../apps/autov-app/src/bin/autov.rs) 增加 `autov asset list|get <asset-id>`。
- **导入与 Explicit Rebind**
  - 直链导入生成的资产种类为 SourceAsset，并在同一成功事务中登记 Original Representation（无 Artifact，内容哈希与资产一致）；失败导入仍不登记 Asset/Representation/ImportReport。
  - [project.rs](../contracts/autov-contracts/src/project.rs) 新增 `set_layer_asset` 命令；[commands.rs](../components/autov-core/src/commands.rs) 对 Image Layer 显式替换资产。
  - [project.rs](../components/autov-core/src/project.rs) 在提交新 Revision 的同一事务中，为图像层登记 AssetUsage；当同一 Scene/Layer 换成不同资产时登记 ReboundFrom 关系。旧 Revision 的 Composition 与旧资产不变。
- **生产用途约束**
  - [plan.rs](../components/autov-core/src/plan.rs) 在生产计划创建前校验图像层资产存在、哈希匹配，并且存在内容哈希匹配的 Original/Mezzanine Representation；仅 Proxy/Thumbnail 或缺失表示会以 `ValidationFailed` 拒绝。
- **RightsRecord**
  - 继续使用既有保守权利模型；本次不提升商用、分发或署名权利。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**152 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- 新增/加强测试：
  - [content_contract.rs](../contracts/autov-contracts/tests/content_contract.rs)：资产种类、Representation 业务约束、AssetUsage/AssetRelation 序列化与约束。
  - [sqlite_storage.rs](../storage/autov-infra/tests/sqlite_storage.rs)：SourceAsset/MediaAsset、Representation、Usage、Relation 往返与列表查询。
  - `schema_v5_preserves_existing_assets_and_adds_content_hub_tables`：v4→v5 迁移。
  - [content_contract.rs](../contracts/autov-contracts/tests/content_contract.rs) 与 [host_api_contract.rs](../contracts/autov-contracts/tests/host_api_contract.rs)：新增 Host API 请求/响应 round-trip。
  - [import_contract.rs](../apps/autov-app/tests/import_contract.rs)：导入后 Host `GetAsset` 返回 Original Representation，`ListAssets` 可查。
  - [project_revision_contract.rs](../apps/autov-app/tests/project_revision_contract.rs)：显式 rebind 保留旧 Revision、登记使用/血缘；Proxy-only 被生产计划拒绝，补入 Original Representation 后计划成功编译。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过。
- CLI 冒烟：手动启动 Workspace Host 后，`autov asset list` 返回结构化空列表。
- OpenSpec `validate --all --strict`：8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 383 links / 0 broken；`git diff --check` 通过。
- `httpbin.org` 的两个 ignored 公网测试在本次会话当前网络重新解析到 `198.18.0.39` 后按 PublicOnly 拒绝；真实公网验收的可复现证据仍是此前退出 VPN/代理时的记录，不将 fake-IP 结果算作新通过。

## 未完成 / 边界

- 本地 ImportSession、类型探测与 Proxy/Thumbnail 生成已由任务 4.2 补齐，见 [本地导入证据](S1-2026-12-16-local-import.md)；CSV/JSON DatasetAsset 由任务 4.5 补齐，见 [数据导入证据](S1-2026-12-16-data-import.md)；RightsRecord 约束与根集 GC 由任务 4.6 补齐，见 [Rights/GC 证据](S1-2026-12-16-rights-gc.md)；文档损失报告仍属于任务 4.3。
- `MediaAsset` 已作为持久化和查询模型存在；直接导入当前登记 SourceAsset，独立的媒体资产派生/采用路径仍由后续媒体任务实现。
- AssetUsage 当前记录图像层使用，AssetRelation 当前由图像层显式 rebind 写入；更广的媒体/模型/数据使用关系仍需后续扩展，GC 根集由任务 4.6 实现。
- Host 资产 API 当前是只读；资产写入仍通过导入和项目命令的受控用例完成。
