# S1 证据：Component 数据绑定与受控数据集展开

> 日期：2026-12-17（UTC+08:00）
> 范围：让 Component Pack 的固定实例通过 `data_ref` 绑定不可变 DatasetSnapshot，并按受控柱状图/文本列表模板展开为派生原生层；不实现表达式、任意表格算子、排序策略、Detach、人工覆盖或 2.5D。
> 结论：DatasetSnapshot 校验、Component Pack schema v3 数据集模板、确定性行映射与稳定键派生层 ID、Compiler 数据集哈希依赖、Plan 的 Blob 校验读取与缺失失败均已实现。任务 5.13 已勾选；5.5、5.6 与 13.1 仍未完成。
>
> 后续进展：任务 5.14 已加入 Component Detach 预览/损失报告与原生固化；数据集绑定可以随组件 Detach 冻结为原生层，旧 Revision 保留数据绑定并可继续展开。Detach 不实现数据集交互编辑、人工子对象覆盖或 2.5D。
>
> 进一步进展：任务 5.15 已加入静态子对象人工覆盖与 E1/E2 Editability 声明；Dataset 行仍不可覆盖，Slot 更新与覆盖冲突会结构化拒绝。

## 实现

- [content.rs](../contracts/autov-contracts/src/content.rs)：
  - 新增 DatasetSnapshot 版本、快照、单元格文本与稳定键上限；
  - `DatasetSnapshot::validate` 校验 report、行数、列集合、值类型、稳定键唯一/非空、必需值、有限数、文本上限与未解决诊断；
  - 不改变 SQLite Schema 或 DatasetSnapshot 持久化版本（仍为 1）。
- [component_template.rs](../contracts/autov-contracts/src/component_template.rs)：
  - `ComponentTemplate` 增加可选 `dataset` 声明；
  - 仅允许两种受控绑定：`bar_chart` 与 `text_list`；
  - 声明稳定键列、值/文本列、单位、行数上限、派生基础子对象、几何/样式；
  - 数据集基础子对象计入模板与 `stable_subobjects` 匹配；数据集行不允许静态动画目标；
  - 模板仍不含脚本、表达式、网络、任意代码或行级递归。
- [component_pack.rs](../contracts/autov-contracts/src/component_pack.rs)：
  - `COMPONENT_PACK_SCHEMA_VERSION = 3`；v1/v2 清单保持可读；
  - v1 不允许模板，v2 允许模板但禁止数据集绑定，v3 允许受控数据集绑定；
  - 数据集模板进入 Pack canonical hash；v2 无数据集时序列化形状保持省略，减少历史 Pack 身份漂移；
  - 保留 `LEGACY_COMPONENT_PACK_SCHEMA_VERSION` 与 `LEGACY_COMPONENT_PACK_SCHEMA_VERSION_V2`。
- [component_expand.rs](../components/autov-core/src/component_expand.rs)：
  - 接收调用方已解析的 `BTreeMap<ContentHash, DatasetSnapshot>`，不读取磁盘、数据库或最新版本；
  - 实例缺 `data_ref`、模板无数据集绑定、快照未解析、键/列/单位/行数/文本/负数非法均显式拒绝；
  - 柱状图按快照行顺序生成 Rect 与可选 Text 标签；以明确零基线按最大非负值归一化柱高，不伪造或截断数据；
  - 文本列表按快照顺序生成每行 Text；
  - 派生 Layer ID 由 instance/subobject/稳定键哈希得到，行重排或删行不重编号剩余项；
  - 所有派生层检查与既有层 ID 碰撞；数据集引用哈希写入 `ExpandedComposition.dataset_hashes`。
- [compiler.rs](../components/autov-core/src/compiler.rs)：
  - 生产编译器接收已解析数据集快照；
  - 将数据集哈希以 `component-dataset:<asset_id>@<hash>` 写入 Plan 的 `input_asset_hashes`；
  - Compiler 仍保持纯计算：不访问存储、网络、Provider 或执行 Pack 代码。
- [plan.rs](../components/autov-core/src/plan.rs)：
  - 生产计划用例通过 `BlobStore` 端口读取固定 Revision 的 `data_ref` 快照；
  - 校验 Asset 存在、哈希匹配、种类为 DatasetAsset、表示类型为 Original/Mezzanine；
  - 解析并校验 DatasetSnapshot；缺失、损坏或超限的 Blob 失败关闭；
  - 把已解析数据集交给 Compiler，随后按展开后的 RenderSpec 校验图片表示；
  - 数据集哈希进入 Plan 输入依赖，现有 retention 逻辑会保留对应内容哈希。
- [ports.rs](../contracts/autov-contracts/src/ports.rs)、[blob.rs](../storage/autov-infra/src/blob.rs)：
  - BlobStore 增加带最大字节数、内容地址校验的读取端口；
  - 缺失返回 `BlobMissing`，篡改返回 `BlobCorrupt`，超限返回 `ValidationFailed`；
  - Host 服务创建生产计划时注入受管 BlobStore。
- 未新增 SQLite 表、Host API 协议版本、独立服务或数据库事实；SQLite 仍为 v15，Host 协议仍为 3，Composition Schema 仍为 v3。

## 验证

- [content_contract.rs](../contracts/autov-contracts/tests/content_contract.rs)：**9 项通过**，新增 DatasetSnapshot 有效/版本/行数/多余列/必需值/类型/重复键/超长文本/未解决诊断校验。
- [component_pack_contract.rs](../contracts/autov-contracts/tests/component_pack_contract.rs)：**7 项通过**，新增数据集模板、v2 兼容、数据集哈希、子对象/行数/几何/列引用/数据集动画拒绝校验。
- [component_expand_contract.rs](../components/autov-core/tests/component_expand_contract.rs)：**8 项通过**，覆盖柱状图高度/零基线/标签、快照顺序文本列表、稳定键层 ID（重排与删行）、数据集哈希、缺失输入/键/单位/行数/列/类型/负值/超长文本/缺失值/重复键与层 ID 碰撞拒绝。
- [compiler_contract.rs](../components/autov-core/tests/compiler_contract.rs)：**6 项通过**，新增数据集实例编译为派生层、ComponentInstance 清空与数据集哈希进入 Plan 输入。
- [blob_store.rs](../storage/autov-infra/tests/blob_store.rs)：**11 项通过**，新增已验证读取、大小限制、缺失与篡改失败。
- [component_pack_contract.rs（应用）](../apps/autov-app/tests/component_pack_contract.rs)：**7 项通过**，新增真实 BlobStore/Asset/Representation 路径的生产计划数据集展开与依赖记录，以及缺失快照 Blob 的失败关闭。
- 全量串行测试：**302 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 **29 张 SQLite 表、10 个 Repository、7 个版本面、5 个手动检查点、91 个生产 Rust 文件、499 个文本文件、129 个依赖包**。OpenSpec strict **8/8**，文档链接 **837 links / 0 broken**；任务 **5.13** 已勾选，Base **48/105**，总体 **48/199**。

## 边界

- 5.5 仍未完成：人工子对象覆盖、style/animation intent、Detach、2.5D、完整 E1/E2/E3 损失确认与数据集行级交互编辑未实现。
- 5.6 仍未完成：Template/Brand/ScenarioKit 加载器、升级 diff/迁移、完整许可/SBOM/安装审计与 Pack 资产全量校验未实现。
- 13.1 仍未完成：Host 语义目标查询、Compiler 语义目标固定解析与 Model 实体未接入。
- 数据集模板仅支持柱状图与文本列表；不支持折线图、任意图表算子、排序/聚合、图片/资产列、行级动画或任意表达式。
- 行顺序沿用快照顺序；行数超过声明的 `max_rows`（上限 64）显式拒绝，不静默截断；柱状图拒绝负值与非法单位，柱高按最大非负值归一化且不做裁剪。
- 稳定键决定派生子对象 ID；重复键拒绝，删行/重排不会重编号剩余项。数据集基础子对象是派生层组，不是逐行可独立语义寻址的目标，也不支持动画。
- `data_ref` 仍绑定 Content 中固定 Asset/Representation；缺失或损坏快照不会被 Compiler 猜补。`Detach`、人工覆盖与 2.5D 不在此切片。
- Pack schema v2 清单仍可注册/展开其无数据集模板，但需要数据集绑定必须使用 v3 清单；旧 v1 仍需升级到带模板的版本。

## 架构漂移自查

1. 架构偏移：未新增架构层、核心组件、Runtime、数据库或独立服务；数据集模板属于既有 Component Pack 声明，快照解析属于既有 Plan 用例。
2. 职责越界：Content 持有不可变快照与资产表示；Plan 用例负责组合读取与授权域内校验；Compiler 保持纯计算；Renderer 不读取 Pack/数据集或数据库。
3. 状态双写：数据集仍只有 Content Blob 与 Asset 记录；Composition 只存 `data_ref`；派生层与哈希只在编译结果中。
4. 循环/反向依赖：仅使用既有 Repository/BlobStore 端口；未直接访问他者私有表或存储实现。
5. 重复实现：复用既有 Layer/Animation/RenderSpec、Pack 哈希依赖、Blob 内容寻址与 retention 输入哈希机制；未建第二渲染路径。
6. 过度设计：只实现两种受控内建算子与固定布局，未引入表达式语言、通用算子树或数据动画引擎。
7. 技术路线变化：无新增依赖、渲染器、数据库或模型路线；仅扩展 BlobStore 读取端口与 Pack schema v3。
8. 边界与证据：任务 5.13、Pack/Content/展开/Compiler/Blob/应用测试与报告同步；5.5/5.6/13.1 保持未勾选。
