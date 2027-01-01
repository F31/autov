# 12.2 无 LLM 向导路径与 Agent/M1 路径的同素材/同 IR 对照

- 日期：2027-01-02
- 任务：`build-base-v092#12.2`
- 结论：**12.2 通过**。同一素材与目标下，无 LLM 的 `PlanRecipe` 直接路径与真实 Agent Runtime + Qwen 路径生成相同命令 IR、相同 recipe provenance；两条路径都以真实 Worker/Skia/FFmpeg 成片。未配置模型时工作台隐藏 AI 入口且手工路径仍需可用。

## 1. 两条路径

### 无 LLM 路径

`HostService::handle(HostRequest::PlanRecipe(RecipePlanRequest))` 直接使用确认目标的 scenario_tags、available_inputs、available_features、slot_assignments 与用户偏好；不调用任何模型、Agent Runtime 或外部推理。生成 pending proposal 后按既有 `AdoptProposal` 形成 Revision，并可不经模型继续 Preview/Production。

### Agent/M1 路径

真实 10.1 Rust Agent Runtime 通过环回 Qwen2.5-1.5B + llama.cpp b13865 运行工具循环：

- 模型接收自然语言目标，生成 title Slot 文案并调用有类型 `plan_recipe`；
- Host/ToolGateway 记录 AgentRun step、Tool 审计与 pending Proposal；
- 模型不能直接填写任意 Composition 命令/DAG；固定拓扑与类型/能力/默认值由 Recipe planner 与 Compiler 校验；
- Agent 的 proposal 与直接路径的 proposal 是独立记录，但指向相同 base Revision、recipe hash/version、commands 与 provenance。

## 2. 实际对照结果

测试：`recipe_real_e2e::real_agent_runtime_plans_two_goals_for_same_material_and_renders_mp4`（真实 LLM + 真实 Worker/FFmpeg，约 50–90s）。对 training 与 marketing 两个目标分别执行：

- Agent `plan_recipe` 生成的 proposal 与无 LLM `PlanRecipe` proposal：
  - `commands` 完全一致；
  - `command_digest` 完全一致；
  - `changed_objects` 完全一致；
  - `recipe` provenance（recipe_id/version/hash）完全一致。
- 同一素材 `product-brief`、不同目标的 recipe id 不同（training vs marketing），生成的真实 MP4 hash 不同。
- Agent Revision 经用户 `SetComponentSlot` 修改 title 形成新 Revision，并真实重渲染得到不同 MP4 hash（见 10.7 报告）。
- AgentRun usage：training 3 steps / 4,780 Token 单位，marketing 3 steps / 4,729 Token 单位（真实 Agent 交互成本；与无 LLM 的零模型调用形成直接对照）。

证据：[Agent Goal 证据 JSON](evidence/2027-01-02-v096-agent-recipe-goal/agent-goal-e2e.json)、[训练成片](evidence/2027-01-02-v096-agent-recipe-goal/agent-goal-training.mp4)、[营销成片](evidence/2027-01-02-v096-agent-recipe-goal/agent-goal-marketing.mp4)、[预览帧](evidence/2027-01-02-v096-agent-recipe-goal/agent-goal-training-preview.png)、[完整 10.7 报告](S1-2027-01-02-v096-agent-m1-golden-a-10.7.md)。

## 3. 无模型可用性与手工路径

- 工作台项目条入口已按 `aiSettings.configured` 控制：未配置模型时不创建/显示 AI 助手按钮与抽屉，已打开的助手抽屉会收起；候选/检查/导出/撤销/重做等手工入口不依赖模型。
- 工作台定向测试：`node --test tests/app.test.mjs tests/format-components.test.mjs tests/assistant-controller.test.mjs`：**127 passed，0 failed**。
- 手工无 LLM 真实成片链路由既有 [黄金 A 12.1 报告](S1-2027-01-02-v096-golden-a-narration-12.1.md) 覆盖：真实导入文档/图片/视频/旁白、作者 Cue、Preview、带字幕和旁白的 16:9 MP4、AcceptanceReport 与 PublishKit；不依赖 TTS 或任何模型。
- 本轮新增的对照不调用 Speech/TTS、不选择远端 Provider；Worker/Skia/FFmpeg 由应用受控配置，不需要用户手选 Provider。

## 4. 验证与边界

- `cargo test -p autov-app --test recipe_real_e2e`（真实 FFmpeg + 真实 LLM）：**6 passed**。
- `cargo test -p autov-contracts --test recipe_contract`：**11 passed**；`cargo test -p autov-app --test component_pack_contract recipe_`：**9 passed**；`mcp_contract`：**7 passed**；`mcp_stdio_contract`：**4 passed**。
- 全量 `cargo test --workspace`（配置 FFmpeg、未配置真实 LLM 环境）：**109 个 result set，705 passed / 0 failed / 2 ignored**；真实 LLM 测试单独带环境运行通过。
- 对照中的 scenario tag/recipe 上下文来自已确认目标；模型完成 title Slot 文案与工具参数，未宣称无提示地自主推断 tag。12.2 不要求真实桌面点击或真实用户研究，这些仍归 12.5/12.6。
- 无 LLM 路径在本任务中是 Host/Compiler 层真实可执行路径；真实桌面交互与无障碍证据不以本报告冒充。
