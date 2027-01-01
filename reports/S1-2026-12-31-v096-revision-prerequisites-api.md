# 13.3 从 Revision 固定 Recipe pin 编译共享前置（partial）

> 状态说明（2027-01-01）：本文件是 13.3 子审计的历史记录；文中“尚未完成/不勾选”描述当时状态。最终 Base 验收与架构取舍见 [13.3 最终验收汇总](S1-2027-01-01-v096-prerequisite-13.3-final-acceptance.md)。
## 新增合同

- `RevisionPrerequisiteRequest`：
  - workspace_id / project_id / revision_id；
  - rules_version（非空有界）；
  - budget_units（必须 > 0）。
- `RevisionPrerequisites`：
  - revision_id；
  - recipes: Vec<CompiledRecipePrerequisites>；
  - 校验每个 CompiledRecipePrerequisites。
- Host API：
  - `HostRequest::CompileRevisionPrerequisites(RevisionPrerequisiteRequest)`
  - `HostResponse::RevisionPrerequisites(RevisionPrerequisites)`
  - 只读，不写库，不签发授权。

## Core 实现

新增 `compile_revision_prerequisites(uow, request)`：

1. 校验请求；读取项目与 Revision：
   - 项目 workspace 必须等于请求 workspace；
   - Revision 必须存在且属于请求 project。
2. 读取 Revision.pack_document_pins 中 kind=Recipe 的 pins；
3. 对每个 Recipe pin：
   - 按 pack_id + version 读取已注册的受信任 PackDocument；
   - 校验 pin.matches(document)（kind/pack/version/content_hash 全匹配），
     悬空或被篡改的 pin 直接拒绝；
   - 解析 RecipeManifest；
   - 使用请求固定的权限域、rules_version、budget_units 构造共享请求；
   - 无 prerequisites 的 Recipe 跳过；
   - 调用 `compile_recipe_prerequisites` 得到该 Recipe 的共享前置结果。
4. Revision 没有 Recipe pin 时返回空 recipes；结果 validate 后返回。

编译结果不写回 Revision、不进入 Plan/Job、不参与缓存 key 或 Plan hash。

## 验证

- Host 新增测试
  `compile_revision_prerequisites_reads_pinned_reviewed_recipe`：
  - 注册带两条 optional branch 的审核 Recipe：
    - branch `existing-narration` 与 `note` 分别声明一条完全相同的
      纯计算 MediaProbe 前置（LocalCompute、相同参数/输入哈希/实现/合同）；
  - 经 `upgrade_pack_document(kind=Recipe)` 将 Recipe 固定到新 Revision；
  - 调用 `CompileRevisionPrerequisites`；
  - 返回：
    - 恰好 1 个 Recipe 编译结果；
    - recipe_id/version/recipe_hash 与注册文档一致；
    - 恰好 1 个共享节点，shared=true、pure_compute=true；
    - required_by=[existing-narration, note]；
    - source_declaration_ids=[d1, d2]；
    - merged_declaration_count=1。
- workspace `cargo check --locked --release --workspace --all-targets`：通过。
- 未新增表、权限、MCP 工具或 CLI 入口。

## 尚未完成（13.3 不勾选）

- 共享前置结果尚未插入实际 M1/Compiler Plan 执行图；
- 尚未由 Preparation/Production Job 执行共享节点；
- 尚未验证共享前后 Plan hash 一致、共享输出经真实执行一致；
- 跨 Plan 的 Content/既有缓存复用与依赖规则未验收；
- 悬空/篡改 pin 的 Host 级拒绝测试与无 Recipe pin 的空结果测试
  尚未补充（core 已实现相应逻辑）；
- V09-T07/T09 与 M1 完整证据未补。
