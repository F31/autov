# S1 证据：Component Pack / ModelManifest 语义声明源

> 日期：2026-12-17（UTC+08:00）
> 范围：为有限语义目标寻址准备 Reviewed Component Pack 与 ModelManifest 的最小语义视图，并投影为固定 Revision、Pack/Model 版本与 hash 的 `SemanticTargetDeclaration`。
> 结论：Component 的 Slot/Group/Role 与 Model 的 part/anchor 已可稳定投影；未知目标、空目标、重复键与版本/hash 不匹配被拒绝。任务 13.9 已勾选；13.1 仍未完成，因为 ComponentInstance/Model 实体与 Host/Compiler 接入尚未实现。

## 实现

- [semantic_source.rs](../contracts/autov-contracts/src/semantic_source.rs)：
  - `ComponentPackSemanticManifest`、`ComponentSemanticDefinition`、`ComponentSemanticEntry`；
  - `ComponentPackInstanceBinding` 固定 Revision、instance、component 与 pack 版本/hash；
  - `ModelSemanticManifest`、`ModelSemanticEntry`、`ModelSemanticTarget` 固定 asset、version/hash、part/anchor；
  - `component_semantic_declarations` 与 `model_semantic_declarations` 复用现有 `SemanticTargetDeclaration` 合同，不新增第二套解析器。
- 校验规则：
  - 组件子对象、模型 part/anchor、语义键名称必须为 bounded ASCII identifier；
  - 同一组件/模型内的 semantic key 唯一；
  - 条目的目标列表必须非空；单对象命令与多选由查询的 `Single`/`Multiple` 决定；
  - 目标必须存在于声明的 stable subobject / part / anchor 集合；
  - component binding 的 pack id/version/hash 必须与 reviewed manifest 一致；
  - locked 标记在投影后仍由 `resolve_semantic_target` 拒绝；
  - 来源字符串包含 pack/model 身份与语义键，不写入持久化存储。
- 该模块是 transient 语义投影，不是 5.6/3.1 的完整包加载器或 ModelManifest，不新增数据库、Schema、Host API 或 Compiler 分支。

## 验证

- [semantic_source_contract.rs](../contracts/autov-contracts/tests/semantic_source_contract.rs)：**5 项通过**，覆盖 Component/Model Slot/Group/Role 投影、binding 版本/hash、未知/空目标、重复键与 locked 语义。
- 全量串行测试：**255 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 28 张 Schema 表、10 个 Repository、86 个生产 Rust 文件、479 个文本文件、129 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **728 links / 0 broken**。

## 边界

- 13.1 仍未完成：当前 Composition 中没有 ComponentInstance 或 Model 实体，无法在 Host/Compiler 中证明实例/模型确实属于固定 Revision；Scene/Layer/Track 的归属校验仍由 13.5 提供。
- 5.5/5.6 的 ComponentInstance、Slot、数据绑定、包加载器与升级迁移尚未实现；Technical 3D 的完整 ModelManifest、ModelAsset 与表示映射仍未实现。
- 没有接入 Host 查询/命令、Compiler、Worker 或外部 MCP；Worker 仍不得动态解析语义目标。
- 本次没有新增持久化标签、数据库表、Schema 迁移或新的服务。
