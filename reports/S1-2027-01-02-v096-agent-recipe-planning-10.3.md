# 10.3 审核 Recipe 与 M1 CreativePlanner 收口

- 日期：2027-01-02
- 任务：`build-base-v092#10.3`
- 结论：**10.3 通过**。审核 recipe 注册、候选检索/固定优先序、用户偏好、Slot 填写与 reviewed default、固定拓扑提案、结构化缺口、已有旁白分支复用均有实现与验证；本轮补齐真实 10.1 Agent Runtime 的 Goal→`plan_recipe` 调用、title Slot 文案生成和同 IR 对照。

## 1. 已有能力与证据

| 能力 | 实现/证据 |
|---|---|
| 审核 recipe 注册表与不可变 hash | `RecipeManifest` 校验与 canonical hash，PackDocument `Recipe` 经 trusted channel 注册；`cargo test -p autov-contracts --test recipe_contract`：11 passed |
| 候选检索、结构化缺口与固定排序 | `find_recipe_candidates`；`component_pack_contract recipe_`：9 passed；详见 [候选检索报告](S1-2026-12-30-v096-agent-10.3-recipe-candidate-retrieval.md) |
| Slot 填写、reviewed default 与缺失 Slot | `resolve_component_slot_values` / `resolve_recipe_slots`；默认值只取组件声明，缺失值不伪造；[Slot 报告](S1-2026-12-30-v096-agent-10.3-recipe-slot-resolution.md) |
| 固定优先序与用户偏好 | ready 优先、缺口少优先、匹配标签多优先，再按 recipe_id/version；启用的 actor `preferred_recipe` 只能在 ready 候选中调整；[偏好报告](S1-2026-12-31-v096-agent-10.3-recipe-selection-preference.md) |
| 固定拓扑结构化提案 | `plan_recipe` 只按 recipe manifest 的 scenes/components 展开，不接受任意 commands/DAG；走 `preview_change` 持久化 pending proposal，不自动 adopt；[Plan 链报告](S1-2026-12-31-v096-agent-10.3-recipe-plan-chain.md) |
| 仅对真实缺口产生准备需求 | 输入、feature、缺失/未启用组件、缺失必填 Slot 才进入 `RecipePreparationRequirements`；无缺口为 `ready=true` 且 requirements 为空；[Preparation 报告](S1-2026-12-31-v096-agent-10.3-recipe-preparation-requirements.md) |
| 已有旁白不触发 TTS | 仅 `ExistingNarration` 分支可复用显式传入的既有 Audio AssetRef；未选择分支不产生音频，不调用 Speech/TTS；[旁白分支报告](S1-2026-12-31-v096-agent-10.3-recipe-existing-narration-branch.md) |
| 正式 ScenarioKit 审核内容 | 三套 `packs/base-v092` 的 3 个参数化 2D 组件与 3 个固定 recipe 已经 trusted 注册并真实渲染 6s 样片；见 [11.5 报告](S1-2027-01-01-v096-scenario-kits-11.5.md) |

## 2. 本轮新增：真实 Agent Goal → M1 Recipe

- 新增真实测试 `recipe_real_e2e::real_agent_runtime_plans_two_goals_for_same_material_and_renders_mp4`：
  - 真实 Qwen2.5-1.5B + llama.cpp b13865 经 10.1 Rust Agent Runtime；
  - 两个已注册审核 recipe（training / marketing），相同 `product-brief` 输入与 2d 能力；
  - 模型依据自然语言目标写出不同的 title Slot 文案，并调用 **有类型的 `plan_recipe`**，不是直接注入任意 DAG；
  - Host 生成 pending proposal，proposal provenance 绑定 recipe_id/version/hash；
  - 同一目标还由无 LLM 的 `HostRequest::PlanRecipe` 生成直接提案；两者的 commands、command_digest、changed_objects、recipe provenance 完全一致；
  - Agent proposal 经 AdoptProposal 形成 Revision，真实 Worker/Skia/FFmpeg 渲染出 1920×1080、30fps、1s 的 H.264 MP4；PreviewFrame 产出真实 PNG；
  - 用户在 Agent Revision 上 SetComponentSlot 修改 title，形成新 Revision 并真实重渲染，MP4 hash 改变；
  - 两条目标的 MP4 hash 不同，证明目标/recipe/Slot 影响真实成片。
- 证据：[Agent Goal 证据 JSON](evidence/2027-01-02-v096-agent-recipe-goal/agent-goal-e2e.json)、[Agent 会话](evidence/2027-01-02-v096-agent-recipe-goal/agent-goal-training-session.json)、[成片](evidence/2027-01-02-v096-agent-recipe-goal/agent-goal-training.mp4)、[预览](evidence/2027-01-02-v096-agent-recipe-goal/agent-goal-training-preview.png)。
- MCP L2 输入说明补齐：`plan_recipe` / `preview_recipe_proposal` / `recipe_preparation_requirements` 的 slot_assignments 与 branch_selections 使用显式的 pack/version/component/slot/value（text/number/boolean/asset）和 branch/asset 结构；`plan_recipe` 将 slot_assignments 标为必填（可用空数组），避免模型省略 Slot 参数。
- 相关定向测试：`recipe_contract` 11 passed、`mcp_contract` 7 passed、`component_pack_contract recipe_` 9 passed、`mcp_stdio_contract` 4 passed、`mcp_server` lib 5 passed。
- 全量 `cargo test --workspace`（配置 FFmpeg、未配置真实 LLM 环境）：**109 个 result set，705 passed / 0 failed / 2 ignored**；真实 LLM 测试单独带 `AUTOV_LLAMA_SERVER`/`AUTOV_LLM_MODEL` 运行通过。

## 3. 验收映射

| 10.3 验收 | 结果 |
|---|---|
| 至少两种审核 recipe 完成真实绑定 | 本测试的 training/marketing 两种 recipe 均经 trusted 注册、Slot 绑定、Agent plan_recipe、真实 Revision 与 MP4；另有 11.5 三套正式 ScenarioKit 真实样片 |
| 提案不可提交任意 DAG | `RecipePlanRequest`/`RecipeProposalRequest` 无 commands 字段；只展开 manifest 固定 scene/component 拓扑；结构校验测试覆盖未声明 component 拒绝 |
| 缺口不伪造素材 | 缺输入/缺能力/缺 Slot 返回结构化缺口与 requirements，proposal=None；真实缺口拒绝测试见 `agent_recipe_plan_user_edit_and_gap_rejection_render_real_mp4` |
| 已有旁白不触发 TTS | 仅复用现有 AssetRef；Base 无 TTS Provider 调用；既有 branch 测试通过 |

## 4. 边界

- 当前 Base 的 "Preparation" 以结构化 `RecipePreparationRequirements` 输出，不把缺口自动变成可执行 Job/素材/配音；Base 没有生成式素材或 TTS 能力，也不会伪造准备结果。真正准备产物仍需用户提供或由后续独立能力/授权产生。
- 真实新增测试使用最小 test-reviewed fixture（不是 11.5 正式 ScenarioKit 画面）；正式审核内容与 6s 样片由 11.5 证据覆盖。两者共同证明注册表/规划器与正式内容都可用。
- 模型调用中的 scenario tag 来自已确认目标上下文；本轮不宣称模型无提示地自主推断 tag。Slot 文案由模型生成，recipe 的固定拓扑、类型/能力/默认绑定仍由 Host/Compiler/ToolGateway 校验。
- 未把 TTS/Cue 精确对齐、可执行 Preparation 或真实桌面/用户研究纳入 10.3；12.1/12.5/12.6 保持各自证据边界。
