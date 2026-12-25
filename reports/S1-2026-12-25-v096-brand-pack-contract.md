# 5.6 BrandPack 独立合同切片（2026-12-25，partial）

- 新 `contracts/autov-contracts/src/brand_pack.rs`：
  - BRAND_PACK_SCHEMA_VERSION=1
  - BrandPackManifest：schema/pack/version/license/allowed_features
  - logo AssetRef、colors、fonts
  - intro/outro Vec<TemplatePackPin>（固定 pack/version/template_id 引用）
  - BrandSubtitleStyle（font/size/color/outline/safe_area）
  - BrandCoverRule（width/height/safe_area）
  - BrandSafeArea（top/right/bottom/left 0..=1 且不相交）
  - bounded from_json_bytes/validate/canonical_hash
- 测试 component_expand_contract：round-trip/hash、安全区 overlap 拒绝、unknown script 字段拒绝。
- 全 workspace Rust passed=411 failed=0 ignored=2。

**仍未完成**：ScenarioKitManifest、Host/Content 固定 pin、旧 Revision 旧版验证、显式 UpgradePack 迁移与相关测试；5.6 不勾。