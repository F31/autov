# Spec Delta

## Purpose

定义 Base 的单内置 Agent、知识增强的受控智能组合、最小知识与显式偏好，以及记忆/经验的责任边界，确保 Agent 只能提案并经命令与授权改变项目。

## ADDED Requirements

### Requirement: 三种模式与无 LLM 路径
系统 SHALL 支持无 Agent 的向导模式、Agent 辅助模式与在授权内执行的自动模式；向导 MUST 使用与 Agent 相同的 IR、组件与命令完成真实成片，无可用模型时必须隐藏 AI 操作，自动模式 MUST 先展示目标、费用、外发、计划与停止方式且不能默认启用。

#### Scenario: 无任何模型仍能完成向导生产
- **GIVEN** 环境没有 LLM、TTS、ASR 或 3D/生成能力包
- **WHEN** 用户用向导导入素材、填写表单并导入旁白与字幕后导出
- **THEN** 系统完成真实预览与成片
- **AND** 不显示可用的 AI 按钮，也不要求注册模型

#### Scenario: 自动模式在授权边界内停止
- **GIVEN** 用户选择了带成本和步骤上限的自动模式
- **WHEN** Agent 达到预算或需要新的外发目的地
- **THEN** 运行停止并列出已完成 Job、待处理事项与剩余预算
- **AND** 不自行追加授权或继续收费

### Requirement: 内联 AI 与共享提案路径
Base SHALL 让顶部助手与内联 AI（选区改写/精简/扩写/通俗化）共用同一提案服务，提案 MUST 保存目标 ID、base_revision、输入草稿/选区、前后差异、来源与影响范围并登记为 CreationProposal；手工路径始终可用，无模型时隐藏 AI 且外部推理调用为零。返回时若基线、目标、草稿序号或项目已变化，旧提案 MUST 被丢弃或标为 stale，不得覆盖新输入或泄露到其他项目；取消提案 MUST 保留手稿，确认内容修改 MUST NOT 授予外发或收费权限。

#### Scenario: 选区改写进入同一提案
- **GIVEN** 用户在脚本分镜中选中一句口播
- **WHEN** 请求通俗化并确认预演
- **THEN** 提案包含目标、基准版本、前后文本与时长/影响范围，确认后经同一命令创建新 Revision
- **AND** 未采用的中文及表情输入不直接进入正式 Revision，手工修改走相同路径

#### Scenario: 迟到结果不得覆盖或泄露
- **GIVEN** 一个基于 r2 的提案在返回前用户已改稿或切换到项目 B
- **WHEN** 旧提案迟到返回
- **THEN** 系统丢弃或标为 stale，不覆盖当前输入，不把 A 的内容显示或保存到 B
- **AND** 取消候选保留手写草稿，重新打开可从项目名菜单继续查看

#### Scenario: AI 关闭零外部推理
- **GIVEN** 用户在设置中关闭 AI 或未配置模型
- **WHEN** 用户手工编辑、预览并导出
- **THEN** 手工路径完成，外部推理请求为零，界面不显示 AI 操作入口
- **AND** 关闭 AI 只改变可用操作，不修改项目内容

#### Scenario: 内容确认不扩大授权
- **GIVEN** 用户确认了一个纯文本改写提案
- **WHEN** 系统产生新 Revision 或后续计划
- **THEN** 仅发生本地内容采用，不自动发起远程调用、外发或收费
- **AND** 如需远程模型或外发，仍要求对应的数据、目的地与费用授权

### Requirement: ContextBuilder 与按需工具
ContextBuilder SHALL 只读当前 Goal/Revision、授权知识/Skill/组件、能力摘要、有效 Policy 与显式偏好，输出带来源、版本、权威级别、检索理由、截断标记与 token 计数的 ContextBundle；完整工具 Schema MUST 仅按候选按需加载，远程调用前必须复验数据类别、目的地与费用，截断上下文 MUST NOT 解除硬约束。

#### Scenario: 检索不绕过项目权限
- **GIVEN** 工作区存在另一个项目的私有技术文档
- **WHEN** 当前项目中的 Agent 检索相关术语
- **THEN** 该文档不进入 ContextBundle 或搜索结果
- **AND** 不通过摘要、命中计数或提示泄漏其存在

#### Scenario: 未声明工具不出现
- **GIVEN** 当前能力快照未安装 3D Provider
- **WHEN** Agent 请求 3D 镜头工具 Schema
- **THEN** 系统返回能力不可用或缺口，不伪造工具
- **AND** 不自动安装或下载任何 Provider

### Requirement: 三级渐进能力说明
系统 SHALL 复用能力查询、组件 Schema 与 Playbook/Skill，按 L0 高层能力与可用性、L1 审核 recipe/输入输出限制与 Slot 摘要、L2 完整调用 Schema/版本/哈希/错误/取消/授权规则提供说明；高层说明 MUST NOT 改变合同、权限或版本。未加载或失效合同必须重取或拒绝；外部 MCP 保持稳定高层目录，不依赖宿主动态清单。

#### Scenario: Agent 逐级按需加载
- **GIVEN** Agent 需要从已安装能力中选择路线
- **WHEN** 它依次读取 L0、L1 并准备调用
- **THEN** 只有候选需要时才加载 L2 完整参数 Schema，并记录说明/输入/输出/重试 token
- **AND** 未安装或版本不匹配的能力返回缺口，不生成伪工具

#### Scenario: 版本变化重取合同
- **GIVEN** ContextBundle 缓存了旧能力的 L1 或 L2
- **WHEN** 能力包版本或 hash 已变化
- **THEN** 系统重新获取当前合同或拒绝调用
- **AND** 不按缓存提示词绕过 ToolGateway 校验

### Requirement: 紧凑结构化观察
Job、ExecutionRecord、IssueRecord、ChangeImpactPreview、ArtifactManifest、ImportReport 与 AcceptanceReport SHALL 按 actor/scope 返回必要摘要，保留原领域状态、对象与证据引用、诊断/建议及完整报告入口；分页/截断必须标明未显示内容，且不得隐藏阻断错误、授权/未检查缺口或待人工审阅状态，详情 MUST 复验权限。系统 MUST NOT 为观察创建新服务、日志副本、第二状态机或知识库。

#### Scenario: 摘要截断不能隐藏阻断项
- **GIVEN** 一个 Job 或报告包含大量诊断并存在严重失败或待审状态
- **WHEN** Agent 读取紧凑摘要
- **THEN** 摘要标明截断范围，仍保留阻断错误、未检查缺口与审阅状态，并提供完整报告入口
- **AND** 明细二次读取仍校验权限

#### Scenario: 预演与模型自评不是机器证据
- **GIVEN** Agent 根据预演估计或模型自评声称成片已通过
- **WHEN** 系统生成验收或交付状态
- **THEN** 预演、模型文字与缓存估计不替代真实 Job/报告证据
- **AND** 不由此标记 accepted

### Requirement: AgentRun 与 Job 责任分离
AgentRun 中断 MUST NOT 自动取消已授权的 Job，Agent 的自然语言“已完成” MUST NOT 替代 Job 状态与 AcceptanceReport；Agent 写操作 MUST 经 ToolGateway 与 Composition/Project 命令，且受最大步数、时间、费用与重复失败阈值限制；工作记忆恢复 MUST 重新核对当前 Revision、授权与 Job 状态。

#### Scenario: Agent 中断后 Job 继续
- **GIVEN** 一个 ProductionPlan 已获授权且 Job 正在执行
- **WHEN** Agent 会话崩溃或客户端断线
- **THEN** 已授权 Job 继续运行或按持久策略恢复
- **AND** Agent 恢复时先读取最新 Job 与 Revision，而不是覆盖状态

#### Scenario: 过期的上下文引用
- **GIVEN** AgentRun 的工作记忆引用了旧 Revision 与已撤销授权
- **WHEN** 会话恢复后继续执行
- **THEN** 系统重新读取当前 Revision 与授权
- **AND** 旧引用不能直接用于写入或启动新 Job

### Requirement: M1 受控智能组合
Base Agent MUST 从已审核 recipe 中检索候选，结合目标、分镜与显式用户偏好填写 Slot，并由 Compiler 按固定能力快照完成类型、特性、权限与默认绑定；按确认目标选择 recipe，优先复用已有合法资产与已声明可选分支，仅对缺口产生 Preparation 提案，准备产物先采用再编译。Base 不得提交任意 DAG；至少要能对两种场景和同一素材的不同目标产生真实可编辑且可成片的组合；无合格路线时必须返回结构化缺口与真实替代，不得伪造素材或静默语义降级。

#### Scenario: 同一素材的两个目标产生不同路线
- **GIVEN** 同一份授权产品资料分别要求面向研发培训与客户营销
- **WHEN** 两个任务分别执行 M1
- **THEN** 两者选择与目标匹配的不同审核 recipe、脚本与组件组合并真实成片
- **AND** 用户可通过同一类命令修改提案并形成新 Revision

#### Scenario: 缺少必要能力时拒绝
- **GIVEN** 用户要求真实 3D 拆解但系统未安装相应能力与模型
- **WHEN** Agent 生成 CreationProposal
- **THEN** 提案列出缺失能力、素材、候选替代与转换损失
- **AND** 不伪造模型、不把 2D 方案记为 3D 已实现

#### Scenario: 已有旁白不触发 TTS
- **GIVEN** 用户已采用旁白与字幕，审核 recipe 声明了已有旁白分支
- **WHEN** M1 生成 ProductionPlan
- **THEN** 直接复用已采用音频与 Cue，不启动 TTS 准备
- **AND** 只有真实缺失输入才产生结构化缺口或 Preparation 提案

### Requirement: 最小知识检索与来源
Base SHALL 支持授权文档的标签、关键词与直接引用检索，结果 MUST 包含来源与页/段/时码定位；T0 模型推断、T1 外部待核验、T2 用户/审核确认与 T3 实测证据 SHALL 标识各自适用性，未授权、撤销或冲突内容 MUST 提示核查或不使用；FTS、向量索引与自动摘要 MUST NOT 成为 Base 必需条件。

#### Scenario: 中文短词或术语命中固定样本
- **GIVEN** 一个带标签与页码的中文授权知识包
- **WHEN** 用户用固定术语查询
- **THEN** 系统返回含来源与定位的条目
- **AND** 无需启用全文或向量引擎即可工作

#### Scenario: 模型推断不提升为事实
- **GIVEN** 检索结果只有模型推断或未核对资料
- **WHEN** 脚本引用该内容并请求交付
- **THEN** 系统将其标为待核查或 illustrative
- **AND** 不把无来源主张标记为已核实

### Requirement: 显式偏好与记忆边界
UserPreference SHALL 仅保存用户显式确认的音色、语言、画幅、品牌与风格等长期偏好，支持查看、修改、删除与关闭，且 MUST NOT 作为授权；项目记忆与摘要 MUST 只由当前 Revision/Goal/Content 派生并可重建，Agent 中断恢复不得把摘要当作执行事实，跨项目检索与自动长期偏好推断 MUST NOT 在 Base 启用。

#### Scenario: 偏好不能授权远程处理
- **GIVEN** 用户把默认服务偏好设为某云端模型
- **WHEN** 私有项目尚未批准外发
- **THEN** Policy 仍阻止远程处理
- **AND** 用户可查看并删除该偏好，不影响旧 Revision

#### Scenario: 单次修改不变成长期偏好
- **GIVEN** 用户在某个项目中把语速改慢
- **WHEN** 项目完成
- **THEN** 系统不自动把该语速保存为跨项目用户偏好
- **AND** 只有显式保存动作才创建 UserPreference

### Requirement: 基础经验证据
Base SHALL 从真实 Job、执行记录与验收结果派生基础统计，并允许随包分发人工审核的 Playbook/案例；单次成功或用户接受 MUST NOT 自动改变路由、模板、Policy 或提升为验证能力，经验候选的通用生命周期与跨项目查询属于 K01 扩展。

#### Scenario: 重复成功不自动升级策略
- **GIVEN** 某 Provider 在固定任务上记录多次成功
- **WHEN** 系统准备下一次路由
- **THEN** Base 只展示统计证据，仍按当前探测、固定优先序与用户偏好选择
- **AND** 不自动修改默认 Provider 或批准范围
