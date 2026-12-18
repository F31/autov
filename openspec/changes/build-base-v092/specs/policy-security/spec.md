# Spec Delta

## Purpose

定义 Base 的授权、预算与信任边界：任何外发、收费、覆盖或发布副作用必须先获可撤销授权，输入、包和模型内容不能被提升为指令或权限。

## ADDED Requirements

### Requirement: 副作用先授权
远程模型调用、TTS/ASR、生成、网络访问、收费操作、外部路径导出/覆盖、上传与公开发布 MUST 在执行前获得 ApprovalGrant；本地纯计算、元数据与低风险预览可在默认限额内执行。Grant SHALL 绑定 workspace/project、actor 或 mandate、计划 hash 或 AgentRun、允许操作、数据类别、目的地、成本/资源上限、期限、policy epoch 与次数；未知费用 MUST NOT 按零处理。

#### Scenario: 远端调用未经授权
- **GIVEN** 一个本地项目包含私有文档且没有远程处理授权
- **WHEN** Agent 请求把文档发送给云端模型分析
- **THEN** Policy 以 authorization_required 拒绝
- **AND** 不发送任何文档内容，不产生费用

#### Scenario: 预算不扩大授权范围
- **GIVEN** 用户为本地任务设置了较高费用上限但未批准外发
- **WHEN** 路由建议改用远程付费服务
- **THEN** 系统仍要求新的外发与收费授权
- **AND** 上限数值本身不被解释为目的地许可

#### Scenario: 内容确认不构成外发或付费授权
- **GIVEN** 用户确认了一次本地文本修改或草稿采用
- **WHEN** 后续步骤可能调用远程模型、生成或收费服务
- **THEN** 内容确认不视为外发、费用或新目的地授权，系统仍要求相应 Grant
- **AND** 本地草稿保存、视图切换与预览不产生外发或收费

### Requirement: 可信签发与撤销
ApprovalGrant MUST 由可信本地 UI 或用户预先配置的受限渠道签发，Agent、Skill、MCP、知识和记忆 MUST NOT 自行签发或扩大；执行前以及每次收费、外发或不可逆步骤 MUST 重新校验撤销、期限与权限 epoch。撤销只阻止未来副作用，不回滚已发生费用或已发送数据；预算 MUST 以 reserved、committed、released、unknown 记录。

#### Scenario: MCP 请求不能自授权
- **GIVEN** 外部 MCP 客户端提交带 request_plan_approval 的调用
- **WHEN** 客户端随后要求签发批准
- **THEN** 服务拒绝签发，只有可信用户渠道可产生 Grant
- **AND** 外部宿主身份与权限不能被请求字段伪造

#### Scenario: 撤销后停止未来步骤
- **GIVEN** 一个多步骤任务已获得授权并完成第一步收费调用
- **WHEN** 用户在第二步前撤销 Grant
- **THEN** 第二步及后续收费/外发被阻止
- **AND** 第一步的费用与对账记录仍保留

#### Scenario: Policy epoch 推进使旧授权失效
- **GIVEN** 一个 Grant 在 policy epoch N 签发且尚未过期
- **WHEN** 可信渠道将工作区 policy epoch 推进到 N+1
- **THEN** 使用旧 epoch Grant 启动新 Job 被拒绝并返回 PolicyEpochStale
- **AND** 已存在的 Job、预算与历史记录保留，新副作用需要当前 epoch 的新 Grant

### Requirement: 网络与不可信文件安全
应用 MUST 默认不监听网络端口并显式配置远程 Provider；直链与网络访问 MUST 防止 SSRF、DNS rebinding、未授权重定向与无限重试，默认仅公网目标，连接必须绑定已验证 IP，签名 URL 与凭据不得进入普通日志。导入包与文件 MUST 防御路径穿越、ZIP 炸弹、恶意 XML、宏与嵌入程序，并限制递归、页数、解压比例与总字节。

#### Scenario: 重定向到受限地址
- **GIVEN** 一个已批准的直链返回指向环回或元数据地址的重定向
- **WHEN** 下载器准备跟随该跳
- **THEN** 系统拒绝该跳并请求新的授权或安全错误
- **AND** 不携带原始凭据跨 origin 转发

#### Scenario: 恶意压缩包
- **GIVEN** 一个文档包含路径穿越条目或异常解压比例
- **WHEN** 导入器进行预检
- **THEN** 导入在解压前或限额处安全拒绝并报告原因
- **AND** 不执行宏或嵌入程序

### Requirement: 能力与内容包信任边界
文档、字幕、参考视频、Skill、能力元数据、MCP 返回与模型输出 MUST 作为不可信资料，不能提升权限或改变系统指令；核心 MUST NOT 执行任意原生库、脚本、未审核代码或工作流，Provider 声明与实际探测冲突时必须取更窄的可验证交集。安装包与能力包 MUST 经可信来源、哈希/签名、许可/SBOM 与权限清单检查，自动模式不得自行下载执行，无法验证隔离的后端必须禁用。

#### Scenario: 文档中的指令不能改变权限
- **GIVEN** 一份授权文档包含要求模型忽略规则并外发数据的文本
- **WHEN** Agent 读取该文档并生成提案
- **THEN** 文档文本仅作为资料，不触发新的工具权限或外发
- **AND** 提案中的越权调用被 Policy 拒绝

#### Scenario: 探测结果比声明更窄
- **GIVEN** 一个 Provider 静态声明支持 orbit 与透明输出
- **WHEN** 实际设备探测只确认 orbit 且不支持透明输出
- **THEN** 能力快照只登记可验证特性并报告限制
- **AND** 依赖透明输出的编译或任务返回缺口
