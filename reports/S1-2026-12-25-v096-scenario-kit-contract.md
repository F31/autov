# 5.6 ScenarioKit 独立合同切片（2026-12-25，partial）

- `scenario_kit.rs`：SCENARIO_KIT_SCHEMA_VERSION=1；ScenarioKitManifest：pack_id/version/license/allowed_features；templates/component pins/知识/技能/recipe/审阅规则引用/examples；ComponentPackPin/RecipePackRef/SkillPackRef。
- 有界 from_json_bytes（8MiB）、deny_unknown_fields、validate：
  - schema/version/license/features
  - 至少一个 template 或 component pin
  - 完整且唯一的 template/component/recipe/skill/knowledge/review refs
- canonical_hash。
- `TemplatePackPin` 归位 template_pack.rs，brand_pack.rs re-export 兼容旧路径。
- 测试 component_expand_contract：round-trip/hash、重复 recipe 拒绝、无模板/组件拒绝、unknown script 拒绝。
- 全 workspace Rust passed=412 failed=0 ignored=2。

**仍未完成**：Host/Content 固定 pin 注册、旧 Revision 固定旧版验收、显式 UpgradePack 迁移、完整许可/SBOM 分发。5.6 不勾。