# 5.6 TemplatePack 独立合同切片（2026-12-25，partial）

- 新 `contracts/autov-contracts/src/template_pack.rs`：
  - `TEMPLATE_PACK_SCHEMA_VERSION=1`
  - `TemplatePackManifest`：pack_id/version/schema/license/allowed_features/aspect_ratios/slots/layout/fonts/assets/preview
  - `TemplateAspectRatio`
  - `from_json_bytes` 8MiB bound + deny_unknown_fields + validate
  - `validate`：schema、version、license、feature identifiers、非空唯一正 aspect_ratios、unique slot names、slot.validate、layout.validate、fonts non-empty/nonempty family/path
  - `canonical_hash`
- 复用 `ComponentSlotDefinition::validate` / `ComponentPackLicense::validate`（提升 pub(crate)）。
- 不修改 ComponentPackManifest 字段或规范哈希。
- 测试 `component_expand_contract::template_pack_manifest_loads_and_validates_as_a_separate_contract`：round-trip/hash、重复 aspect 拒绝、无 fonts 拒绝、未知 script 字段拒绝。
- 全 workspace Rust passed=410 failed=0 ignored=2。

**仍未完成**：BrandPack、ScenarioKitManifest、Host/Content 注册/固定 pin、升级迁移命令与旧 Revision 测试、完整许可/SBOM 分发。5.6 不勾。