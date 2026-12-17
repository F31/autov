# S1 证据：Component Slot 参数编辑与组件手工锁

> 日期：2026-12-17（UTC+08:00）
> 范围：在已注册 Reviewed Component Pack 与 Compiler 模板展开基础上，增加 `SetComponentSlot`、`SetComponentDataRef` 命令、组件级手工锁与 Composition Schema v3 迁移；不实现数据集行映射、Detach、人工子对象覆盖、2.5D 或升级迁移。
> 结论：组件 Slot 与 data_ref 可通过 Composition 命令做参数级编辑；更新值按固定 Pack 的 Slot Schema 校验（类型、必填、文本上限、数值范围），未注册 Pack、未知 Slot、错误类型/范围和不存在的组件实例均被拒绝；组件 Slot/Data 手工锁可阻止后续更新，移除锁后可继续编辑。任务 5.12 已勾选；5.5、5.6 与 13.1 仍未完成。
>
> 后续进展：任务 5.13 已实现固定 DatasetSnapshot 的受控数据绑定（柱状图/文本列表）与 Plan/Blob 解析；本报告“Compiler 仍拒绝 data_ref”的边界仅对应 5.12 步骤，正式 Compiler 现对已声明数据集模板展开，未声明模板或未解析快照仍失败关闭。
>
> 进一步进展：任务 5.14 已实现 Component Detach 预览与原生固化，Slot/Data 手工锁会被移除并作为损失展示；旧 Revision 保留原组件与锁。
>
> 覆盖进展：任务 5.15 已加入 `manual_override` 与 E1/E2 Editability 声明；Slot 锁保护被覆盖属性，Slot 更新若会改变被覆盖属性则拒绝。

## 实现

- [project.rs](../contracts/autov-contracts/src/project.rs)：
  - 新增 `CompositionCommand::SetComponentSlot { instance_id, slot_name, value }`；
  - 新增 `CompositionCommand::SetComponentDataRef { instance_id, data_ref }`，支持设置或清空数据引用；
  - 命令进入既有命令摘要、幂等、CAS 与 Revision 原子批次。
- [composition.rs](../contracts/autov-contracts/src/composition.rs)：
  - `COMPOSITION_SCHEMA_VERSION = 3`，保留 v1/v2 读取；
  - `ManualLock` 增加可选 `component_instance_id` 与 `slot_name`；
  - `LockedProperty` 增加 `ComponentSlot` 与 `ComponentData`；
  - `ManualLock::identity_key` 区分组件实例与 Slot，支持重复锁检测与命令变更对象；
  - 校验组件锁必须指向固定 Composition 内的实例，Scene 必须与实例一致；Slot 锁必须有合法 Slot 名，Data 锁不得带 Slot 名；原生锁不得夹带组件目标；
  - v1 不能携带组件实例或组件锁；v2 可以携带组件实例，但不能携带组件级手工锁；旧快照迁移到 v3 为无损版本升级。
- [commands.rs](../components/autov-core/src/commands.rs)：
  - 应用命令前先把 v1/v2 基础快照迁移到当前版本，再执行命令；这使旧 Revision 可在后续命令中升级并接受组件编辑；
  - 实现 Slot 更新、data_ref 更新、Slot 锁/Data 锁检查；锁冲突返回结构化 `component_slot_locked` / `component_data_locked`；
  - `SetComponentSlot` 写入 `slot_values`，`SetComponentDataRef` 写入或清空 `data_ref`；变更对象分别记录 `component_slot` 与 `component_data`。
- [component_packs.rs](../components/autov-core/src/component_packs.rs)：
  - 命令批次应用后，对整个结果 Composition 校验所有组件实例及组件级手工锁；
  - 校验 Slot 锁引用已注册 Pack 内存在的 Slot；
  - 生产计划读取 Pack 时同样校验组件锁，避免绕过应用层的无效锁进入编译；
  - 批次可先实例化再编辑同一组件，不再只检查单条 `InstantiateComponent`。
- [project.rs](../components/autov-core/src/project.rs)：
  - `apply_commands`、`adopt_prepared_artifacts` 在纯命令应用后做组件状态与锁校验；
  - 项目初始化继续按固定 Revision 校验组件实例和锁；
  - `record_content_usage` 继续记录组件 `data_ref`/Slot Asset 使用，错误资产会导致事务回滚。
- 未新增 SQLite 表、Host API、独立服务、执行器或第二事实来源；SQLite Schema 仍为 v15，Host 协议仍为 3。

## 验证

- [composition_contract.rs](../contracts/autov-contracts/tests/composition_contract.rs)：**11 项通过**，新增 v2→v3 有组件迁移、v2 夹带组件锁拒绝、组件 Slot/Data 锁目标与 Scene/Slot/原生锁校验、不同 Slot 锁区分、重复锁拒绝。
- [commands_contract.rs](../components/autov-core/tests/commands_contract.rs)：**9 项通过**，新增 Slot/data_ref 更新、未知实例拒绝、Slot/Data 锁阻止更新、解锁后继续编辑、非法锁目标拒绝、旧 Composition 升级后接受组件命令。
- [component_pack_contract.rs（应用）](../apps/autov-app/tests/component_pack_contract.rs)：**5 项通过**，新增“同批实例化并编辑 Slot”、编译展开使用更新后的 Slot、未知 Slot/类型/范围拒绝、未知 Slot 锁拒绝、Slot/Data 锁冲突、Dataset 引用与错误资产类型拒绝、失败后 head 不变。
- 全量串行测试：**292 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 SQLite Schema v15、29 张表、Composition Schema v3、10 个 Repository、7 个版本面、5 个手动检查点、91 个生产 Rust 文件、498 个文本文件、129 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **812 links / 0 broken**。

## 边界

- 5.5 仍未完成：`data_ref` 数据集行映射/图表算子、人工子对象覆盖、style/animation intent、Detach、参数更新冲突的自动重映射、2.5D 与完整 E1/E2/E3 损失确认未实现。
- 5.6 仍未完成：Template/Brand/ScenarioKit 加载器、升级 diff/迁移、Pack 资产全量校验、许可/SBOM/安装审计未实现。
- 13.1 仍未完成：Host 语义目标查询、Compiler 语义目标解析与 Model 实体未接入。
- `SetComponentDataRef` 可以设置/清空数据集引用；在本报告步骤（5.12）时 Compiler 仍对 `data_ref` 返回 `component_data_binding_unavailable`，后续 5.13 已支持受控柱状图/文本列表模板，未绑定模板或未解析快照仍显式拒绝。
- `SetComponentSlot` 只更新 Slot 值，不自动将值标记为人工锁；人工锁必须通过既有 `AddManualLock` / `RemoveManualLock` 显式创建或移除。该显式步骤与既有原生对象的锁语义一致。
- 模板 Slot 仍要求可选 Slot 有默认值才能绑定；本次未改变该约束，也未增加任意表达式或脚本。
- 没有新增任意 Slot 删除命令；必填 Slot 继续保持存在或使用已注册默认值。

## 架构漂移自查

1. 架构偏移：未新增架构层、核心组件、Runtime、数据库或独立服务；锁仍位于 Composition IR 的 ManualLocks，不新建第二锁库。
2. 职责越界：Component Pack 结构校验归 Content/合同；Slot 命令由 Composition 纯命令执行；应用用例只做已注册 Pack 与权限域内的组合校验；Compiler 只做纯展开。
3. 状态双写：锁和 Slot 值均只有一个权威字段；不新增派生可写树、标签库或第二语义事实。
4. 循环/反向依赖：未改变依赖方向；应用层经公开契约和 Repository 端口读取 Pack。
5. 重复实现：复用既有 `ManualLock`、`ApplyCommands`、CAS/幂等、`ComponentPackManifest::validate_instance` 和模板展开；未建立第二套参数系统。
6. 过度设计：只加入最小 Slot/data 更新与组件锁规则，未引入表达式、自动冲突求解或通用覆盖引擎。
7. 技术路线变化：无新增依赖、渲染器、模型或存储引擎。
8. 边界与证据：任务 5.12、Composition v3 迁移 fixture、命令/合同/集成测试与报告同步；5.5/5.6/13.1 保持未勾选。
