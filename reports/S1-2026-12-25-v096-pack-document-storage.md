# 5.6 统一 pack document 存储切片（2026-12-25，partial）

- 合同 `pack_document.rs`：PackDocumentKind {Template,Brand,ScenarioKit}；RegisteredPackDocument（kind/pack_id/version/content_hash/manifest_json/review_ref/registered_at_ms）；new_template/new_brand/new_scenario_kit、validate（re-parse manifest 并校验 canonical hash）、typed manifest 读取。
- Schema v23：新增 content_pack_documents（pack_kind,pack_id,version,content_hash,document_json,review_ref,registered_at_ms; PK pack_kind+pack_id+version; UNIQUE content_hash）。baseline 与 v22→v23 migration；sqlite 支持 21→22→23 链。content_pack_documents 登记为 ContentRepository 表；constraint check 42 tables/12 repos 通过。
- ContentRepository trait + SqliteRepositories：get_pack_document/list_pack_documents/insert_pack_document。
- core pack_documents：register_template_pack/register_brand_pack/register_scenario_kit + register_pack_document（同版本同 hash 幂等，不同内容 AlreadyExists） + get/list。
- 测试：sqlite_storage pack_document_round_trips_and_rejects_same_version_variant；v21 migration 更新断言 SCHEMA_VERSION 并检查新表；sqlite_storage 25 passed；full workspace Rust passed=413 failed=0 ignored=2。
- 本轮按“无旧兼容”方向新增统一文档表，未改 ComponentPack 旧表与哈希；未引入兼容分支。

**仍未完成**：Host/CLI 注册读取、Revision 的固定 pin/旧版绑定、显式 UpgradePack 新 Revision 迁移、ScenarioKit 引用目标存在性/权限、完整许可/SBOM。5.6 不勾。

## Pack pin follow-up

- Added `PackDocumentPin { kind, pack_id, version, content_hash }` and `RegisteredPackDocument::pin()` / `PackDocumentPin::matches(document)`.
- TemplatePack contract test asserts pin matches its document and fails after version change.
- Not yet wired into Revision or UpgradePack; 5.6 remains unchecked.
