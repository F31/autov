# S1 证据：Component 人工子对象覆盖与 E1/E2 可编辑性声明

> 日期：2026-12-17（UTC+08:00）
> 范围：在固定 Component Pack/Revision 下为静态模板子对象增加 Schema 许可的 `manual_override`，并把组件可编辑性声明升级为显式 E1/E2/E3 与操作集合；不含 style_override、animation_intent、覆盖属性独立手工锁、2.5D 或通用 Scene/Layer 编辑性模型。
> 结论：Composition Schema v4 增加 `ComponentInstance.manual_override` 与 `SetComponentOverride`/`ClearComponentOverride`；Component Pack Schema v4 声明 E1/E2 与操作集合，并在固定模板、动画、原文 Slot/锁依赖下校验；Compiler 将覆盖应用到静态模板层；Detach 固化覆盖并报告 `ManualOverrides` 损失。任务 5.15 已勾选；5.5、5.6 与 13.1 仍未完成。
>
> 后续进展：任务 5.16 将 Composition 升至 v5、Component Pack 升至 v5，增加 `style_override`/`animation_intent`；manual_override 仍优先于 Style。覆盖属性独立手工锁、style 字体/几何/表达式、intent 参数化与 2.5D 仍未实现。

## 实现

- [component.rs（合同）](../contracts/autov-contracts/src/component.rs)：
  - `ComponentInstance` 增加 `manual_override: BTreeMap<subobject_id, ComponentManualOverride>`；
  - 增加 `ComponentOverrideProperty`、`ComponentOverrideValue` 与 `ComponentManualOverride`，覆盖 transform/opacity/text/color/width/height/corner_radius/asset；
  - 校验覆盖目标必须属于实例 stable subobjects、值有限/有界、至少设置一项、transform scale 非零、opacity 在 0..=1；
  - `ComponentManualOverride::set` 在副本上更新并校验后提交，失败不留下半更新；
  - 空 `manual_override` 不改变既有序列化形状。
- [editability.rs（合同）](../contracts/autov-contracts/src/editability.rs)：
  - 新增 `EditabilityLevel { E1, E2, E3 }`、`ComponentEditOperation` 与 `ComponentEditability { levels, operations }`；
  - E1 操作：DataRef 绑定与各子对象覆盖；E2 操作：Slot 参数编辑；组件必须声明 E2，E1 必须与声明的 E1 操作一致；组件 Pack 不得宣称 E3 媒体级能力；
  - Legacy Pack 的有效操作只保留原 SetSlot/SetDataRef 能力，不授予新的覆盖能力。
- [component_pack.rs](../contracts/autov-contracts/src/component_pack.rs)：
  - `COMPONENT_PACK_SCHEMA_VERSION = 4`；新增 `LEGACY_COMPONENT_PACK_SCHEMA_VERSION_V3 = 3`；v1–v3 可读；
  - v4 必须声明 editability，v1–v3 禁止夹带 editability；
  - 校验每个声明操作受模板/Slot 支持（SetSlot 需 Slot，Text/Color/Width/Height/CornerRadius/Asset 覆盖需对应静态层类型）；
  - 校验实例 manual_override：目标必须是静态模板层（Dataset 行不可覆盖）、操作必须已声明、Layer 类型必须支持该属性、Transform/Opacity 不得覆盖模板动画属性；
  - 提供 `override_uses_slot` 纯依赖查询，以及固定包哈希覆盖 editability 声明。
- [composition.rs](../contracts/autov-contracts/src/composition.rs)：
  - `COMPOSITION_SCHEMA_VERSION = 4`；新增 `LEGACY_COMPOSITION_SCHEMA_VERSION_V3 = 3`；
  - v1/v2 不能夹带组件锁；v2/v3 不能夹带 manual_override；v1–v3 可无损迁移到 v4；
  - 旧 v3 组件锁 fixture 保留读取；v3 夹带覆盖显式拒绝。
- [commands.rs](../components/autov-core/src/commands.rs)：
  - 新增 `SetComponentOverride { instance_id, subobject_id, property, value }` 与 `ClearComponentOverride { instance_id, subobject_id, property }`；
  - 记录 `component_override` 变更对象；未知实例/子对象/缺失覆盖结构化拒绝；属性与值类型不匹配拒绝。
- [component_expand.rs](../components/autov-core/src/component_expand.rs)：
  - 静态模板层在 Slot/模板解析后应用该子对象的 manual_override；
  - Transform/Opacity、Text/Color、Rect/Image 几何、Image Asset 分别覆盖；不匹配类型失败关闭；
  - Dataset 行 Layer 不受覆盖影响。
- [component_packs.rs](../components/autov-core/src/component_packs.rs)：
  - `validate_component_edit_changes` 校验 Slot/data_ref 变更必须声明对应 Editability 操作；
  - Slot 值变化若会影响一个已人工覆盖的属性，返回 `component_slot_overridden`；
  - Slot 手工锁与覆盖双向冲突返回 `component_override_locked_slot`；
  - 普通 `apply_commands` 与 Adopt 路径都执行该变更校验。
- [component_detach.rs](../components/autov-core/src/component_detach.rs)、[component_detach.rs（合同）](../contracts/autov-contracts/src/component_detach.rs)：
  - Detach 预览通过 Compiler 展开已覆盖的属性；新增 `ManualOverrides` 损失类型，说明覆盖已固化进原生层属性；
  - Detach 仍移除目标组件与其组件级手工锁，旧 Revision 保留原覆盖。
- 未新增 SQLite 表、Host 请求或服务；Host API 仍为协议 4，SQLite 仍为 v15。

## 冲突与优先级规则

1. 模板/Slot 先展开，随后静态子对象应用于该子对象的 `manual_override`；覆盖属性在该属性上取代模板/Slot 结果。
2. 若 `SetComponentSlot` 改变的值会影响某个当前被覆盖属性，则拒绝并返回 `component_slot_overridden`，不静默由覆盖掩盖参数更新。
3. Slot 手工锁与覆盖双向约束：被锁定 Slot 驱动的属性不可被覆盖；已有覆盖的属性对应的 Slot 也不可被新锁锁定，返回 `component_override_locked_slot`。
4. Transform/Opacity 覆盖不得落在模板已动画的属性上，返回 `component_override_animated_property`。
5. 覆盖只能作用于静态模板子对象；Dataset 生成行、未知子对象、未声明操作或 Layer 类型不支持的属性均失败关闭。
6. 清除覆盖后，原 Slot/模板值重新生效；Slot/data_ref 变更必须满足 Pack 声明的 Editability 操作。

## 验证

- [component_pack_contract.rs](../contracts/autov-contracts/tests/component_pack_contract.rs)：**9 项通过**，新增 Editability 级别/操作/v1–v3 兼容、v4 必填、层级不一致、E3/Action/Asset 支持、覆盖目标/属性/动画拒绝与有效覆盖测试。
- [composition_contract.rs](../contracts/autov-contracts/tests/composition_contract.rs)：**13 项通过**，新增 v3→v4 迁移、v3 夹带覆盖拒绝、覆盖值/未知子对象/空覆盖/越界校验。
- [component_expand_contract.rs](../components/autov-core/tests/component_expand_contract.rs)：**9 项通过**，新增静态层 transform/opacity/text/color/geometry/asset 覆盖展开验证。
- [component_detach_contract.rs](../components/autov-core/tests/component_detach_contract.rs)：**5 项通过**，新增覆盖固化与 `ManualOverrides` 损失。
- [commands_contract.rs](../components/autov-core/tests/commands_contract.rs)：**10 项通过**，新增覆盖设置/清除、空覆盖清理、未知断言与属性/值不匹配。
- [component_pack_contract.rs（应用）](../apps/autov-app/tests/component_pack_contract.rs)：**10 项通过**，新增覆盖编译输出、Slot 更新冲突、Slot 锁双向冲突、清除后恢复 Slot 编辑、Editability 声明限制 Slot 编辑、Slot 锁定后拒绝新增覆盖。
- 全量串行测试：**316 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 **29 张 SQLite 表、10 个 Repository、7 个版本面、5 个手动检查点、94 个生产 Rust 文件、510 个文本文件、129 个依赖包**。OpenSpec strict **8/8**，文档链接 **891 links / 0 broken**；任务 **5.15** 已勾选，Base **50/107**，总体 **50/201**。

## 边界

- 5.5 仍未完成：style_override、animation_intent、2.5D、覆盖属性独立手工锁、数据集行级交互编辑与更广图表/算子未实现。
- 5.6 仍未完成：Template/Brand/ScenarioKit 加载器、Pack 升级 diff/迁移与完整许可/SBOM/安装审计。
- 13.1 仍未完成：Host 语义目标查询、Compiler 语义目标固定解析与 Model 实体接入。
- 当前 Editability 模型只覆盖 ComponentDefinition（E2 基础 + E1 覆盖/数据操作）；未为每个 Scene/Layer/Model 建立通用编辑性合同，也不把 E1/E2 数字简单排序当成能力等价。
- Component Pack 仍不能声明 E3 媒体级组件能力；E3 固定媒体对象不在本次 Editability 合同内。
- 覆盖只作用于静态模板子对象，不支持 Dataset 行、嵌套组件或任意表达式；动画属性覆盖被拒绝而不是静默无效。
- 覆盖不是独立的 `ManualLock` 目标；手工锁仍保护 Slot/DataRef，覆盖由显式 `SetComponentOverride`/`ClearComponentOverride` 命令管理，当前未实现“锁定覆盖值”的第三种锁。
- Legacy Component Pack v1–v3 与 Composition v1–v3 保留读取/迁移兼容；新的覆盖与 Editability 声明只在 v4 清单/快照中生效。
- 未做真实 Skia 成片/性能 golden，不宣称完整 E1/E2/E3 或 Base 发布门禁通过。

## 架构漂移自查

1. 架构偏移：未新增架构层、核心组件、Runtime、数据库或独立服务；覆盖和 Editability 都在既有 Pack/Composition/Compiler/Command 合同内。
2. 职责越界：Pack 声明能力与操作；Composition 只保存固定实例覆盖；应用用例做 Pack/锁/变更校验；Compiler 纯计算展开；Renderer 不读取 Pack 或数据库。
3. 状态双写：覆盖在 ComponentInstance 唯一权威字段；不保存独立展开树；旧 Revision 保持原解释。
4. 循环/反向依赖：只使用既有 Repository/Content 契约；未直接访问他者私有表或 UI 状态。
5. 重复实现：复用模板展开、Slot 解析、手工锁、Pack canonical hash、Revision CAS/幂等与 Detach 预览；未建立第二套覆盖/编辑性引擎。
6. 过度设计：仅实现当前模板所需的八类属性覆盖与 E1/E2 操作集合；无通用表达式、脚本、任意操作注册或 E3 伪装。
7. 技术路线变化：无新增依赖、渲染器或数据库；Composition/Pack Schema 因新权威字段和 Editability 声明升级到 v4。
8. 边界与证据：任务 5.15、合同/命令/展开/Detach/应用测试、冲突规则与报告同步；5.5/5.6/13.1 保持未勾选。
