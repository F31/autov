# S1 证据：最小 KnowledgeEntry 与授权知识登记

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 4.7 的 Base 最小 KnowledgeEntry、受控知识包登记、标签/关键词/直接引用检索、工作区/项目权限过滤、撤销与可重建索引。  
> 结论：本地可通过受控 `autov-approve knowledge-register` 登记已确认访问/使用权利的 JSON knowledge pack；KnowledgeEntry 持久记录来源、版本、定位、权利引用、状态与适用范围。固定中文术语、标签、关键词和直接引用可检索并核对来源定位；项目条目对其它项目不可见且跨项目读取/撤销被拒绝；派生检索索引可重建。任务 4.7 已按现有验证项勾选；后续任务 4.6 已补齐 Rights/GC；4.3 不因此视为完成。

## 实现

- **契约**
  - [content.rs](../contracts/autov-contracts/src/content.rs) 新增 `KnowledgeKind`、`KnowledgeScope`、`KnowledgeStatus`、`KnowledgeApplicability`、`KnowledgeEntry`、`KnowledgePackEntry` 与 `KnowledgePack`。
  - 条目校验来源引用、定位、权利引用、标题/正文、版本、时间戳、适用域与工作区/项目范围一致性；`KnowledgeEntry::search_text()` 生成可重建的派生检索文本。
  - [ids.rs](../contracts/autov-contracts/src/ids.rs) 新增 `KnowledgeEntryId`。
- **持久化**
  - [schema.rs](../storage/autov-infra/src/schema.rs) 升级到 Schema v7，新增 `content_knowledge_entries`；项目范围条目使用 project 外键与范围一致性 CHECK，搜索文本作为派生列保存。
  - [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 实现知识条目的插入、更新、读取、按范围搜索与全量列举；搜索先按项目权限过滤，再排除 revoked/stale，对 query 使用小写 `instr(search_text, ...)`，direct reference 匹配 knowledge_id 或 source_ref。
  - [knowledge.rs](../components/autov-core/src/knowledge.rs) 实现登记、搜索、读取、撤销与索引重建用例；登记在单事务中验证项目归属、重复 ID 与包内容，撤销检查 workspace/project 管理范围，索引重建重算全部派生搜索文本。
- **Host / CLI**
  - [api.rs](../contracts/autov-contracts/src/api.rs) 新增知识登记/检索/读取/撤销/重建索引的 Host 请求与响应。
  - [service.rs](../apps/autov-app/src/service.rs) 的 `RegisterKnowledgePack` 与 `RevokeKnowledgeEntry` 仅接受可信 `autov-approve` 渠道；登记要求确认访问/使用权、非空 declarant，读取上限 16 MiB 的本地 pack 并对文件字节计算 SHA-256。
  - [autov-approve.rs](../apps/autov-app/src/bin/autov-approve.rs) 新增 `knowledge-register` 与 `knowledge-revoke`，交互式确认后提交。
  - [autov.rs](../apps/autov-app/src/bin/autov.rs) 新增 `knowledge search|get|rebuild-index`。
  - 知识登记不创建项目、Revision、Plan、Job、Asset 或 Blob；它只写入 Content Hub 的知识元数据与派生索引。

Knowledge pack 示例：

```json
{
  "source_ref": "internal-handbook-2026",
  "rights_ref": "user-confirmed-local-doc",
  "entries": [
    {
      "knowledge_id": "k_cache_001",
      "kind": "domain_fact",
      "locator": "第3页 §缓存",
      "title": "缓存命中与版本",
      "body": "缓存键必须包含版本信息。",
      "tags": ["cache"],
      "keywords": ["缓存", "版本"],
      "version": 1
    }
  ]
}
```

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**176 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- HostService 集成测试（[knowledge_contract.rs](../apps/autov-app/tests/knowledge_contract.rs)，3 项）：
  - 固定中文术语“缓存”召回 `k_cache_001`，返回 source_ref、source_hash、版本与页/段定位；标签 `cache`、关键词“显存”、source_ref 与 knowledge_id 直接引用均可检索；未授权调用登记返回 `AuthorizationRequired`；
  - 工作区与项目 A/B 隔离：项目 A 只召回工作区与 A 条目、项目 B 只召回工作区与 B 条目；无项目上下文只召回工作区条目；跨项目 get/revoke 返回 `AuthorizationRequired`，撤销后条目从检索结果中排除且仍可读取 revoked 状态；workspace 条目必须在 workspace 范围撤销；未授权渠道不可撤销；
  - 破坏派生 `search_text` 后中文检索为空，`RebuildKnowledgeIndex` 返回重建数量后恢复检索。
- 契约测试（[content_contract.rs](../contracts/autov-contracts/tests/content_contract.rs)）覆盖知识包对 source/rights 与重复条目的拒绝。
- 其他检查：
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 422 links / 0 broken；`git diff --check` 通过。
- 证据状态：知识登记/检索/隔离/重建测试不依赖公网；两个 ignored 公网源测试保持手动 opt-in。

## 未完成 / 边界

- 当前只支持显式 JSON knowledge pack；PDF/PPTX/Markdown 文档解析与自动分段仍属于任务 4.3，未由本任务实现。
- pack 文件本体不另存为 Asset/Blob；条目保留 source_ref、pack 文件 SHA-256 与逐条 locator，用于来源核对。原始文件内容未在知识流程内保留。
- rights_ref 是包级引用字符串；可信确认渠道强制用户确认访问/使用权利，但尚未为每次知识登记创建独立 RightsRecord 审计行；RightsRecord 的商用/分发/署名约束已由后续任务 4.6 实现，知识登记本身仍不提升这些权利。
- 检索为小写派生文本的子串匹配与精确直接引用匹配，不做相关性排序、向量检索或 FTS5；中文固定术语通过子串召回，英文大小写不敏感。
- 范围仅支持 workspace/project；尚未实现独立 builtin pack 范围、actor/RBAC 细粒度角色、候选/过期复核工作流与条目更新/重新登记流程；当前登记固定为 reviewed，撤销为 revoked，检索排除 revoked/stale。
- 未实现知识条目的独立删除、版本迁移或索引增量更新；重建索引为全量重算。
- PPTX/PDF（4.3）及 Worker 隔离、SmartCut/媒体增强等仍未完成或保持未运行；Rights/GC（4.6）已由后续任务补齐。
