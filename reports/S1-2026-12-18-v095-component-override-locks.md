# S1 证据：覆盖属性独立手工锁

> 日期：2026-12-18（UTC+08:00）
> 范围：为 ComponentInstance 的 `manual_override` 增加按实例/子对象/属性精确匹配的独立手工锁；目标校验按固定 Pack 的静态 Layer、属性支持、Editability 声明与当前生效动画执行；不含 style/animation 独立锁、2.5D、Pack 升级 diff 与通用 Scene/Layer 编辑性模型。
> 结论：Composition Schema v6 为 ManualLock 增加 `ComponentOverride` 目标；`SetComponentOverride`/`ClearComponentOverride` 对被锁属性返回 `component_override_locked`；AddManualLock 在应用用例校验 Pack 目标能力；Detach 移除全部组件级锁并报告组件级锁损失。任务 5.17 已勾选；5.5、5.6 与 13.1 仍未完成。
>
> 后续进展：任务 5.18 将 Composition 升至 v7、Component Pack 升至 v6，增加 2.5D 等距示意标记与主 2D Renderer 渲染子集；2.5D 叠层/路径/拆解专用模板、完整视觉 golden 与真实三维仍未实现。

## 实现

- [composition.rs](../contracts/autov-contracts/src/composition.rs)：
  - `ManualLock` 增加 `subobject_id: Option<String>` 与 `override_property: Option<ComponentOverrideProperty>`；`LockedProperty` 增加 `ComponentOverride`；
  - `identity_key` 纳入子对象与覆盖属性，重复锁按完整目标判断；
  - 组件级锁校验要求覆盖锁不指向 layer、必须引用存在的实例、场景匹配、子对象在实例 stable subobjects 中、必须提供覆盖属性；
  - ComponentSlot/ComponentData 锁不得夹带覆盖字段，native 锁不得夹带任何组件目标字段；
  - `COMPOSITION_SCHEMA_VERSION = 6`，新增 `LEGACY_COMPOSITION_SCHEMA_VERSION_V5 = 5`；
  - v1–v5 可无损迁移；v2–v5 不得携带覆盖属性锁；v5 新增 fixture 验证读取迁移与夹带拒绝。
- [commands.rs](../components/autov-core/src/commands.rs)：
  - 新增 `check_component_override_lock`，在 Set/Clear override 命令的最早阶段检查；
  - 精确匹配实例、`subobject_id`、`override_property`；被锁属性返回 `component_override_locked`，details 包含实例/子对象/属性；
  - 其他属性不受该锁阻塞；Add/RemoveManualLock 继续使用既有幂等/changed_objects 语义。
- [component_packs.rs](../components/autov-core/src/component_packs.rs)：
  - `validate_component_locks` 扩展处理 `ComponentOverride` 锁：
    - 静态子对象不存在返回 `component_override_target_not_static_layer`；
    - Layer 类型不支持属性返回 `component_override_property_unsupported`；
    - Pack 未声明对应 Override* 操作返回 `component_override_not_declared`；
    - 当前生效动画驱动该属性返回 `component_override_animated_property`；
  - 保持 Slot/Data 锁原校验；锁调整不会改变 other property 的可用性。
- [component.rs](../contracts/autov-contracts/src/component.rs)、[component_pack.rs](../contracts/autov-contracts/src/component_pack.rs)：
  - `ComponentOverrideProperty::edit_operation()` 暴露属性与 Editability 操作的映射；
  - `ComponentDefinition::manual_override_support` 判断静态 Layer 与属性类型支持；
  - `ComponentDefinition::override_animated` 基于当前 `animation_intent` 的生效动画判断冲突；
  - Pack Schema 仍为 v5，未新增 Pack 字段。
- [component_detach.rs](../components/autov-core/src/component_detach.rs)：
  - 既有 Detach 过滤逻辑移除全部 `component_instance_id` 匹配的组件级锁，包含 ComponentOverride 锁；
  - `ComponentManualLocks` 损失计数包含覆盖锁；新增测试验证 3 个组件级锁（Slot/Data/Override）被移除并报告。
- 未新增 SQLite 表、Host 请求或服务；SQLite 仍为 v15，Host API 仍为协议 4。

## 语义与边界

1. 锁目标为 `(instance_id, subobject_id, override_property)`；只阻塞对应的 `SetComponentOverride` / `ClearComponentOverride`，其他子对象或属性仍可修改。
2. 锁可在手动覆盖存在前后添加；存在锁时仍可移除锁，之后恢复 Set/Clear 能力。
3. AddManualLock 不要求手动覆盖已存在，但要求该目标在当前 Pack 中可被合法覆盖；不合法目标在写入前拒绝。
4. 锁不会使原本不可覆盖的属性变得可覆盖；动画、Dataset 行、未声明操作和不支持 Layer 类型的限制仍优先有效。
5. 锁不参与 Compiler 展开或 Plan hash；它只约束后续 Revision 写入，旧 Revision/Plan 保持原解释。
6. Detach 移除目标实例的全部组件级锁并计入 `ComponentManualLocks` 损失；旧 Revision 保留锁与组件。
7. 覆盖锁不是 style/animation 锁，也不是原生层属性锁；当前只保护 `manual_override`。

## 验证

- [composition_contract.rs](../contracts/autov-contracts/tests/composition_contract.rs)：**17 项通过**，新增 v5→v6 迁移、v5 夹带锁定拒绝、覆盖锁目标/字段互斥/未知名子对象/重复锁区分测试。
- [commands_contract.rs](../components/autov-core/tests/commands_contract.rs)：**12 项通过**，新增覆盖锁阻塞 Set/Clear、其他属性可改、移除锁后恢复测试。
- [component_detach_contract.rs](../components/autov-core/tests/component_detach_contract.rs)：**7 项通过**，新增 3 个组件级锁移除与损失测试。
- [component_pack_contract.rs（应用）](../apps/autov-app/tests/component_pack_contract.rs)：**14 项通过**，新增覆盖锁保护应用链路、目标不支持属性/Dataset 行/未声明操作/动画属性拒绝测试。
- [component_pack_contract.rs（合同）](../contracts/autov-contracts/tests/component_pack_contract.rs) **11 项通过**；[component_expand_contract.rs](../components/autov-core/tests/component_expand_contract.rs) **10 项通过**（未改变展开语义）。
- 全量串行测试：**331 passed, 0 failed, 2 ignored**。
- `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、架构/依赖/质量/安全/供应链检查通过；OpenSpec strict **8/8**。
- 当前统计见最终检查补充。

## 最终检查补充

- 29 张 SQLite 表、10 个 Repository、7 个版本面、5 个手动检查点、94 个生产 Rust 文件、504 个文本文件、129 个依赖包。
- 任务 **5.17** 已勾选；Base **52/109**，总体 **52/203**。
- 文档链接检查受工作区中未提交的用户历史设计文档删除影响：本次提交没有删除这些文档；在删除发生前最后一次成功检查为 914 links / 0 broken，当前工作区因缺少 `docs/多场景动画视频工具 V0.9.3 完整技术设计方案.md` 无法通过完整 `check-docs`。本次新增链接均指向本次提交已包含或仓库现存文件。
- 安全扫描在提交前通过：**504 text files / 94 production Rust files**；本次新增 `legacy_v5_composition.json` 与报告已计入。

## 边界

- **5.5 仍未完成**：更广图表/算子、数据集交互编辑、2.5D 等距渲染仍未实现；style/animation 独立手工锁也未实现。
- **5.6 仍未完成**：Template/Brand/ScenarioKit 加载器、Pack 升级 diff/迁移、完整许可/SBOM/安装审计。
- **13.1 仍未完成**：Host 语义目标查询、Compiler 语义目标固定解析、Model 实体接入。
- 覆盖锁只保护 manual_override 的显式 Set/Clear；不保护 style_override 或 animation_intent，不提供“锁定全部组件编辑”的复合锁，也不改变既有 Slot/Data 锁语义。
- Legacy Composition v1–v5 可读并可迁移；Composition v6 才允许覆盖属性锁；旧 Pack v1–v5 仍可配合当前 Composition 使用，但覆盖锁目标必须满足该 Pack 的 Editability/模板声明。
- 未做真实 Skia 成片或性能 golden，不宣称完整 E1/E2/E3、2.5D 或 Base 发布门禁通过。

## 架构漂移自查

1. 架构偏移：未新增架构层、核心组件、Runtime、数据库或独立服务；覆盖锁落在既有 Composition ManualLock/Command 校验内。
2. 职责越界：Composition 保存锁事实；应用用例按固定 Pack 校验目标；命令在写入前拒绝被锁修改；Compiler/Renderer 不读取锁。
3. 状态双写：锁只存在 Composition.manual_locks；不保存独立展开树或第二份覆盖状态。
4. 循环/反向依赖：只使用既有 Repository/Content 契约；未直接访问他者私有表或 UI 状态。
5. 重复实现：复用既有 Slot/Data 锁、Editability、override 校验、Pack helper、Detach 锁移除与 Revision/CAS 路径；未建立第二套锁引擎。
6. 过度设计：只实现当前 manual_override 需要的最小目标锁；无通配符、表达式、复合锁或新命令族。
7. 技术路线变化：无新增依赖、渲染器或数据库；Composition Schema 因 ManualLock 新目标字段升级到 v6，Pack Schema 保持不变。
8. 边界与证据：任务 5.17、合同/命令/Detach/应用测试与报告同步；5.5/5.6/13.1 保持未勾选。
