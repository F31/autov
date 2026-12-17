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
桌面 SHALL 提供“你想创作什么视频”的自然语言/附件入口与场景入口，并在同一项目工作台联动素材、故事板、画布、预览、时间轴、属性与任务；普通模式隐藏 Provider、IR 等技术细节，专家模式可查路线、授权、缓存与执行证据。错误 UI MUST 显示发生什么、影响哪些镜头/产物与下一步，支持关闭/崩溃/断线后定位最近 Revision 与 Job。

#### Scenario: 普通用户无需选择引擎
- **GIVEN** 用户从“你今天想创作什么视频？”开始并上传资料
- **WHEN** 系统推荐故事板和二维表现
- **THEN** 用户看到的是目标、样式、进度、缺失项与修改入口
- **AND** 不需要先理解 wgpu、Provider、Job 或媒体策略

#### Scenario: 无可用 AI 时隐藏入口
- **GIVEN** 未配置 LLM
- **WHEN** 用户打开项目工作台
- **THEN** 界面提供普通向导与手工编辑
- **AND** 不显示不可用的 AI 按钮或误导性状态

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
