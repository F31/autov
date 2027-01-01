# ADR：Rust 原生单 Agent Runtime 集成（10.1）

- 日期：2027-01-02
- 状态：已采用并实现（10.1）
- 范围：Base / Agent Runtime；不引入外部 Agent 框架、Speech S、生成式 AI 或 P1 能力
- 上游选择：[G08 Agent Runtime 选型](../experiments/reports/G08-2027-01-01-agent-runtime-selection.md)

## 背景

G08 已选择自研精简 Agent Loop 作为 Base 唯一内置 Agent Runtime 的设计路线，并明确：

- 生产形态必须是 Rust 原生实现，Node PoC 不得进入发布包；
- oi-kit alpha 未选的依据（依赖面、取消语义、预算能力）保持不变；
- `AgentRun` 合同、SQLite 持久化、Host API、ToolGateway、CLI 管理入口与 pending 安全停止已存在，但 10.1 仍缺真实模型循环、三模式行为、真实 Token/时间/失败记账和恢复后的继续执行。

同时，Host 的 `InvokeAgentTool` 原先在庞大的 `dispatch` 内递归调用 `self.dispatch` 执行内层工具请求。Windows Debug 构建下 Host 主线程默认栈不足以容纳两层 `dispatch` 帧，真实 CLI 进程级验证会在 `list_projects` 前发生栈溢出；不能以外层“测试通过”替代真实 Host 进程证据。

## 决策

1. **Runtime 放在应用适配层**：新增 `apps/autov-app/src/agent_runtime.rs`。它只通过 `HostRequest`/`HostResponse` 与 Host 交互，不直接访问 SQLite、Composition 或 Job 私有状态，不新增 Host 服务、数据库表或第二状态机。AgentRun、Revision、Job、审批与工具审计仍由 Host 拥有。
2. **只连接显式环回端点**：`LoopbackChatTransport` 使用 `http://127.0.0.1:<port>` 或 `http://localhost:<port>` 上的 OpenAI-compatible `/v1/chat/completions`；解析后的地址还必须 `is_loopback()`。不实现 TLS、代理、凭据、远端 Provider 或任意 URL。响应有 4 MiB 上限、整体超时与 chunked 解码；模型与 llama-server 只是外部输入，不在仓库依赖或发布包内。
3. **工具只经 Host 执行**：每轮从 MCP 高层目录生成工具 Schema，模型返回 `tool_calls` 后经 `InvokeAgentTool` 进入 ToolGateway；工具结果中的提案、Revision、Job 与授权都以 Host 响应为准。Runtime 只更新会话工作记忆，不把模型自然语言“完成”当成交付证据。
4. **AgentRun 记账来自真实事件**：每次模型请求经 `RecordAgentRunStep` 记录实测 `elapsed_ms` 与 `usage.total_tokens`；缺失 usage 时才使用字符数估算。工具调用由 Host 写入步骤和审计。最大步数、时间、费用与连续失败阈值由既有 `AgentRunRecord` 状态机停止；需要新授权、采用提案或达到阈值时安全停止并保留 pending items。费用单位是模型 Token 计量单位，不是货币价格表。
5. **模式不是提示词约定**：
   - Manual 不启动自主 Runtime，向导/手工路径继续使用 Host 命令；
   - Assisted 默认暴露只读工具与仅产生草稿/提案/计划的写工具（`save_draft`、`preview_change`、`plan_recipe`、`preview_recipe_proposal`、`create_probe_plan`、`create_production_plan`、`create_media_op_plan`），不暴露 `adopt_proposal`、`apply_commands`、`start_job`、`create_project` 等；显式 allowlist 也不能绕过该模式约束，越权调用会安全停止；
   - Automatic 可选目录内全部工具，但仍受 ToolGateway 与可信批准通道约束，不能自行签发审批或追加授权。Automatic 必须由用户显式创建并设置限制，不默认启用；桌面层对目标/费用/外发/计划的展示仍归 UI 验收。
6. **会话文件是工作记忆**：JSON 会话保存消息、usage、允许工具、最终文本与最近错误；以同目录临时文件加 `rename` 替换。恢复时校验 schema、run id、endpoint、model 与工具 allowlist；Interrupted 必须先消费 Host `ResumeAgentRun` 的 reload 语义，再继续未完成的工具调用。会话文件可删除/重建，永远不替代 Host Revision、授权或 Job 状态。模型上下文中的项目上下文由 `BuildProjectContextBundle` 生成，并明确标记为不可信数据。
7. **在途取消是协作式、可验证的**：生产 loopback transport 每 100ms 轮询 Host Run 状态；Run 被 Cancel/Interrupt 离开 Running 时立即中止 socket 读取并返回 `Cancelled`，不会把半截或完整但已取消的 assistant 响应写成最终文本。Host 的 Interrupt 仍不取消已授权 Job。
8. **Host 工具入口不再递归 `dispatch`**：`handle_for_client` 直接进入专用 `handle_invoke_agent_tool`，后者仅对已授权的内层请求调用一次 `dispatch`；`dispatch` 本身拒绝 `InvokeAgentTool`。这是结构调整，不改变授权、审计、pending 或响应合同。

## 备选与取舍

- **继续用 Node PoC 或引入 oi-kit 作为生产 Runtime**：违反 G08 的生产形态与依赖决策，且 Node 发布体积、oi-kit 取消语义/依赖面问题已记录在 G08，拒绝。
- **为 Debug 构建全局增大主线程栈**：可临时绕过崩溃，但保留递归大栈帧和平台差异；改为拆开 Host 入口，根因消除。
- **让 Runtime 直接写项目数据库或复用内部 UseCase**：会产生第二写入路径并越过权限边界，拒绝；所有写入继续经 Host API 与命令/提案。
- **为测试增加 HTTP 框架依赖**：生产客户端保持最小本机 HTTP/1.1 实现；测试使用脚本化 transport 与标准库 TCP 延迟服务器，不引入新 Cargo 依赖。
- **把取消实现为仅在步骤边界检查**：虽然 Host 状态最终安全，但外部取消可能等待完整模型推理；因此在途轮询并在取消时主动放弃请求，保留步骤边界的预算/失败记账。

## 后果与限制

- 10.1 的真实 Runtime/工具循环/模式/预算/失败/取消/恢复已接入 Host 与 CLI；真实 Qwen2.5-1.5B + llama.cpp b13865 已验证工具调用、Token 预算停止与 Assisted 越权停止。证据见 [10.1 报告](S1-2027-01-02-v096-agent-runtime-10.1.md)。
- 时间与费用阈值在模型请求完成后的步骤记账处判定；在途请求可由 Cancel/Interrupt 中止，也受显式 timeout 限制，但超时本身不自动把未完成的推理计为已消费 Token。费用只按 Token 单位计量，不折算货币。
- 会话直接保存在工作区 `.autov/agent-runtime` 或显式 `--session` 路径，不走 SQLite；它不是跨设备同步或权限隔离存储。恢复会拒绝 endpoint/model/allowlist 不匹配的会话，避免把旧工作记忆带进不同运行配置。
- 运行时不自动压缩历史上下文，也不做多模型路由；`context_token_budget` 只约束 ContextBuilder 的上下文 bundle，长会话受 AgentRun 步数上限与模型 context 限制。默认 Automatic 的全目录工具 Schema 较大，实际应通过显式 `--allow-tool` 缩小暴露面。
- UI 层的 Automatic 费用/外发/计划确认展示、真实桌面与用户测试不属于本 ADR 的实现范围；仍按对应任务验收，不用本 ADR 冒充完成。
