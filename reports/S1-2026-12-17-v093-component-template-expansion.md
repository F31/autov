# S1 证据：Component Pack 声明式模板与 Compiler 展开

> 日期：2026-12-17（UTC+08:00）
> 范围：在不引入任意脚本、数据行映射、升级迁移或 2.5D 的前提下，为 Reviewed Component Pack v2 增加受控 Layer/动画/Slot 绑定模板，并在 Compiler 中确定性展开为派生 RenderSpec 原生层。
> 结论：Component Pack schema v2 模板、Slot/默认值解析、父子与动画校验、层/动画 ID 生成、Compiler 展开与生产计划资产校验已实现；缺失 Pack、无模板 v1 Pack、`data_ref` 数据集绑定、非法模板和层 ID 碰撞均显式拒绝。任务 5.11 已勾选；5.5、5.6 与 13.1 仍未完成。
>
> 后续进展：任务 5.12 已加入组件 Slot/Data 参数更新命令与组件级手工锁，并将 Composition Schema 升级到 v3；本报告中的“Composition Schema v2”与“未改 Schema”描述仅对应 5.11 步骤。data_ref 数据集绑定在这种情况下可能由参数编辑设置，但 Compiler 仍显式拒绝未实现的数据行映射。
>
> 进一步进展：任务 5.13 已实现固定 DatasetSnapshot 的柱状图/文本列表模板与 Plan/Blob 解析；Compiler 现对受控数据集模板确定性展开，未绑定模板的 data_ref 仍显式拒绝。

## 实现

- [component_template.rs](../contracts/autov-contracts/src/component_template.rs)：
  - 受控文本/矩形/图片 Layer 模板与数值动画模板；
  - Text/Number/Asset Slot 绑定、默认值、父子结构、动画目标与 keyframe 顺序校验；
  - 绑定 Slot 必须存在且类型一致；可选 Slot 无默认值时不能作为模板绑定；
  - 模板不包含脚本、表达式、网络或任意代码。
- [component_pack.rs](../contracts/autov-contracts/src/component_pack.rs)：
  - `COMPONENT_PACK_SCHEMA_VERSION = 2`，新增 `ComponentDefinition.template`；
  - schema v1 清单仍可读取，但不得携带模板；v2 要求模板并与 stable subobjects 一致；
  - 旧 v1 清单 JSON 省略空模板字段，保持原有 canonical hash 计算形状；
  - manifest canonical hash 覆盖组件模板与动画声明。
- [component_expand.rs](../components/autov-core/src/component_expand.rs)：
  - 从固定 Revision、实例与已注册 Pack 生成原生 Layer/Animation；
  - 解析实例 Slot、默认值、父子关系与动画值；
  - 派生 Layer/Animation ID 由 instance/subobject（及 property）哈希稳定生成，并检测跨 Composition 碰撞；
  - 源 Composition 不修改，输出清除 ComponentInstance 并返回使用的 Pack 哈希；
  - `data_ref` 数据集绑定与无模板 Pack 显式拒绝，不静默忽略。
- [compiler.rs](../components/autov-core/src/compiler.rs)：
  - 新增 `compile_production_with_packs`；无 Pack 的 `compile_production` 保留为显式失败入口；
  - 展开后的派生 Composition 写入 RenderSpec，不再把 ComponentInstance 送入渲染器；
  - 使用 Pack canonical hash 作为 Plan 输入依赖。
- [plan.rs](../components/autov-core/src/plan.rs)：
  - 从 Content 读取 fixed Revision 使用的已注册 Pack；
  - 编译后对实际展开的 RenderSpec Composition 校验图片资产/表示，再持久化 Plan；
  - 计划仅含唯一派生图与 Pack/字体依赖。
- Renderer 保留对未展开 RenderSpec 的防御性 `UnsupportedOperation` 拒绝；正式 Compiler 已在生成 RenderSpec 前完成展开，未接直连 RenderSpec 旁路。
- 未新增依赖、SQLite 表或 Schema 迁移、Host 协议版本或独立服务。

## 验证

- [component_pack_contract.rs](../contracts/autov-contracts/tests/component_pack_contract.rs)：**6 项通过**，新增模板结构与旧 schema 兼容、父子/循环、Slot 绑定、动画目标与 keyframe 校验。
- [component_expand_contract.rs](../components/autov-core/tests/component_expand_contract.rs)：**4 项通过**，覆盖显式/默认 Slot、父子关系、动画、Pack 哈希依赖、生成层碰撞、缺失 Pack/旧 Pack/`data_ref` 拒绝。
- [compiler_contract.rs](../components/autov-core/tests/compiler_contract.rs)：**5 项通过**，覆盖未提供 Pack 的拒绝与 Compiler 展开后 RenderSpec 无组件、包含派生层并记录 Pack 哈希。
- [component_pack_contract.rs（应用）](../apps/autov-app/tests/component_pack_contract.rs)：**4 项通过**，新增受信任注册后生产计划展开的集成验证。
- 全量串行测试：**284 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 29 张 SQLite 表、10 个 Repository、7 个版本面、5 个手动检查点、91 个生产 Rust 文件、493 个文本文件、129 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **799 links / 0 broken**。

## 边界

- 5.5 仍未完成：`data_ref` 数据集行映射、人工覆盖、style/animation intent、参数更新命令、Detach 与 2.5D 渲染未实现。
- 5.6 仍未完成：Template/Brand/ScenarioKit 加载器、完整许可/SBOM/安装审计、升级 diff、显式迁移、Pack 资产全量校验与旧 Pack 升级流程未实现。
- 13.1 仍未完成：Host 语义目标查询、Compiler 语义目标固定解析和 Model 实体仍未接入；当前展开只按固定实例的模板与 Slot 进行。
- 模板仅使用现有 Text/Rect/Image Layer 与数值动画子集；没有任意表达式、脚本、网络、数据集行重复、图表算子或 v1 模板自动补全。
- Component template 引用的字体仍需调用方在 RenderSpec.fonts 中登记；图片资产表示由计划阶段验证，缺失则拒绝而不是伪造素材。
- `data_ref` 或旧 v1 Pack 会返回明确缺口，不会被静默忽略；Renderer 仍拒绝未经 Compiler 展开的 ComponentInstance。
- 本轮不改变 SQLite Schema v15、Host 协议 3 或 Composition Schema v2。

## 架构漂移自查

1. 架构偏移：未新增架构层、核心组件、Runtime、数据库或独立服务；展开置于纯 Core/Compiler 内。
2. 职责越界：Pack 注册仍归 Content 受信任通道；Compiler 只做确定性展开，Renderer 不解释 Pack 或读取 DB。
3. 状态双写：Revision 只保存 ComponentInstance；派生 Layer/Animation 仅存在于编译输出 RenderSpec，未写入新的权威字段。
4. 循环/反向依赖：仅保留既有 contracts → core/provider 方向；无跨组件私有表访问。
5. 重复实现：复用现有 Layer/Animation/RenderSpec 合同与 `compile_production` 主体；未建第二渲染器或第二展开路径。
6. 过度设计：仅实现当前审核模板所需的受限 Layer/Slot/数值动画子集，未引入通用表达式语言或数据集算子引擎。
7. 技术路线变化：无新增依赖、渲染器、3D 后端或模型路线。
8. 边界与证据：范围保持 Base 5.5/6.1 子集；任务、ADR、模板合同、Compiler 测试与报告同步；5.5/5.6/13.1 保持未勾选。
