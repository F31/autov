# 采用 Recipe 提案时固定 Recipe PackDocument 版本（partial）

## 变更

- `components/autov-core/src/proposal.rs`：
  - 新增纯函数 `adopted_pack_document_pins(base, recipe)`：
    - 默认保留 base Revision 已有 `pack_document_pins`；
    - 若 Proposal 带有 Recipe provenance：
      - 校验 provenance；
      - 由 `recipe_id` 生成 `PackId`；
      - 若已存在同 pack_id 的 Recipe pin，先替换（防止重复/旧版本残留）；
      - 追加 `PackDocumentPin { kind: Recipe, pack_id, version, content_hash }`；
    - 无 Recipe provenance 时原样保留 base pins。
  - Proposal 采用创建新 Revision 时：
    - 原实现 `pack_document_pins: Vec::new()`（会丢失 base pins，
      且无法固定 Recipe 版本）；
    - 现改为使用上述纯函数结果。

## 作用

- 采用 Recipe 提案后，Revision 固定该 Recipe 的审核版本与内容哈希；
- 后续可以从 Revision 的 Recipe pin 加载受信任 RecipeManifest
  （含前置声明），为 13.3 接入 Plan/Compiler 提供基础；
- 修复采用普通提案时丢失 base PackDocument pin 的问题
  （升级后的 pack pin 不再被清空）。

## 验证

- `cargo test --locked --release -p autov-core --lib adopted_pins`：
  **3 passed**
  - base pins 保留 + 新增 Recipe pin；
  - 同 Recipe pack_id 替换且其他 Recipe/模板 pin 保留；
  - 无 Recipe 时 base pins 原样保留。
- `cargo test --locked --release -p autov-app --test component_pack_contract recipe_proposal_previews_fixed_commands_and_adopts_a_revision`：
  **1 passed**
  - 新增断言：采用后 Revision `pack_document_pins` 为 1 条
    Recipe pin，kind=Recipe、pack_id=recipe_id、version 与
    content_hash 等于注册的 Recipe 文档。
- workspace `cargo check --locked --release --workspace --all-targets`：通过。
- 未新增表、依赖、权限、Host API 或 MCP 工具。

## 尚未完成（13.3 不勾选）

- Plan/Compiler 尚未读取 Revision 的 Recipe pin 去加载
  RecipeManifest 的 prerequisites；
- 共享前置节点仍未进入实际 Plan/Job 执行；
- 未做共享前后 Plan hash 与共享输出一致性真实验证；
- 未做跨 Plan Content/缓存复用；
- V09-T07/T09 与 M1 完整证据未补。
