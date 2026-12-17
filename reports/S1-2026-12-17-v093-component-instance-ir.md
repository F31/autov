# S1 证据：ComponentInstance 最小 IR 与 Composition Schema v2

> 日期：2026-12-17（UTC+08:00）
> 范围：在不实现包加载器、组件展开渲染与 5.5 全部功能的前提下，准备 Composition IR 的最小 ComponentInstance 合同、Schema 迁移与失败关闭边界。
> 结论：Composition Schema v2 已加入最小组件实例、类型化 Slot 值与 Dataset 引用；v1 快照仍可读取并可无损迁移，v1 不能夹带组件，未来版本被拒绝。Compiler 与 2D Renderer 对未展开组件显式拒绝；组件语义目标可对固定实例与 Pack 版本做归属校验。任务 5.9 已勾选；5.5、5.6 与 13.1 仍未完成。
>
> 后续进展：任务 5.10 已实现受信任 Component Pack 注册与 InstantiateComponent，任务 5.11 已实现 Component Pack v2 模板和 Compiler 确定性展开；本报告中的 Compiler 拒绝描述仅对应 5.9 步骤，正式 Compiler 现按已注册 Pack 展开，Renderer 对未展开 RenderSpec 的防御性拒绝仍保留。
>
> 进一步进展：任务 5.12 已将 Composition Schema 升级到 v3，增加组件 Slot/Data 手工锁与 `SetComponentSlot`/`SetComponentDataRef`；v2 快照可读取并迁移到 v3。
>
> 数据集进展：任务 5.13 已让固定 `data_ref` 绑定不可变 DatasetSnapshot 并按受控模板展开；Composition Schema 保持 v3，Pack schema 升级到 v3。
>
> Detach 进展：任务 5.14 已实现 `DetachComponent` 预览/损失报告与原生层固化；旧 Revision 仍保留 ComponentInstance，新 Revision 只保存原生对象。

## 实现

- [component.rs](../contracts/autov-contracts/src/component.rs)：
  - `ComponentInstance` 持有 instance、scene、component、Pack id/version/hash、稳定子对象、类型化 `slot_values` 与可选 `data_ref`；
  - `ComponentSlotValue` 限制为 Text/Number/Boolean/Asset，拒绝非有限数字、超长文本、非法标识符和重复稳定子对象；
  - 其它设计字段（style/animation/manual override）尚不在合同中，`deny_unknown_fields` 明确拒绝，不能静默忽略。
- [composition.rs](../contracts/autov-contracts/src/composition.rs)：
  - `COMPOSITION_SCHEMA_VERSION = 2`、`LEGACY_COMPOSITION_SCHEMA_VERSION = 1`；
  - `migrate_to_current` 对 v1 做无损迁移，v1 含组件或更高版本均以 `UnsupportedSchemaVersion` 拒绝；
  - `validate` 校验实例 id 唯一、Scene 引用、组件字段与 Slot 约束；
  - `component(instance_id)` 提供固定 Composition 内的实例查找。
- [commands.rs](../components/autov-core/src/commands.rs) / [project.rs](../components/autov-core/src/project.rs)：
  - 命令批次与项目初始化将旧 v1 快照升级到当前版本；
  - 删除仍被组件实例引用的 Scene 会返回结构化拒绝。
- [compiler.rs](../components/autov-core/src/compiler.rs) / [scene2d/mod.rs](../providers/autov-providers/src/scene2d/mod.rs)：
  - 非空 `components` 不能被当前编译器/渲染器展开，显式返回 `UnsupportedOperation`，避免静默漏渲染；
  - 该检查是失败关闭边界，不代表组件已可成片。
- [semantic_targets.rs](../components/autov-core/src/semantic_targets.rs)：
  - Component scope 现在要求实例存在于固定 Revision 的 Composition、Pack id/version/hash 与查询一致，且目标子对象属于实例的 `stable_subobject_ids`；
  - Model 与 Cue 目标仍明确不可用；不新增标签库、语义引擎或权限来源。
- [retention.rs](../components/autov-core/src/retention.rs)：组件 `data_ref` 的 content hash 纳入保守 GC 根集合。
- 未新增数据库表、SQLite Schema 迁移、Host API、组件实例命令、包加载器或第二事实来源。SQLite Schema 仍为 v14；本次变化在 Composition JSON 合同内。

## 验证

- [composition_contract.rs](../contracts/autov-contracts/tests/composition_contract.rs)：**8 项通过**（新增 4 项），覆盖 v1 只读与无损迁移、伪装 v1 含组件/未来版本拒绝、实例与 Scene/子对象校验、类型化 Slot 边界。
- [commands_contract.rs](../components/autov-core/tests/commands_contract.rs)：**4 项通过**（新增 2 项），覆盖旧版本命令升级与组件引用 Scene 的删除拒绝。
- [compiler_contract.rs](../components/autov-core/tests/compiler_contract.rs)：**4 项通过**（新增 1 项），未展开组件在 Compiler 显式失败。
- [semantic_targets_contract.rs](../components/autov-core/tests/semantic_targets_contract.rs)：**6 项通过**，覆盖固定实例解析、缺失实例/子对象、Pack 版本不匹配，以及 Model/Cue 仍不可用。
- [skia_render.rs](../providers/autov-providers/tests/skia_render.rs)：新增 Renderer 对未展开组件的失败关闭测试。
- [sqlite_storage.rs](../storage/autov-infra/tests/sqlite_storage.rs)：新增旧 v1 Composition 存储快照可读取测试。
- [project_revision_contract.rs](../apps/autov-app/tests/project_revision_contract.rs)：新增项目初始化迁移 v1 initial composition 测试。
- [capability_schema_contract.rs](../contracts/autov-contracts/tests/capability_schema_contract.rs)：L2 RenderSpec Schema 已包含 `ComponentInstance` 与 `ComponentSlotValue` 定义。
- 全量串行测试：**266 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 28 张 SQLite 表、10 个 Repository、7 个版本面、5 个手动检查点、87 个生产 Rust 文件、482 个文本文件、129 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **747 links / 0 broken**。

## 边界

- 5.5 仍未完成：没有 InstantiateComponent/SetComponentParameter/BindDataset/DetachComponent 命令，没有人工覆盖、动画意图、style override、Detach、包加载与真实组件展开渲染。
- 5.6 仍未完成：Reviewed Pack 的 Slot Schema、许可校验、升级 diff 与显式迁移未实现；当前实例的 `component_id`、Pack 版本/hash 与稳定子对象只做结构校验，未证明其来自已安装的 Reviewed Pack。
- 13.1 仍未完成：没有 Host 语义查询接口、Compiler 对组件/组的固定解析或 Model 实体；组件语义归属校验只在现有纯合同/Composition 函数层。
- 资源与产物：没有声称组件可成片、2.5D 可用或真实三维能力已交付；没有新增 AGENTS/架构层/默认引擎。

## 架构漂移自查

1. 架构偏移：未新增架构层、核心组件、Runtime、数据库、工作流引擎或独立服务。
2. 职责越界：组件实例仍是 Composition IR 事实；Pack/资产/展开产物未越权写入。
3. 状态双写：没有新增第二可写事实、标签库或展开树；Derived 展开结果未持久化。
4. 循环/反向依赖：仅使用现有 contracts → core/provider 方向，未新增依赖包。
5. 重复实现：复用现有 `SemanticTargetDeclaration`、`Composition` 与 RenderSpec；未建第二解析器或第二渲染路径。
6. 过度设计：只加入当前合同和失败关闭边界，未为未来包加载器预建通用框架。
7. 技术路线变化：无新增依赖、渲染器、模型或数据契约路线。
8. 边界与证据：范围保持在 Base 5.5 子集；任务、ADR、Schema 迁移、测试与文档同步，未勾选 5.5/5.6/13.1。
