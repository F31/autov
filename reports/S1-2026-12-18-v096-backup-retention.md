# V0.9.6 任务 14.5：项目复制/备份、命名版本与 GC 保留根

> 日期：2026-12-18（UTC+08:00）
> 任务：`build-base-v092` 14.5 实现 NamedVersion、项目复制/备份与保留根，覆盖 V096-T03/T04 的备份恢复、命名版本副本、共享引用删除与 GC 根集测试。
> 结论：命名版本与单 Revision 复制沿用 14.2 已有多 Revision/命名版本来源校验；新增项目级逻辑备份与恢复、完整历史/命名版本/选定草稿绑定、引用哈希校验与来源关系，并扩展 GC 根集到草稿、待处理提案和交付记录。测试 **362 passed / 0 failed / 2 ignored**；V096-T03/T04 的真实桌面与发布验收尚未运行。

## 实现

### NamedVersion 与项目复制

- 复用已有 `name_revision`、`list_named_versions`、`fork_project`、`restore_named_version`：
  - 命名版本只保存不可变 `revision_id`；
  - 项目复制与命名版本恢复创建新项目和初始 Revision，原项目不变，记录来源项目/Revision；
  - 不复制来源未采用草稿、Plan、Job、审批、验收或交付；恢复为新项目始终为 active（既有行为）。
- 任务 14.2 已覆盖命名版本副本与来源关系；本任务新增项目级备份恢复的来源关系 `ProjectOriginKind::Backup`。

### 项目级逻辑备份

- 新合同模块 `contracts/autov-contracts/src/project_backup.rs`：
  - `ProjectBackup` 绑定格式版本、源项目/工作区、源 head Revision、项目名/Goal/状态、`recycled_from_state`、metadata/aggregate 版本、时间戳、完整 Revision 历史、NamedVersion、选定草稿、必需 AssetRef/ArtifactRef、必需内容哈希与 manifest hash；
  - `BackupRevision` 保存源 Revision ID、编号、父编号、Composition、已采用 Artifact、命令摘要/幂等键、时间与作者；
  - `BackupNamedVersion` 保存标签、目标 Revision 编号、创建者、时间与源版本 ID；
  - `BackupDraft` 保存源草稿 ID、作者、类别、目标、base Revision 编号、序号、schema 版本、载荷、资产引用与时间；
  - `ProjectBackup::validate` 校验格式版本、manifest hash、Revision 连续链/head、NamedVersion 与草稿引用、草稿载荷安全、引用哈希集合一致性。
- 新核心模块 `components/autov-core/src/backup.rs`：
  - `create_project_backup`：按项目当前 head 的完整历史构建备份；只包含显式选择的草稿，且要求所选草稿属于请求作者和项目；收集所有 Revision Composition、已采用 Artifact 与选中草稿的 AssetRef/ArtifactRef；验证 Asset/Artifact 存在且哈希一致，并验证必需内容 Blob 在受管 BlobStore 中可校验。
  - 备份构建在事务内完成，manifest hash 封口后自检；缺失资产、缺失 Artifact 或缺失/损坏 Blob 会阻止备份，不产生静默不完整备份。
  - `restore_project_backup`：先重算备份引用的必需内容/manifest，再验证当前工作区的 Asset/Artifact/Blob；创建新项目、重建全部 Revision（新 ID、保留编号/父链/内容/采用记录/来源历史）、重建 NamedVersion（新 ID、标签与 Revision 映射）和选定草稿（新 ID、保留目标/序号/载荷/作者）；
  - 新项目保留源项目状态、`recycled_from_state`、metadata/aggregate 版本与项目时间戳，可选择覆盖新项目 ID/名称；
  - 恢复写入 `ProjectOriginKind::Backup` 来源关系（源项目、源 head Revision）；
  - 恢复只写项目、Revision、NamedVersion、草稿、内容使用索引与来源表；不复制授权、Plan、Job、审批、费用、验收、交付或未选择草稿。
- 项目备份是**逻辑备份**：它绑定并校验当前工作区受管内容，不重复嵌入 Blob 字节；需要跨工作区/便携媒体字节归档时仍使用任务 7.8 的 workspace backup/restore（一致 SQLite 快照 + 受管 Blob 清单）。

### GC 保留根

- 新增核心 `components/autov-core/src/content_refs.rs`，统一收集：
  - Composition 中的图像层、轨道素材、组件 data/slot/manual-override 资产引用；
  - `CompositionCommand` 中 `AddLayer`/`SetLayerAsset`/组件 data/slot/override 可引入的资产引用。
- `retention.rs` 根集新增：
  - 所有活动草稿的资产引用，保护其 Asset 的 Original 与全部 Representation（包含 Proxy）；
  - 所有 `pending` 候选命令中的资产引用，保护对应 Asset 的全部 Representation；
  - `AcceptanceReport.required_outputs.artifacts`、`AcceptanceReport.evidence_refs` 与 `ExportReceipt.content_hash`；
  - 保留的历史 Revision 继续作为根，明确覆盖 NamedVersion 引用版本与 archived/recycled 项目历史；
  - 组合中的 Component manual override 资产引用也进入根集。
- 草稿被移除或候选被取消/取代后，若其引用的 Asset Representation 没有其他根，Proxy 等 Representation 可重新进入候选；测试验证了根集变化。
- 既有活动 Job、未过期 Plan、历史 Revision、用户锁/交付保留根与 GC 预览哈希执行门禁保持。

### Schema 与迁移

- Schema 升至 **v20**，当前仍为 36 张表（无新增表）：
  - `project_origins.source_kind` 扩展允许 `backup`；
  - 迁移 v15→v20 的离线入口同步创建新的 `project_origins` 约束。
- `ProjectBackup` 与 GC 根集扩展不新增 SQLite 表；离线入口继续要求 v15 输入、先备份、拒绝活动任务/未知远端、单事务升级与失败回滚。

## 验证

| 检查 | 结果 |
|---|---|
| workspace 6 包分别运行测试 | **362 passed / 0 failed / 2 ignored** |
| 新增 `project_backup_contract` | 1 passed |
| 新增 GC 根集测试 | 2 passed（位于 `retention_contract`） |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | 通过 |
| `cargo check --locked --workspace --all-targets` | 通过 |
| 架构依赖/边界/约束检查 | 通过；36 schema tables / 10 repositories / 7 version surfaces |
| Rust 质量审计 | 通过；105 production Rust files / 3 unsafe files registered |
| 安全扫描/供应链 | 通过；525 text files / 105 production Rust files；supply-chain 129 packages；`cargo audit --deny warnings` 通过 |
| OpenSpec strict validation | **8 passed / 0 failed** |
| 现存 Markdown 链接 | **1019 links / 0 broken**（仅检查现存文件；native `check-docs` 因用户已删除但仍在索引中的旧设计文档失败） |
| Base 任务/验收 | Base **59/124**，总任务 **59/218**；Requirement 103 / Scenario 232；V096-T03/T04 仅契约级验证，完整验收未运行 |

新增测试覆盖：

1. 项目备份恢复：状态、完整历史、NamedVersion、选定草稿、Asset/Artifact 引用与哈希、源项目不变、新 ID 映射、`ProjectOriginKind::Backup`；
2. 篡改 manifest 后恢复被拒绝，缺失受管 Blob 后恢复返回 `BlobCorrupt`，不产生新项目；
3. 来源项目授权 grant 在恢复后不新增复制；
4. 活动草稿和 pending 候选引用保护 Asset 全部 Representation，释放后 Proxy 重新成为 GC 候选；
5. 交付 AcceptanceReport 输出/证据与 ExportReceipt 引用的 Artifact 进入 GC 根集，阻止删除候选。

## 未完成与边界

- 未新增 R4 Host API/CLI 对项目备份的映射；当前 `create_project_backup`/`restore_project_backup` 为 Core 用例，协议映射与文件打包归任务 14.6。
- 项目备份为工作区内的逻辑快照，不嵌入 Blob 字节；恢复要求源项目/head 仍在同一工作区、引用内容与 Blob 仍存在。跨工作区/磁盘字节备份继续依赖 workspace backup，项目备份尚未生成独立可移植文件。
- 项目备份包含全部 Revision 历史，不提供历史子集选择；未选择草稿不备份；个人恢复位置、候选/采用记录与交付记录不进入项目备份。
- 恢复保留源状态、metadata/aggregate 版本与时间戳；恢复草稿保留原作者和新 ID，不重建草稿请求幂等记录。
- GC 只把 `pending` 候选作为根；`dismissed`/`superseded` 候选的命令引用不继续保留，符合取消/取代后可回收的场景；草稿本身仍是根直到移除。
- 新增 `ProjectOriginKind::Backup` 使当前基线 Schema 版本升至 v20；v16–v19 开发库仍不在 v15→current 离线入口的自动范围内，只按当前基线重建/拒绝。
- 未新增 outbox/领域事件；沿用现有部分写路径尚未产生 outbox 的既有限制。
- 真实桌面 UI、磁盘字节备份与 V096-T03/T04 完整发布验收未运行。
- 用户新增设计文档仍未跟踪，旧设计文档删除未提交；仓库原生 `check-docs` 仍受该工作区状态影响。
