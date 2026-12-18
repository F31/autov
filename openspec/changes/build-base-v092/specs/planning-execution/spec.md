# Spec Delta

## Purpose

定义 Base 的 Operation/Preparation/Production 计划、计划身份、采用与审批、Job/Attempt/Lease 以及崩溃和远程不确定状态的可靠处理。

## ADDED Requirements

### Requirement: 三类计划与类型化作用域
Plan SHALL 使用 PlanEnvelope 携带 plan_id、scope、purpose、版本化 body 与规范化合同字段；Operation、Preparation、Production 必须是互斥的 typed body。无项目导入、代理、探测和素材预览 MUST 使用工作区 OperationPlan 且不创建 Revision，项目预览 MUST 固定 Revision，Production MUST 处于 Project scope 并固定 Revision；非法 scope/body 组合必须拒绝。

#### Scenario: 工作区探测不创建项目
- **GIVEN** 用户仅要求探测一个本地视频并生成缩略图
- **WHEN** 启动对应的 OperationPlan
- **THEN** 计划处于 Workspace scope 且不引用 project_id 或 revision_id
- **AND** Job 成功后只登记资产与技术 Artifact，不创建项目或修订

#### Scenario: 非法作用域组合
- **GIVEN** 一个带 ProductionSpec 但 scope 为 Workspace 或缺少固定 Revision 的计划
- **WHEN** Schema 与编译器校验该计划
- **THEN** 计划被拒绝并返回计划结构错误
- **AND** 不进入 Job 调度

### Requirement: 计划身份与规范化哈希
Plan 身份 MUST 由规范化合同计算，包含 scope/purpose、完整图与参数、输入哈希、合同绑定、转换损失、能力/编译器/Provider/适配器版本、输出与验收、授权边界/目的地/数据范围、副作用、成本/资源上限、有效期与替代白名单；默认值 MUST 先解析再计算，plan_id、创建时间、Job、批准凭证、PlanEstimate、ExecutionRecord 与自身哈希 MUST 排除。

#### Scenario: 运行观察不改变计划身份
- **GIVEN** 一个已批准 ProductionPlan
- **WHEN** 缓存命中、估算耗时、实际资源或 ExecutionRecord 更新
- **THEN** 完整规范化 Plan hash 保持不变
- **AND** 写入数据库的运行观察不要求重新审批

#### Scenario: 修改授权边界产生新身份
- **GIVEN** 原计划包含固定的成本上限、数据目的地与有效期
- **WHEN** 用户提高成本上限或新增外发目的地
- **THEN** 系统生成新的 canonical hash 并要求新的授权
- **AND** 不沿用旧 ApprovalGrant

### Requirement: 采用与最终编译边界
凡影响台词、音频、字幕/Cue、镜头、素材、时长、来源或可编辑参数的准备结果 SHALL 经 adopt_prepared_artifacts 提交新 Revision；未采用候选、技术探测、Proxy、缓存与诊断 MUST NOT 创建 Revision。最终 Compiler MUST 只读取固定 Revision、已采用资产与必要技术证据，缺输入返回 missing_inputs，且 MUST NOT 隐式调用 TTS、ASR、生成或其他模型。

#### Scenario: 未采用配音不进入成片
- **GIVEN** 准备 Job 产生了新的配音候选但用户尚未采用
- **WHEN** 生产编译基于旧 Revision 执行
- **THEN** 编译图不包含该候选音频或由其派生的 Cue
- **AND** 候选保留为可预览 Artifact，直到显式采用

#### Scenario: 生成素材采用固定 Blob
- **GIVEN** 生成候选已被采用且原始配方与 seed 已记录
- **WHEN** 后续生产再次使用该素材
- **THEN** 系统使用已采用的固定 Blob 哈希
- **AND** 不因重新执行配方而悄悄替换像素

### Requirement: 导出版本绑定与未采用内容隔离
正式导出 MUST 等待在途明确提交，并在刷新持久 head 与个人草稿后由用户确认固定 revision_id；存在未采用草稿或候选时 MUST 告警并允许“查看草稿”或“继续导出已采用版”，head 变化时 MUST 要求重新选择，不得静默漂移到最新版本。Plan 身份与正式输入 MUST 只含固定 Revision、已采用资产/派生证据、输出合同与授权边界，草稿、提案、EditorContext、检查列表、估算与保存时间 MUST NOT 参与；独立预览 MUST 标明未采用且不得登记为交付。空项目或无有效内容 MUST NOT 生成成功交付。

#### Scenario: 有草稿时导出仍使用确认版本
- **GIVEN** 项目同时存在已采用 V4、已编辑的 V5 与未采用草稿
- **WHEN** 用户确认导出 V4
- **THEN** Plan 与成片只包含 V4 的已采用内容，草稿与 V5 保留
- **AND** 旧交付记录与验收不继承到新版本，未采用内容不进入正式图

#### Scenario: head 变化要求重新选择
- **GIVEN** 用户选择了“导出当前最新版”且当时 head 为 r4，随后 head 前进到 r5
- **WHEN** 正式导出启动
- **THEN** 系统要求重新选择明确版本，不静默改为 r5
- **AND** 用户明确选择历史版本时可按该固定版本解析，但不与最新版混用

#### Scenario: 空项目不能生成成功任务
- **GIVEN** 项目只有草稿或空场景且没有可导出的已采用内容
- **WHEN** 用户请求导出
- **THEN** 系统阻止创建空白成功任务并引导先编辑与采用
- **AND** 不登记成品、交付或验收成功状态

#### Scenario: 未采用预览不是交付
- **GIVEN** 用户在一个带未采用候选的独立预览作用域查看片段
- **WHEN** 预览完成
- **THEN** 结果带“未采用预览”标识，不创建 DeliveryRevision 或 AcceptanceReport
- **AND** 预览不进入正式 PublishKit，也不被当作已确认交付

### Requirement: 审核 recipe 必要前置复用
M1 审核 recipe SHALL 在固定完整规范化输入、预算与规则版本下，仅对同一权限域、输入 hash、规范参数、实现版本与合同相同的纯计算前置共用一个编译节点；无法证明相同则保守执行。跨 Plan 复用只经 Content、既有缓存与依赖规则；外发、付费、发布等副作用 MUST NOT 仅凭参数相同合并或免授权，缓存命中与共享前置 MUST NOT 改变承诺图/Plan hash 或跳过强制验收。

#### Scenario: 同输入纯计算前置共享
- **GIVEN** 一个审核 recipe 的两个分支引用完全相同的已批准纯计算前置
- **WHEN** 编译生成执行图
- **THEN** 该前置只保留一个节点并记录依赖来源，两个分支共享其固定输出
- **AND** 不改变 Plan hash、文件权限或审批范围

#### Scenario: 副作用或未知相同不能合并
- **GIVEN** 两个步骤参数相同但会产生外发或收费，或无法证明实现版本与输入完全相同
- **WHEN** 编译器进行复用判断
- **THEN** 系统不合并节点、不免除授权并保守保留所需执行
- **AND** 缓存命中仍执行强制验收

### Requirement: 已批准白名单内的等价替代
仅当计划在批准前明确声明替代白名单，且触发条件、输出合同、质量、费用/资源与权限边界仍满足时，系统 SHALL 在同一 Plan 内记录并执行已批准的等价备用；实际路线 MUST 写入 ExecutionRecord，不改变 Plan hash。真实 3D 后端之间、语义变化或超出批准边界的替代 MUST NOT 被视为同一计划的等价备用。
#### Scenario: NVENC 不可用改用已批准软件编码
- **GIVEN** 计划已声明 NVENC 不可用时允许软件编码且输出合同不变
- **WHEN** 实际探测发现 NVENC 不可用
- **THEN** 系统按批准白名单使用软件编码并通过实际输出验收
- **AND** 触发原因与实际路线写入 ExecutionRecord，计划 hash 不变

#### Scenario: 真实三维后端切换不视为等价
- **GIVEN** 一个已批准的 3D 计划绑定了某个真实后端
- **WHEN** 该后端不可用而另一个后端已安装
- **THEN** 系统返回结构化缺口并要求新计划/hash、授权与缓存隔离
- **AND** 不在原计划内静默换用另一后端

### Requirement: 启动事务与幂等
start_preparation 与 start_production SHALL 在同一个 SQLite 事务中检查计划、授权、有效期与幂等键，消费或预留授权与预算、创建 Job 与 outbox 并提交；同作用域同键同规范化参数 MUST 返回原 Job，不同参数返回冲突；任一步失败全部回滚，任意外部调用 MUST 位于事务提交之后。

#### Scenario: 创建 Job 后失败不重复扣费
- **GIVEN** 一次启动请求已完成授权消费但没有写入 Job
- **WHEN** 事务内在 Job 写入处注入故障
- **THEN** 授权消费、预算预留、Job 与 outbox 全部回滚
- **AND** 客户端用同一幂等键重试时只产生一次有效扣费与一个 Job

#### Scenario: 重复启动请求返回原 Job
- **GIVEN** 相同 actor、作用域、操作与幂等键已经成功启动一个 Job
- **WHEN** 客户端重复提交完全相同的参数
- **THEN** 服务返回原 Job 与相同结果引用
- **AND** 不新增 Job、不再次预留预算

### Requirement: 计划观察、路线诊断与审批快照
PlanEstimate、RouteDecision 与 ApprovalSnapshot SHALL 是从不可变 Plan 与其授权状态派生的观察，不参与 Plan hash，也不得扩大计划边界。刷新估算 MUST NOT 改变 Plan 身份；RouteDecision SHOULD 解释节点绑定、不可用 Provider/能力与缺口；ApprovalSnapshot SHOULD 关联必需动作、当前 Grant 与 policy epoch。StartJob MUST 继续重新校验 Grant 的 Plan hash、期限、撤销与 policy epoch，过期、撤销或不匹配的授权不得启动 Job。

#### Scenario: 刷新估算不改变计划身份
- **GIVEN** 一个已持久化且 hash 固定的 Production Plan
- **WHEN** 用户刷新 PlanEstimate 或记录新的 RouteDecision
- **THEN** 新观察记录关联同一 plan_id/plan_hash，但 Plan 本身与 hash 保持不变
- **AND** 观察不得成为执行合同的第二事实源

#### Scenario: 路线诊断解释缺口
- **GIVEN** Plan 绑定的 Provider 版本/build 不在当前能力快照中
- **WHEN** 专家请求 Plan 的 RouteDecision
- **THEN** 诊断列出不可用路线与结构化缺失要求，并引用 Plan 与能力快照证据

#### Scenario: 过期或不匹配审批快照不能启动 Job
- **GIVEN** Grant 已过期、已撤销、属于旧 policy epoch 或绑定了另一个 Plan
- **WHEN** 客户端尝试使用该 Grant 启动 Job
- **THEN** 启动被拒绝且不创建 Job 或预算预留

### Requirement: CapabilityRegistry 与能力快照
系统 SHALL 提供 Provider/能力/版本/健康/特性/设备类别的注册表与快照；登记 MUST 以当前声明能力与已安装 Provider 的可验证交集为准，未知能力不得标记为支持，资源忙 MUST 与未安装区分。探测入口 MUST 经可信本地渠道并产生可追溯快照 hash；探测不得借注册表扩大 Plan/Policy 权限。

#### Scenario: 声明存在但 Provider 未安装
- **GIVEN** 声明目录包含 `source.fetch`，当前 Host 未配置该 Provider
- **WHEN** 生成能力快照
- **THEN** 对应条目健康为 `not_installed`，`supports("source.fetch")` 为 false

#### Scenario: 活动 Lease 标记资源忙
- **GIVEN** 一个 Plan 节点持有有效 Lease
- **WHEN** 生成能力快照
- **THEN** 对应能力健康为 `busy`，而不是 `not_installed` 或 `available`

#### Scenario: 探测必须经可信渠道
- **GIVEN** 普通 IPC 客户端请求探能力并持久化快照
- **WHEN** 调用探测请求
- **THEN** 返回 `AuthorizationRequired`；可信本地渠道确认后才持久化快照与 hash

#### Scenario: 类型化启动入口拒绝错配计划
- **GIVEN** 已持久化的 PreparationPlan 与 ProductionPlan
- **WHEN** 客户端使用 start_preparation 或 start_production 提交与 Plan body 不匹配的计划
- **THEN** 启动返回结构化 ValidationFailed，不创建 Job、Outbox 或预算预留
- **AND** 匹配的入口创建对应 JobKind，重复请求返回原 Job 且不重复扣费

### Requirement: Job 与 Attempt 只引用计划
Job MUST 只保存 plan_id/plan_hash 与运行状态并引用 Plan 的不可变图，不得持久化第二份节点合同、依赖、参数、路线或限额；每个节点尝试由 JobNodeAttempt 记录，只有 Job 组件能修改 Job/Attempt 状态，终态成功后不得回退。取消与最终提交的竞争必须原子裁定，技术成功与人工审阅结果必须分离。

#### Scenario: 恢复不能改写图
- **GIVEN** 一个运行中的 Job 在其计划节点完成后崩溃并恢复
- **WHEN** 调度器重新读取任务
- **THEN** 节点合同、依赖、绑定与限额仍来自原 Plan
- **AND** 任何扩展图或替换绑定的请求被拒绝

#### Scenario: 取消与提交竞争
- **GIVEN** Worker 已提交最终结果而取消请求同时到达
- **WHEN** Job 组件裁定两个操作
- **THEN** 只有一个终态成立；若提交已成功，取消返回 already_terminal
- **AND** 不出现成功后又变为已取消或重复提交

### Requirement: Lease 围栏与 Worker 隔离
Scheduler SHALL 用事务 CAS 认领节点尝试并发放带 job、节点、attempt、epoch 与期限的 Lease；Worker MUST 心跳续租、只写受管 staging、不得持有 DB 写凭据，结果 MUST 经 Core 校验租约、路径、格式、哈希与输出规格后提交；旧 epoch 的迟到结果、超时进程与被终止 Worker MUST 被拒绝或回收，重试 MUST 保持同一 Plan 与已批准白名单。

#### Scenario: 迟到结果被旧 epoch 拒绝
- **GIVEN** 一个 Worker 的租约已过期，调度器已为新 attempt 发放更高 epoch
- **WHEN** 旧 Worker 提交原 attempt 的结果
- **THEN** Core 以 lease_epoch 不匹配拒绝该结果
- **AND** 当前 attempt 与新结果不受影响

#### Scenario: 取消回收进程树
- **GIVEN** 一个本地媒体 Worker 正在运行并被取消
- **WHEN** 取消信号与超时策略执行
- **THEN** 该 Worker 进程树被终止并释放资源租约
- **AND** 延迟写入 staging 的输出不会成为已提交 Artifact

### Requirement: 提交一致性与未知远程对账
Worker 输出 SHALL 先持久化到 staging，经哈希与校验后原子移入受管 Blob，再通过同一 DB 事务登记 Artifact、引用、节点结果与 outbox；启动恢复 MUST 核对 journal、DB 与 Blob。远程调用 MUST 先持久化 operation_id、请求指纹与供应商任务 ID；状态未知 MUST 进入 reconciling，保留未知费用，未确认前不得自动重复提交。

#### Scenario: DB 提交前崩溃
- **GIVEN** 一个渲染段已写入受管 Blob 但节点结果事务崩溃
- **WHEN** Host 重启恢复
- **THEN** 未登记 Blob 被识别为可回收候选或隔离
- **AND** Job 不宣称该节点已成功

#### Scenario: 远程状态未知
- **GIVEN** 一次收费远程生成已发送但服务端状态查询超时
- **WHEN** Job 进入恢复流程
- **THEN** 状态变为 reconciling，预算保留为未知
- **AND** 在人工证据或服务端确认前不重复提交同一请求
