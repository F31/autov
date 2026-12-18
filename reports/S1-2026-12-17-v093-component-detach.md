# S1 证据：Component Detach 预览、损失报告与原生固化

> 日期：2026-12-17（UTC+08:00）
> 范围：为 ComponentInstance 实现受控 `DetachComponent`：先预览将生成的原生层/动画与损失，确认后以新 Revision 固化；旧 Revision 保留组件、Pack 版本与数据绑定，并可继续独立展开。不实现人工子对象覆盖、style/animation intent、2.5D 或 Pack 升级迁移。
> 结论：Detach 预览、损失清单、预览哈希确认、固定 Pack/数据集上下文、原生层/动画固化、组件级手工锁移除与旧 Revision 保留已实现；任务 5.14 已勾选；5.5、5.6 与 13.1 仍未完成。
>
> 后续进展：任务 5.15 已加入 `manual_override` 与 E1/E2 Editability 声明；Detach 会固化人工覆盖并新增 `ManualOverrides` 损失。当时 style_override、animation_intent、覆盖属性独立锁与 2.5D 仍未实现。
>
> 进一步进展：任务 5.16 已加入组件级样式覆盖与 animation intent；Detach 新增 `StyleOverride`/`AnimationIntent` 损失，并将选择的样式与生效动画固化到原生层/动画。覆盖属性独立锁与 2.5D 仍未实现。

## 实现

- [component_detach.rs（合同）](../contracts/autov-contracts/src/component_detach.rs)：
  - 新增 `ComponentDetachPreview`、`ComponentDetachLoss` 与损失类型；
  - 预览包含固定实例、派生原生层、派生动画、将移除的组件级手工锁、损失清单与 `preview_hash`。
- [project.rs（合同）](../contracts/autov-contracts/src/project.rs)：
  - `CompositionCommand` 新增 `DetachComponent { instance_id, preview_hash }`；
  - 命令携带确认时的预览哈希，避免未确认或基于旧状态提交。
- [component_detach.rs（核心）](../components/autov-core/src/component_detach.rs)：
  - `preview_component_detach` 基于固定 Revision、已注册 Pack 与已解析数据集，复用 Compiler 展开生成目标实例的原生层/动画；
  - 仅固化目标组件：从原 Composition 构造单组件子集，与原生层 ID 对比后提取派生对象；不改写预览前的 Revision；
  - 生成确定性损失清单：Slot 参数固化、Dataset 绑定冻结、Pack 版本/哈希失去跟踪、稳定子对象映射失效、组件级手工锁移除；
  - 预览哈希由 canonical 序列化的实例、派生层、动画、移除锁与损失计算；
  - `detach_component_in_composition` 验证预览哈希，移除目标组件及其组件级锁，追加派生层/动画，并返回 changed objects；
  - 预览哈希过期返回结构化 `component_detach_preview_stale`；
  - `preview_component_detach_for_revision` 作为只读 Host 用例，校验 Revision、实例、Pack 与目标数据集快照。
- [component_packs.rs](../components/autov-core/src/component_packs.rs)：
  - 新增按 pack pin 加载清单的 `manifests_for_pins`；
  - 抽取共享的 `resolve_dataset_snapshots`，复用到 Plan 与 Detach 上下文解析；沿用 DatasetAsset、哈希、Original/Mezzanine、缺失/损坏 Blob 的失败关闭规则。
- [commands.rs](../components/autov-core/src/commands.rs)：
  - 新增带 Pack/数据集上下文的 `apply_composition_commands_with_context`；
  - `DetachComponent` 在该上下文中执行；无上下文时保持失败关闭；
  - 原有普通命令保持原纯命令语义；变更对象记录组件移除、派生层、派生动画与移除的组件锁。
- [project.rs（应用用例）](../components/autov-core/src/project.rs)：
  - 新增 `apply_commands_with_blobs`，只在命令包含 Detach 时解析上下文；
  - 上下文覆盖 base Revision 的组件、同批 `InstantiateComponent` 与 `SetComponentDataRef` 的 Pack/数据集，支持同一批次先改参数再 Detach；
  - 保持 CAS、幂等、Revision 唯一创作事实、Content 使用登记和事务回滚；
  - 普通 `apply_commands` 保持无 Blob 入口；Detach 通过 Host ApplyCommands 路径获得 Blob 上下文；
  - `AdoptPreparedArtifacts` 明确拒绝 Detach（`detach_requires_apply_commands`），不把 Detach 混入产物采用批次。
- [api.rs（Host）](../contracts/autov-contracts/src/api.rs)、[service.rs](../apps/autov-app/src/service.rs)：
  - Host API 协议版本升级到 **4**；
  - 新增只读 `PreviewComponentDetach` 请求/响应；
  - ApplyCommands 注入受管 BlobStore；
  - 预览不写项目、不写 Revision、不执行收费/外部操作。
- 未新增 SQLite 表、服务、执行器或第二事实来源；SQLite 仍为 v15，Composition Schema 仍为 v3，Component Pack Schema 仍为 v3。

## 验证

- [component_detach_contract.rs](../components/autov-core/tests/component_detach_contract.rs)：**4 项通过**，覆盖预览不改写 Revision、派生层/动画与损失清单、确定性预览哈希、确认后固化、组件锁移除、过期预览拒绝、缺少 Pack 上下文拒绝、数据集绑定 Detach 与损失报告。
- [component_pack_contract.rs（应用）](../apps/autov-app/tests/component_pack_contract.rs)：**8 项通过**，新增 Host 预览/确认/ApplyCommands Detach、旧 Revision 保留且仍可生产展开、组件级锁清理、Dataset 绑定冻结、Adopt 路径拒绝 Detach。
- 全量串行测试：**307 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 **29 张 SQLite 表、10 个 Repository、7 个版本面、5 个手动检查点、93 个生产 Rust 文件、506 个文本文件、129 个依赖包**。OpenSpec strict **8/8**，文档链接 **865 links / 0 broken**；任务 **5.14** 已勾选，Base **49/106**，总体 **49/200**。

## 边界

- 5.5 仍未完成：人工子对象覆盖、style override、animation intent、2.5D、完整 E1/E2/E3 编辑能力矩阵与数据集交互编辑未实现。
- 5.6 仍未完成：Template/Brand/ScenarioKit 加载器、升级 diff/迁移、完整许可/SBOM/安装审计未实现。
- 13.1 仍未完成：Host 语义目标查询、Compiler 语义目标固定解析与 Model 实体未接入。
- Detach 只固化当前固定模板/数据快照的展开结果；之后的数据更新、Pack 升级或参数变化不会自动应用，旧 Revision 仍可保留参数化关系并独立展开。
- Detach 移除目标组件的 Slot/Data 手工锁；旧 Revision 的锁仍在，新 Revision 需要以其原生层/属性手工锁重新表达保护意图。
- Detach 不做 E1→E3 之外的自动转换，不提供“恢复组件”隐藏旁路；需要参数化关系时应保留或复制旧 Revision，再重新实例化。
- 预览哈希绑定固定实例与派生结果；同一 base Revision 但目标槽值、数据集或层碰撞变化会使预览过期，必须重新预览后再确认。
- 未做真实 Skia 成片/性能验收，也不宣称完整 E1/E2/E3 编辑能力已交付。

## 架构漂移自查

1. 架构偏移：未新增架构层、核心组件、Runtime、数据库或独立服务；Detach 在既有 Composition 命令、Revision 与 Host UseCase 内完成。
2. 职责越界：预览与损失计算在 Core 纯逻辑；应用用例读取固定 Pack/数据集并事务提交；Renderer 不解释 Detach 或读取数据库；Adopt 路径明确拒绝。
3. 状态双写：旧 Revision 保留组件与参数化事实，新 Revision 只保存原生层/动画；没有同时保存可独立修改的展开树。
4. 循环/反向依赖：上下文经既有 Repository/BlobStore 端口解析；未直接访问他者私有表或 UI 状态。
5. 重复实现：复用 Compiler 的模板与数据集展开、Pack 校验、Content 哈希、Revision CAS/幂等与变更对象格式；未建立第二 Detach 展开器。
6. 过度设计：预览只输出当前可固化对象与明确损失，不引入通用可编辑性引擎、隐藏恢复路径或任意迁移算子。
7. 技术路线变化：无新增依赖、渲染器、数据库或模型；Host 协议因只读预览请求升级到 4。
8. 边界与证据：任务 5.14、命令/核心/应用测试、损失清单与报告同步；5.5/5.6/13.1 保持未勾选，旧 Revision 保留可展开行为。
