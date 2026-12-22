# Spec Delta

## Purpose

定义 Base 的统一接入与交互：桌面、CLI、MCP 共享应用契约，用户路径隐藏技术细节，外部宿主与能力包不能绕过权限或产生第二套状态。

## ADDED Requirements

### Requirement: 统一入口与结构化错误
Tauri、CLI 与 MCP MUST 经 ToolGateway/Application Services 进入业务，统一做参数 Schema、身份与项目权限、RunContext、幂等与 Revision 检查；写操作 MUST 携带需要的 request_id、workspace/project、幂等键与 expected_revision，结果返回状态、数据引用、job_id 或结构化错误。入口 MUST NOT 直接访问数据库或 Provider，跨入口的相同业务输入必须得到相同业务校验。

#### Scenario: 三个入口共享 Revision 校验
- **GIVEN** 同一工作区中存在项目与 Revision r1
- **WHEN** Tauri、CLI 与 MCP 分别提交使 head 前进到 r2 的同一组命令
- **THEN** 它们经相同应用用例、权限校验与 Revision/CAS 规则
- **AND** 只有一次成功，其余得到一致的 revision_conflict 或幂等结果

#### Scenario: 错误包含可操作信息
- **GIVEN** 一个需要额外授权的生产请求
- **WHEN** 入口返回 authorization_required
- **THEN** 错误包含 retryable、组件/阶段、消息与 suggested_action
- **AND** 可附相关 project/revision/plan/job ID，而不泄露凭据

### Requirement: MCP 高层工具与 Job 轮询
MCP MUST 暴露 Base 需要的高层应用工具子集，并保持普通 Job 轮询为默认稳定回退；只有协商成功的请求可使用标准 Tasks，协议 handle MUST NOT 进入领域状态机。工具数量以真实任务为准，内部函数与执行能力无需逐一对应外部工具；外部 MCP 保持稳定高层目录，不依赖宿主动态清单，不新增重复 inspect/execute 入口。断线 MUST NOT 取消 Job，外部请求 MUST NOT 自行签发批准、读取私有会话或传输大媒体；工具描述不得承诺未安装能力。

#### Scenario: 普通轮询连续查询
- **GIVEN** 外部 Agent 调用一个长任务工具
- **WHEN** 服务没有协商到 Tasks
- **THEN** 工具快速返回 job_id、状态、task_mode 为 job_id_polling 与查询/结果工具
- **AND** Agent 按建议间隔查询同一 Job，取消请求不会自动因断线发生

#### Scenario: MCP 请求试图获取大媒体
- **GIVEN** 外部 Agent 请求素材内容
- **WHEN** 它使用工具或资源读取
- **THEN** 服务返回受权限约束的资源引用或分页信息
- **AND** 不通过 JSON/Base64 传送完整视频或分析文件

#### Scenario: 内部实现变化不膨胀外部目录
- **GIVEN** 内核增加了内部函数或多种等价执行实现
- **WHEN** 外部 MCP 宿主获取工具目录
- **THEN** 目录仍保持 Base 审核的稳定高层工具，不逐一暴露内部函数
- **AND** 不创建重复 inspect/execute 入口，按需查询资源与完整合同

### Requirement: 桌面渐进式交互
桌面 SHALL 提供“你想创作什么视频”的自然语言/附件入口与场景入口，并在同一项目工作台提供创作方案、脚本分镜、动画编辑、时间轴四个视图和右侧编辑面板，联动素材、预览、检查与任务；普通模式隐藏 Provider、IR 等技术细节，专家模式可查路线、授权、缓存与执行证据。错误 UI MUST 显示发生什么、影响哪些镜头/产物与下一步，支持关闭/崩溃/断线后定位最近 Revision 与 Job。

#### Scenario: 普通用户无需选择引擎
- **GIVEN** 用户从“你今天想创作什么视频？”开始并上传资料
- **WHEN** 系统推荐故事板和二维表现
- **THEN** 用户看到的是目标、样式、进度、缺失项与修改入口
- **AND** 不需要先理解 wgpu、Provider、Job 或媒体策略

#### Scenario: 无可用 AI 时隐藏入口
- **GIVEN** 未配置 LLM
- **WHEN** 用户打开项目工作台
- **THEN** 界面提供普通向导与手工编辑
- **AND** 不显示不可用的 AI 按钮或误导性状态，手工路径无需切换模式即可使用

### Requirement: R4 应用用例与错误语义
Base SHALL 提供 list_projects、resume_project、save_draft、preview_change、adopt_proposal、name_revision、fork_project、set_project_state、attach_asset、list_checks 与 recheck 应用用例，并由 Tauri/CLI 映射到受权能力；save_draft MUST 使用 expected_seq，adopt_proposal MUST 使用预期基线与草稿序号；失败 MUST 返回 draft_conflict、stale_proposal、target_missing、target_locked、project_read_only、project_busy、project_metadata_conflict、storage_unavailable、check_stale 或 check_incomplete。私有草稿、回收站与最近位置 MUST NOT 注册为公开 MCP 工具。

#### Scenario: 草稿保存回执与冲突
- **GIVEN** 一个已存在草稿序号 4 的项目目标
- **WHEN** 客户端以 expected_seq 4 调用 save_draft 且提交成功
- **THEN** 服务返回 draft_id、持久序号与宿主保存时间，界面显示“草稿已存本机 · 未采用”
- **AND** 过期或并发写入返回 draft_conflict，不覆盖新输入也不虚报成功

#### Scenario: 项目卡片与恢复位置
- **GIVEN** 工作区存在多个活动、归档和回收站项目，其中部分带草稿
- **WHEN** 调用 list_projects 或 resume_project
- **THEN** 只返回授权范围内卡片，含当前 head、草稿摘要与可恢复位置，计数只统计当前用户可见且可处理内容
- **AND** 继续编辑先恢复项目，再恢复上次可用位置，不把归档/回收站当作可写项目

#### Scenario: MCP 不暴露私人草稿
- **GIVEN** 外部 Agent 请求工具目录或尝试读取项目草稿、回收站与最近位置
- **WHEN** 它通过公开 MCP 访问
- **THEN** 这些私有对象不出现在工具目录或被结构化拒绝
- **AND** 公开 MCP 只映射已批准的高层能力，不提供重复的 inspect/execute 入口

#### Scenario: 版本与检查错误可操作
- **GIVEN** 采用或导出请求遇到目标已删除、草稿序号过期或检查快照陈旧
- **WHEN** 服务返回结构化错误
- **THEN** 错误包含原因、影响对象、可重试性与重新预演/重新选择/复查等下一步
- **AND** 错误不包含凭据，也不自动覆盖旧输入或静默保存新版本

#### Scenario: 项目资产引用幂等且拒绝越权
- **GIVEN** 项目 A 持有私有资产，项目 B 不在该资产的访问范围内
- **WHEN** 客户端以 request_key 调用 attach_asset 并以相同参数重试，随后项目 B 尝试引用该私有资产
- **THEN** 项目 A 的引用幂等返回且不重复登记，项目 B 的请求返回结构化授权错误与受影响范围
- **AND** 项目复制或恢复不继承私有资产权限

### Requirement: R4 四视图工作台与编辑上下文
桌面工作台 SHALL 以创作方案、脚本分镜、动画编辑、时间轴四个视图共享同一 Composition Revision，右侧唯一编辑面板 MUST 跟随选区与目标类型，同一时刻至多打开一个辅助抽屉；项目名 ▾ MUST 打开保存与版本，汇总未采用内容、命名版本与本项目交付。EditorContext 只保存工作区/项目/Revision、视图、稳定选区、播放头与请求代次，MUST NOT 进入创作事实或 Plan；切换视图、选区或播放头 MUST NOT 创建 Revision 或使生产缓存失效。手工路径始终可用，AI 只在配置后出现，不设置 AI/手工模式开关。

#### Scenario: 四视图共享同一目标
- **GIVEN** 用户在动画编辑中选中一个对象
- **WHEN** 切换到脚本分镜或时间轴
- **THEN** 右侧编辑面板与中间视图使用同一稳定目标，标题与可编辑项随目标类型变化
- **AND** 视图切换不创建 Revision、不使生产缓存失效；目标失效时退回所属镜头或项目概览并提示

#### Scenario: 迟到预览与切项目隔离
- **GIVEN** 项目 A 的 r2 上有一个请求代次 5 的预览在途
- **WHEN** 用户修改输入产生代次 6，或切换到项目 B
- **THEN** 代次 5 的迟到结果被丢弃，不绘制旧帧，不把 A 的选区或内容带入 B
- **AND** 切项目清理上一项目的抽屉、预览令牌与选区，异步预览按项目、版本、代次与帧校验

#### Scenario: 检查定位返回编辑
- **GIVEN** 视频检查中有一个绑定到具体镜头/对象的问题
- **WHEN** 用户点击该问题
- **THEN** 工作台切换到对应视图与目标，保留返回位置，焦点转到问题对象
- **AND** 不自动应用修复；关闭抽屉只恢复焦点，不丢弃候选

### Requirement: Assistant composer 自定义改写指令
已配置本机助手 SHALL 提供自定义文本指令输入，并将指令与绑定选区/源文本送入既有消息合同。结果 MUST 仍为绑定目标、Revision 与源文本快照的建议，经显式采用后进入候选预览；空或超长指令 MUST 在本地拒绝且不发请求。助手显隐、关闭和打开 MUST NOT 创建 preview。

#### Scenario: 自定义指令走同一绑定链路
- **GIVEN** 已配置本地 Provider，选中真实文本图层，输入“改得更口语化”
- **WHEN** 用户点击“按指令改写”
- **THEN** Provider 收到包含该指令的 system 消息与原始源文本的 user 消息
- **AND** 结果只在建议区，目标/源文本/Revision 变化后不得采用，显式采用后才进入候选

#### Scenario: 空或过长指令不请求
- **GIVEN** 自定义指令为空或超过 1200 字符
- **WHEN** 用户点击按指令改写
- **THEN** 显示本地化错误，Provider 调用次数不变

### Requirement: Candidate 影响摘要
候选预览 SHALL 展示真实 `changed_objects`、`affected_scene_ids` 与 `warnings` 的数量摘要；字段缺失按 0 显示，不得伪造影响范围或从对象列表猜造场景。

#### Scenario: 影响摘要取真实 preview 结果
- **GIVEN** Host 返回 2 个 changed_objects、1 个 affected_scene_id 与 1 条 warning
- **WHEN** 候选面板显示该预览
- **THEN** 摘要显示 2 个对象、1 个场景、1 条警告

### Requirement: CLI 与 Headless 契约
CLI SHALL 使用同一应用契约，提供 JSON 输出与明确退出码；长任务 MUST 可返回 job_id 或等待至终态并保留结果引用，非交互模式缺少授权 MUST 以结构化错误退出；交互审批 MUST 使用用户可信渠道，自动化 MUST NOT 绕过桌面权限。诊断与日志默认写 stderr 并脱敏。

#### Scenario: 非交互任务尚未授权
- **GIVEN** 一个需要远程外发的 CLI 生产命令在没有授权的情况下运行
- **WHEN** 非交互模式请求执行
- **THEN** CLI 返回结构化授权错误与非零退出码
- **AND** 不发起外发、不产生收费

#### Scenario: 长任务返回可跟踪句柄
- **GIVEN** 用户运行一个耗时渲染命令且未要求等待
- **WHEN** 命令立即返回
- **THEN** 输出包含 job_id 与稳定的查询方式
- **AND** 后续独立调用可查询、取消或读取结果

### Requirement: 宿主接入与能力包管理
Base SHALL 提供一个实测宿主 Plugin/Skill 与最小能力包管理：宿主插件只负责命令、协议版本、安装入口与兼容提示，Skill 只承载工作流知识；能力包 MUST 版本化、校验来源/哈希/许可/SBOM、探测兼容性并支持安装、禁用与卸载，卸载 MUST NOT 破坏历史 Artifact。可选组件失败不得阻止核心编辑，历史 Revision 在缺少原能力时仍可读但重渲染必须报告缺口。

#### Scenario: 移除三维包后历史可读
- **GIVEN** 一个项目曾使用可选 3D 包并已有成片
- **WHEN** 用户卸载该包后打开项目
- **THEN** 历史 Revision 与已交付产物仍可读
- **AND** 重渲染明确提示缺少原能力，不静默改用 2D

#### Scenario: 插件不能绕过权限
- **GIVEN** 一个宿主插件或 Skill 声明“自动完成并上传”
- **WHEN** 它通过 MCP 调用上传或远程步骤
- **THEN** 仍由 Policy 检查并用可信渠道取得授权
- **AND** Skill 自身的措辞不构成授权
