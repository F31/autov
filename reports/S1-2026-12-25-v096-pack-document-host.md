# 5.6 pack document Host API/CLI 注册切片（2026-12-25，partial）

- HOST_PROTOCOL_VERSION 22→23。
- HostRequest 新增 RegisterPackDocumentRequest {kind, source_path, review_ref}、GetPackDocumentRequest {kind, pack_id, version}、ListPackDocumentsRequest {kind}。
- HostResponse 新增 PackDocument(Option<RegisteredPackDocument>)、PackDocuments(Vec<RegisteredPackDocument>)。
- service：
  - RegisterPackDocument 属 approval_mutation（只 trusted autov-approve 可调用）；
  - 按 kind 走 Template/Brand/ScenarioKit from_json_bytes + pack_documents 注册（同版本同 hash 幂等/不同内容 AlreadyExists）；
  - Get/ListPackDocuments 只读走 core pack_documents。
- autov-approve 新增 `pack-document-register --kind <template|brand|scenario-kit> --path <json> --review-ref <ref>`，显示 kind/path/review、交互 CONFIRM 后发请求；usage 更新。
- 全 workspace Rust passed=413 failed=0 ignored=2；此前 sqlite_storage pack document/迁移测试通过。

**仍未完成**：Revision 的固定 pin/旧版绑定、显式 UpgradePack 迁移、ScenarioKit 引用存在性/权限、完整许可/SBOM；尚未为新增 Host routes 增加专门集成测试。5.6 不勾。