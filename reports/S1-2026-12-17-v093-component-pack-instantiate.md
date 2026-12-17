# S1 证据：Reviewed Component Pack 注册与 InstantiateComponent

> 日期：2026-12-17（UTC+08:00）
> 范围：为 ComponentInstance 准备可审核的 Component Pack 清单、Slot Schema、Content 受信任注册与受控实例化命令，不实现 Template/Brand/ScenarioKit、升级迁移、展开渲染或 2.5D。
> 结论：Reviewed Component Pack 最小清单、Content 不可变注册、Host/CLI 受信任通道与 `InstantiateComponent` 命令已实现；未注册 Pack、同版本内容变化、非法 Slot 与错误 Dataset 引用均被拒绝，Revision 不部分写入。任务 5.10 已勾选；5.5、5.6 与 13.1 仍未完成。
>
> 后续进展：任务 5.11 已实现 Component Pack schema v2 模板和 Compiler 确定性展开；本报告中“Compiler/Renderer 仍拒绝非空组件”的边界仅描述 5.10 当时状态，正式 Compiler 现会展开已注册模板，Renderer 对未展开 RenderSpec 的防御性拒绝保留。
>
> 进一步进展：任务 5.12 已增加 `SetComponentSlot`/`SetComponentDataRef` 与组件级手工锁，Composition Schema 升级为 v3；已注册 Pack 的 Slot Schema 在参数更新时继续参与校验。
>
> 数据集进展：任务 5.13 已将 Pack schema 升级到 v3 并加入柱状图/文本列表数据集模板；v2 清单仍可读取但不能携带数据集绑定。

## 实现

- [component_pack.rs](../contracts/autov-contracts/src/component_pack.rs)：
  - `ComponentPackManifest` 声明 schema version、Pack id/version、`ComponentPackLicense`、允许特性、Component 定义、稳定子对象、语义声明与 Slot Schema；
  - Slot Schema 支持 Text/Number/Boolean/Asset、必填、最大文本、数值范围/单位与默认值；
  - `ComponentPackManifest::content_hash` 使用 canonical JSON 计算清单哈希，作为 Pack 版本固定身份；
  - `RegisteredComponentPack` 记录清单、哈希、review_ref 与注册时间，并校验三者一致；
  - `build_component_instance` 与 `validate_instance` 校验实例 Pack 版本/hash、组件、稳定子对象与全部 Slot；
  - `semantic_manifest` 将完整清单投影为既有 `ComponentPackSemanticManifest`，复用语义声明源。
- [semantic_source.rs](../contracts/autov-contracts/src/semantic_source.rs)：抽出共享 `validate_component_semantics`，完整 Pack 清单与旧语义视图使用同一规则集。
- [component_packs.rs](../components/autov-core/src/component_packs.rs)：
  - `register_component_pack` 事务内登记不可变版本；相同内容幂等，相同版本不同内容返回 `AlreadyExists`；
  - `get/list` 提供 Content 查询；
  - `validate_component_commands` / `validate_composition_instances` 在 `apply_commands`、`adopt_prepared_artifacts` 与项目初始化时对照已注册 Pack 校验；未注册返回 `MissingInput`。
- [project.rs](../components/autov-core/src/project.rs)：
  - `InstantiateComponent { instance }` 写入 Composition v2；
  - 组件 `data_ref` 必须是 DatasetAsset；显式 Slot Asset 引用与 `data_ref` 都会校验存在/hash 并登记 `AssetUsage`；
  - 项目初始组合中的组件实例同样要求已注册 Pack，其资产引用也经同一校验与使用登记，不能绕过命令校验。
- [component.rs](../contracts/autov-contracts/src/component.rs) / [composition.rs](../contracts/autov-contracts/src/composition.rs)：新增结构校验与旧 v1 Composition 兼容继续保留；Compiler/2D Renderer 对未展开组件仍显式失败关闭。
- [schema.rs](../storage/autov-infra/src/schema.rs) / [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs)：
  - SQLite Schema v15 新增 `content_component_packs`，`ContentRepository` 拥有不可变 Pack 记录；
  - 读取时重验 manifest 与哈希；存储篡改作为数据库损坏拒绝。
- [api.rs](../contracts/autov-contracts/src/api.rs) / [service.rs](../apps/autov-app/src/service.rs)：
  - Host API 协议版本 3；新增 `RegisterComponentPack`（受信任本地通道）与只读 `GetComponentPack` / `ListComponentPacks`；
  - CLI：`autov-approve component-pack-register --path <json> --review-ref <ref>` 与 `autov component-pack list|get`。
- 未新增依赖包、执行器、网络入口、独立服务或第二事实来源。`content_component_packs` 是 Content 的不可变 Pack 记录；Composition 仍只保存实例 Pin。

## 验证

- [component_pack_contract.rs](../contracts/autov-contracts/tests/component_pack_contract.rs)：**5 项通过**，覆盖清单序列化/哈希确定性、语义视图投影、Slot 正向/负向、实例 Pack/子对象绑定、许可/特性/语义校验、注册记录篡改。
- [host_api_contract.rs](../contracts/autov-contracts/tests/host_api_contract.rs)：Host 请求往返新增 Component Pack 注册/get/list；原响应往返覆盖新响应变体。
- [component_pack_contract.rs（应用）](../apps/autov-app/tests/component_pack_contract.rs)：**3 项通过**，覆盖受信任注册/拒绝未受信任、列表/查询、同版本不可变、非法 Slot、未注册 Pack、正确/错误 Dataset 引用、资产使用登记与项目初始组合注册要求。
- [commands_contract.rs](../components/autov-core/tests/commands_contract.rs)：**5 项通过**，覆盖 InstantiateComponent 添加、变更对象与重复 id 拒绝。
- [sqlite_storage.rs](../storage/autov-infra/tests/sqlite_storage.rs)：**20 项通过**，新增 Pack 持久化往返与存储篡改拒绝。
- 全量串行测试：**277 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 29 张 SQLite 表、10 个 Repository、7 个版本面、5 个手动检查点、89 个生产 Rust 文件、489 个文本文件、129 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **776 links / 0 broken**。

## 边界

- 5.5 仍未完成：没有人工覆盖、style/animation intent、Detach、组件参数更新和 2.5D 渲染。
- 5.6 仍未完成：Template/Brand/ScenarioKit 包加载器、完整许可/SBOM/安装审计、升级 diff、显式迁移与旧 Pack 升级流程未实现。
- 13.1 仍未完成：没有 Host 语义目标查询、Compiler 对组件/组的固定解析或 Model 实体；组件语义归属仍只在纯合同/Composition 校验层。
- Pack 哈希覆盖声明式 manifest；不证明外部资产/模板字节存在，也不构成签名、来源或安全审核证明。`review_ref` 由受信任通道操作员提供，安装签名/SBOM/供应链检查仍属于 5.6/8.5/12.4。
- `InstantiateComponent` 只创建可编辑 IR 实例；Compiler 与 Renderer 仍以 `UnsupportedOperation` 拒绝非空组件，未宣称可成片。

## 架构漂移自查

1. 架构偏移：未新增架构层、核心组件、Runtime、工作流引擎或独立服务；新增表属于设计中的 Content 包登记。
2. 职责越界：Pack 清单与注册归 Content；实例归 Composition；命令校验在 Application UseCase；Compiler/Renderer 未承担安装或审核。
3. 状态双写：Hash/版本/实例 Pin 单主，注册记录不可变；没有第二语义库或可写展开树。
4. 循环/反向依赖：仅 contracts → core → infra/app 的既有方向；无新增跨组件私有表访问。
5. 重复实现：复用现有 `SemanticTargetDeclaration`、`ComponentInstance`、ContentRepository 与受信任通道；未建第二解析器或第二 Host。
6. 过度设计：仅实现清单、注册、查询、校验与最小 Slot Schema，未预建 Template/Brand/ScenarioKit 或升级引擎。
7. 技术路线变化：无新增加密/网络/渲染/Agent 路线或依赖。
8. 边界与证据：保持 Base 5.5/5.6 子集；任务、ADR、Schema v15 迁移、Host API 协议 3、测试与报告同步；5.5/5.6/13.1 保持未勾选。
