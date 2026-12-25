# ADR-2026-12-25 V096 5.6 多类内容包合同与显式迁移（Proposed）

## 背景

5.6 要求 Template / Brand / Component / ScenarioKit 包加载器、Slot Schema、版本/哈希/许可/允许特性、升级 diff 与显式迁移。现有 `ComponentPackManifest` 只拥有 components、ComponentDefinition 的 Slot/template/editable 等结构；它的规范哈希已被 ComponentInstance 固定，不能把新增 kind 字段塞回原清单。

V0.9.6 §33.3 给出的三类额外语义：
- TemplatePack：id/version/schema、适用画幅、场景布局、Slot Schema（类型/必填/最大文本/默认值）、允许动画、字体/素材引用、预览图、许可、hash。
- BrandPack：logo、颜色、字体、片头片尾、字幕、封面规则、安全区。
- ScenarioKit：模板、示例、Skill、知识引用、审核 recipe 与审阅规则、许可、hash。

## 决策（提案，未实现）

1. **不扩展 `ComponentPackManifest`**：保持其 schema/v7 规范哈希与 ComponentInstance 绑定不变。Component loader 已由 `from_json_bytes` 提供。
2. 新增独立合同模块（建议 contracts `pack_manifest.rs` 或各领域模块）：
   - `TemplatePackManifest`（schema v1）
   - `BrandPackManifest`（schema v1）
   - `ScenarioKitManifest`（schema v1）
3. 共享身份字段：
   - `pack_id: PackId`, `version: String`, `schema_version: u32`
   - `license: ComponentPackLicense`（重命名仅为共享 License 类型；不改已有结构）
   - `allowed_features: BTreeSet<String>`
   - 规范哈希 = 对完整 manifest canonical hash（不含注册时间/review ref）
4. TemplatePack 最小合同（v1）：
   - `slots: Vec<ComponentSlotDefinition>`（复用既有 Slot Schema 校验）
   - `layout: ComponentTemplate`（复用模板层/允许动画；不新增任意表达式）
   - `aspect_ratios: Vec<{width:u32,height:u32}>`（正数、去重、非空）
   - `fonts: Vec<FontResource>`, `assets: Vec<AssetRef>`, `preview: Option<AssetRef>`
5. BrandPack 最小合同（v1）：
   - `logo: AssetRef`, `colors: Vec<Color>`, `fonts: Vec<FontResource>`
   - `intro/outro: Vec<TemplatePin>`（pack_id/version + template_id；非内嵌代码）
   - `subtitle: {font_family,size,color,outline,safe_area}`
   - `cover: {width,height,safe_area}`
   - `safe_area: Insets`
6. ScenarioKit 最小合同（v1）：
   - `templates/components: Vec<PackPin>`, `examples: Vec<AssetRef>`
   - `knowledge_refs: Vec<KnowledgeEntryId>`, `skills: Vec<PackPin>`
   - `recipe_refs: Vec<{recipe_id,version}>`
   - `review_rules: Vec<String>`（引用已审核 Playbook/知识 ID，不内嵌可执行规则）
   - 引用必须绑定固定版本/hash；缺依赖/版本不兼容 → explicit error。
7. 纯 loader API（下一步实现）：
   - `load_template_pack(bytes) -> CoreResult<TemplatePackManifest>` 等
   - bounded bytes（8 MiB）、`deny_unknown_fields`、schema/version/license/features/slots/refs 校验
   - 拒绝未知/代码/网络字段；不得执行 pack 内容
8. 升级迁移（下一步实现）：
   - `TemplatePackUpgradeDiff` / `BrandPackUpgradeDiff` / `ScenarioKitUpgradeDiff`，至少包含旧/新版本、增删改 template/slot/skill/recipe、许可/feature/引用变化；
   - `UpgradePack` 必须由显式命令产生新 Revision / 新 Plan；旧 Revision 固定旧 pack pin，不能原地改写；
   - diff 仅作预演，未确认部署/采用不得修改 Revision；迁移不能静默丢弃 Slot/资产/动画（损失必须列出）。
9. 不新增数据库/服务/runtime；pack 元数据仍归 Content 不可变记录（需要追加 storage 合同与 schema 时另 ADR/迁移）。

## 验证计划

- 旧 Revision 固定旧 pack version；升级只影响显式采用的新 Revision。
- 非法 JSON/未知字段/可执行字段/缺少许可/Slot 越界/不兼容引用拒绝。
- 同 pack version 不同 bytes 拒绝；同内容幂等。
- diff 覆盖 added/removed/changed 组件/template/slot/feature/license；显式迁移采用后 Plan 固定新版本；未采用保持旧版本。
- 不宣称 Template/Brand/ScenarioKit 已实现；在合同与 loader 未落地前 5.6 不勾。
