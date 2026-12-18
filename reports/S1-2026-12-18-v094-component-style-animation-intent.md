# S1 证据：组件级 Style Override 与 Animation Intent

> 日期：2026-12-18（UTC+08:00）
> 范围：为 ComponentInstance 增加受控 `style_override` 与 `animation_intent`；支持 Pack 声明命名 Style（静态子对象 Color/Opacity）与 animation intent（静态子对象关键帧集合）；不含 style 字体/几何/表达式、animation intent 参数化、2.5D、Dataset 行样式与覆盖属性独立手工锁。
> 结论：Composition Schema v5 增加 `style_override`/`animation_intent` 与四个 Set/Clear 命令；Component Pack Schema v5 增加命名 Style 与 animation intent 声明及 E2 操作；Compiler 按“模板/Slot → Style → manual_override”展开，选择 intent 时替换模板默认动画；Slot 更新/锁与 Style 覆盖、manual 覆盖与选中 intent 动画冲突结构化拒绝；Detach 固化并报告 `StyleOverride`/`AnimationIntent` 损失。任务 5.16 已勾选；5.5、5.6 与 13.1 仍未完成。
>
> 后续进展：任务 5.17 将 Composition 升至 v6，增加 `manual_override` 的独立覆盖属性手工锁；style/animation 独立锁、2.5D 与 Pack 升级迁移仍未实现。

## 实现

- [component.rs（合同）](../contracts/autov-contracts/src/component.rs)：
  - `ComponentInstance` 增加 `style_override: Option<String>` 与 `animation_intent: Option<String>`；
  - 两者均为有界 ASCII 标识并进入实例结构校验；空值/非法标识拒绝；
  - 作为 ComponentInstance 权威字段保存，不写回任何展开树。
- [component_pack.rs](../contracts/autov-contracts/src/component_pack.rs)：
  - `COMPONENT_PACK_SCHEMA_VERSION = 5`；新增 `LEGACY_COMPONENT_PACK_SCHEMA_VERSION_V4 = 4`；
  - 新增 `ComponentStyleDefinition { style_id, overrides }`、`ComponentStyleOverride { color, opacity }`、`ComponentAnimationIntentDefinition { intent_id, animations }`；
  - Style 只能作用于静态模板子对象；颜色仅支持 Text/Rect，Opacity 必须有限且位于 0..=1；Style 必须非空、ID 唯一；
  - animation intent ID 唯一，动画目标必须是静态模板子对象，复用模板动画目标/重复/关键帧顺序/Slot 绑定校验；
  - v5 才允许 Style/animation intent；v4 保持可读但不允许夹带；
  - `supports_edit_operation` 将 `SetStyleOverride`/`SetAnimationIntent` 绑定到实际声明存在；
  - `validate_instance` 解析所选 Style/intent，未知选择、Style 透明度与生效动画冲突、manual 覆盖与生效动画冲突均拒绝；
  - `effective_animations` 在没有 intent 时返回模板 `animations`，选择 intent 时返回该 intent 替换后的动画集合；Pack canonical hash 覆盖新声明。
- [editability.rs](../contracts/autov-contracts/src/editability.rs)：
  - 新增 E2 操作 `SetStyleOverride`、`SetAnimationIntent`；E1/E2 级别一致性规则保持不变。
- [composition.rs](../contracts/autov-contracts/src/composition.rs)：
  - `COMPOSITION_SCHEMA_VERSION = 5`；新增 `LEGACY_COMPOSITION_SCHEMA_VERSION_V4 = 4`；
  - v1–v4 均可无损迁移到 v5；v2–v4 不得夹带 `style_override`/`animation_intent`；v4 保留 `manual_override`；
  - 新增 v4→v5 与 v4 夹带新字段拒绝测试。
- [project.rs（合同）](../contracts/autov-contracts/src/project.rs)、[commands.rs](../components/autov-core/src/commands.rs)：
  - 新增 `SetComponentStyleOverride { instance_id, style_id }`、`ClearComponentStyleOverride { instance_id }`、`SetComponentAnimationIntent { instance_id, intent_id }`、`ClearComponentAnimationIntent { instance_id }`；
  - 变更记录为 `component_style`/`component_animation_intent`；清除缺失选择返回 NotFound。
- [component_expand.rs](../components/autov-core/src/component_expand.rs)：
  - 静态模板层先应用 Style 的 Color/Opacity，再应用 manual_override；
  - manual_override 覆盖 Style（显式优先级）；
  - 动画展开使用 `effective_animations`，选择 intent 时替换模板默认动画；
  - Dataset 行仍不受 Style/manual 覆盖。
- [component_packs.rs](../components/autov-core/src/component_packs.rs)：
  - `validate_component_edit_changes` 要求 Style/intent 变化满足对应 E2 操作；
  - Slot 更新若被当前 Style 覆盖的属性依赖，返回 `component_slot_overridden`，details 标注 `source: style_override`；
  - Slot 手工锁与 Style 覆盖冲突返回 `component_override_locked_slot`，人工覆盖与 Style 覆盖共享同一 Slot 依赖检查。
- [component_detach.rs（合同）](../contracts/autov-contracts/src/component_detach.rs)、[component_detach.rs（核心）](../components/autov-core/src/component_detach.rs)：
  - 新增 `StyleOverride`、`AnimationIntent` 损失类型；预览与固化读取生效 Style/intent，旧 Revision 保留原选择。
- 未新增 SQLite 表、Host 请求或服务；SQLite 仍为 v15，Host API 仍为协议 4。

## 语义与优先级

1. 应用顺序固定为：模板/Slot → Style → manual_override；Style 与模板同属性时 Style 生效，manual_override 与 Style 同属性时 manual_override 优先。
2. `style_override` 只能选择 Pack 声明的命名 Style；Style 只改静态模板子对象 Color/Opacity，不能改字体、几何、文本或素材。
3. `animation_intent` 只能选择 Pack 声明的命名动画集合；选择后替换模板默认动画，未选择时使用模板动画。
4. Slot 更新若会影响 Style 当前覆盖的属性，拒绝并保留原 head；被锁定 Slot 驱动的 Style 属性也不能被选择，返回 `component_override_locked_slot`。
5. Style 的 Opacity 与当前生效动画（模板或选中 intent）冲突时拒绝 `component_style_animated_property`。
6. manual_override 与当前生效动画冲突时继续拒绝 `component_override_animated_property`；选择/清除 intent 会改变生效动画集合。
7. 未知 Style/intent、未声明 Editability 操作、旧 Schema 夹带与非法标识均结构化拒绝；不支持任意表达式、脚本或隐式默认。

## 验证

- [component_pack_contract.rs](../contracts/autov-contracts/tests/component_pack_contract.rs)：**11 项通过**，新增 Pack v5 Style/intent 校验、v4 legacy、重复/空/未知目标、E2 操作支持和实例 Style/intent 选择冲突测试。
- [composition_contract.rs](../contracts/autov-contracts/tests/composition_contract.rs)：**15 项通过**，新增 v4 迁移、v4 夹带 Style/intent 拒绝、标识有界测试。
- [commands_contract.rs](../components/autov-core/tests/commands_contract.rs)：**11 项通过**，新增 Style/intent Set/Clear 与缺失清除测试。
- [component_expand_contract.rs](../components/autov-core/tests/component_expand_contract.rs)：**10 项通过**，新增 Style 展开、manual 优先、intent 替换默认动画验证。
- [component_detach_contract.rs](../components/autov-core/tests/component_detach_contract.rs)：**6 项通过**，新增 Style/intent 损失与原生层/动画固化。
- [component_pack_contract.rs（应用）](../apps/autov-app/tests/component_pack_contract.rs)：**12 项通过**，新增 Style/intent 编译、E2 操作缺失拒绝、Style 与 Slot 更新/手工锁冲突。
- 全量串行测试：**325 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 **29 张 SQLite 表、10 个 Repository、7 个版本面、5 个手动检查点、94 个生产 Rust 文件、512 个文本文件、129 个依赖包**。OpenSpec strict **8/8**，文档链接 **914 links / 0 broken**；任务 **5.16** 已勾选，Base **51/108**，总体 **51/202**。

## 边界

- **5.5 仍未完成**：更广图表/算子、数据集交互编辑、覆盖属性独立手工锁、2.5D 等距渲染仍待实现；Style 仅 Color/Opacity，不含字体、几何、渐变或表达式；animation intent 仅固定关键帧集合，不含时长/缓动/参数绑定。
- **5.6 仍未完成**：Template/Brand/ScenarioKit 加载器、Pack 升级 diff/迁移、完整许可/SBOM/安装审计。
- **13.1 仍未完成**：Host 语义目标查询、Compiler 语义目标固定解析、Model 实体接入。
- Style 只覆盖静态模板子对象，不支持 Dataset 行、嵌套组件或任意表达式；Style 与 manual_override 同属性时按显式规则由 manual 优先，当前不额外报告被 manual 屏蔽的 Style 属性。
- 组件 Pack 仍不能声明 E3 媒体级能力；Scene/Layer/Model 通用编辑性模型未建立。
- Legacy Component Pack v1–v4 与 Composition v1–v4 保留读取/迁移兼容；Style/animation intent 与对应 E2 操作只在 v5 生效。
- 未做真实 Skia 成片或性能 golden，不宣称完整 E1/E2/E3、2.5D 或 Base 发布门禁通过。

## 架构漂移自查

1. 架构偏移：未新增架构层、核心组件、Runtime、数据库或独立服务；Style/intent 位于既有 Pack/Composition/Compiler/Command 合同内。
2. 职责越界：Pack 声明命名 Style/intent；Composition 保存固定实例选择；应用用例做 Editability/Slot 依赖/锁校验；Compiler 纯计算展开；Renderer 不读取 Pack 或数据库。
3. 状态双写：Style/intent 选择只写入 ComponentInstance 权威字段，不保存独立展开树；旧 Revision 保留原解释。
4. 循环/反向依赖：只使用既有 Repository/Content 契约；未直接访问他者私有表或 UI 状态。
5. 重复实现：复用模板动画校验、Slot 解析、manual 覆盖、Editability、Pack canonical hash、Revision CAS/幂等与 Detach 预览；未建立第二套样式/动画引擎。
6. 过度设计：只实现当前静态模板所需的命名 Style 与固定关键帧动画意图；无表达式、脚本、任意操作注册或 E3 伪装。
7. 技术路线变化：无新增依赖、渲染器或数据库；Composition/Pack Schema 因新权威字段和声明升级到 v5。
8. 边界与证据：任务 5.16、合同/命令/展开/Detach/应用测试、冲突规则与报告同步；5.5/5.6/13.1 保持未勾选。
