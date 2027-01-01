# 13.3 固定 Recipe 的共享前置编译为 Preparation Plan（partial）

> 状态说明（2027-01-01）：本文件是 13.3 子审计的历史记录；文中“尚未完成/不勾选”描述当时状态。最终 Base 验收与架构取舍见 [13.3 最终验收汇总](S1-2027-01-01-v096-prerequisite-13.3-final-acceptance.md)。
## 新增合同

- `RevisionPrerequisitePlanRequest`：
  - workspace_id / project_id / revision_id；
  - rules_version / budget_units；
  - recipe_id / recipe_version / node_id；
  - `validate()` 复用 RevisionPrerequisiteRequest 校验并约束 recipe 标识。
- `HostRequest::CreateRevisionPrerequisitePlan(...)`
  → `HostResponse::Plan(PlanEnvelope)`。

## Core 编译

新增 `create_revision_prerequisite_plan(uow, request)`：

1. 校验请求；
2. 调用 `compile_revision_prerequisites` 从 Revision 的受信任 Recipe pin
   编译共享前置；
3. 按 recipe_id + recipe_version 找到编译后的 Recipe；
4. 按 node_id 找到编译后的共享节点（同一节点可对应多分支）；
5. 构造 Preparation PlanContract：
   - `purpose = Prepare`；
   - `scope = Project { workspace, project }`；
   - `body = Preparation { kind: Generic,
     input_refs: [File(source)],
     candidate_output_contract: node.output_contract,
     adoption_target_base_revision: Some(revision_id) }`；
   - `graph` 仅含该共享节点，使用编译阶段确定的稳定 node_id；
   - `node_bindings` 绑定到已安装 provider；
   - 校验 provider id/version/build_hash 与当前 default ProviderBuild 一致；
   - 校验 input_hashes 至少包含 source 内容哈希；
   - `effects = { LocalCompute }`；
   - capability snapshot、resource limits、rule version 固定；
6. `plan::create_plan` 按确定性 Plan hash 持久化/复用 Plan。

当前仅支持可作为单节点最终 Preparation 的纯 `media.probe` 节点；
`scene2d.render` 等不能作为单节点最终 Job 的节点会被拒绝，不伪造执行。

## 验证

- 扩展真实 Host 测试
  `compile_revision_prerequisites_reads_pinned_reviewed_recipe`：
  - Recipe 的两条 optional branch 共享同一个纯计算 MediaProbe 前置；
  - 声明使用当前 FFmpeg 默认 provider build；
  - 固定 Recipe pin 到 Revision 后：
    - `CompileRevisionPrerequisites` 返回 1 个共享节点；
    - `CreateRevisionPrerequisitePlan` 返回 Preparation Plan；
    - purpose=Prepare、Project scope、Preparation body（Generic、
      input refs=File(source)、output contract=节点合同、
      adoption_target_base_revision=固定 Revision）；
    - graph 仅 1 个节点且 node_id/参数/输出合同与共享节点一致
      （两个分支共用同一节点）；
    - effects 含 LocalCompute；
    - input_asset_hashes 与共享节点一致；
    - 再次请求返回相同 plan_id、canonical_plan_hash 与 contract
      （确定性/缓存冷热无关的重复编译证据）。

## 尚未完成（13.3 不勾选）

- 尚未对生成的 Preparation Plan 调用 StartPreparation 并运行真实
  Job/Worker；
- 尚未验证共享节点真实输出一致与产物可被两分支消费；
- 尚未建立跨 Plan 的 Content/既有缓存复用验收；
- 尚未覆盖非 MediaProbe 不可执行节点的结构化拒绝测试；
- V09-T07/T09 与 M1 完整证据未补；
- 因此 13.3 仍保持未完成。
