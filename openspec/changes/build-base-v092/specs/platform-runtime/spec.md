# Spec Delta

## Purpose

定义 Base 的本地运行底座：单一可写宿主、最小微内核、跨组件事务、崩溃恢复与可重放事件，使桌面、CLI 和 MCP 共享唯一权威状态。

## ADDED Requirements

### Requirement: 单工作区单写宿主
一个工作区在任一时刻 SHALL 只有一个可写 Core Host；桌面、CLI 与 MCP 入口 MUST 连接或拉起该宿主并完成工作区、协议与实例 epoch 握手，不得各自初始化可写状态。

#### Scenario: 第二入口连接既有宿主
- **GIVEN** 工作区已有一个活动的 Core Host
- **WHEN** 另一个入口用同一工作区启动
- **THEN** 它连接到现有宿主并校验 workspace、协议版本和实例 epoch
- **AND** 不创建第二个 SQLite writer、调度器或可写工作区

#### Scenario: 残留锁不构成存活证明
- **GIVEN** 工作区存在残留锁文件但原进程已不存在
- **WHEN** 新宿主尝试获取 OS 级独占锁
- **THEN** 它确认没有活动持有者并恢复启动
- **AND** 不因锁文件存在而误判宿主存活

### Requirement: 最小微内核装配
内核 SHALL 只提供组件/能力/契约登记、配置、运行上下文、事件信封、健康与受信任扩展装载，并维护注册、解析、初始化、就绪、降级、排空、停止和失败生命周期；内核 MUST NOT 承载项目、创作、计划、Job 或渲染业务。

#### Scenario: 可选组件失败
- **GIVEN** 一个非必需 Provider 或内容包初始化失败
- **WHEN** 系统装配完成
- **THEN** 核心仍进入就绪状态
- **AND** 该组件被标记为不可用，受其影响的能力返回结构化缺口

#### Scenario: 必需组件失败
- **GIVEN** 一个必需核心组件无法初始化
- **WHEN** 启动检查执行
- **THEN** 系统只允许进入诊断或安全只读模式
- **AND** 不创建新的生产 Job

### Requirement: 显式单位事务边界
跨组件写入 SHALL 由 Application UseCase 编排，并在同一个实际 SQLite 事务内通过各状态所有者的仓储端口完成；Domain 与 Application 端口 MUST NOT 暴露 SQL、原始连接或提交能力，网络与 Worker 执行 MUST 位于事务外。

#### Scenario: 事务中途失败全部回滚
- **GIVEN** 一个用例需要同时更新 Revision 与幂等记录
- **WHEN** 第二个仓储写入发生故障
- **THEN** 第一个写入、head 更新与 outbox 记录全部回滚
- **AND** 外部没有产生新的项目事实或成功事件

#### Scenario: 仓储不得私开连接提交
- **GIVEN** 一个 Unit of Work 持有真实 SQLite 事务
- **WHEN** 组件仓储被调用
- **THEN** 所有仓储共享该事务且不能自行 commit
- **AND** CI 依赖检查与故障注入测试验证这一约束

### Requirement: 崩溃恢复与备份
Host SHALL 通过 intent/commit journal 协调 Blob 与 SQLite，启动时核对未登记或缺失对象；备份 MUST 使用一致性 SQLite 快照与引用 Blob 清单，恢复后校验内容哈希，损坏对象不得标记为成功。

#### Scenario: 提交前崩溃
- **GIVEN** Blob 已原子移动到受管目录但 DB 事务尚未提交
- **WHEN** Host 重启并检查 journal
- **THEN** 未登记 Blob 被隔离或按宽限期回收
- **AND** 不出现已登记但不可读的 Artifact

#### Scenario: 恢复备份发现缺失
- **GIVEN** 一致性备份被恢复到新目录，但某个被引用 Blob 缺失或哈希不符
- **WHEN** 恢复校验执行
- **THEN** 系统明确报告损坏并拒绝把相关产物标为可用
- **AND** 保留可恢复的其他数据，不静默删除

### Requirement: 草稿、版本与项目状态持久化
SQLite 活跃 Schema SHALL 为项目元数据/状态与 metadata_version、EditingDraft、ProposalRecord、NamedVersion、项目资产引用与个人恢复位置提供权威存储与查询索引；草稿写入 MUST 经 Unit of Work 与 draft_seq 条件更新，request_key 幂等重试返回原回执，回执只在事务提交后返回。备份与恢复 MUST 覆盖项目状态、历史、命名版本、项目资产引用与显式选择的草稿、校验引用哈希，恢复为新项目并记录来源项目/Revision，MUST NOT 继承来源的授权、运行租约、Job、费用、审批或交付记录，也不得继承来源项目的私有资产权限。

#### Scenario: 草稿条件写入与故障回滚
- **GIVEN** 某草稿当前序号为 4
- **WHEN** 客户端以 expected_seq 4 保存并在写入中注入存储故障
- **THEN** 不产生新草稿、序号或成功回执，调用方保留输入并可显式重试
- **AND** 成功重试后只新增一次序号，旧回执不能覆盖更新后的内容

#### Scenario: 个人恢复位置可重启读取且不改创作事实
- **GIVEN** 项目在 r2 上保存了作者的视图、稳定选区与播放头
- **WHEN** 应用重启后按工作区/项目/作者读取恢复位置，或再次保存新位置
- **THEN** 返回该作者最后保存的视图、选区与播放头，其他作者和项目不可见
- **AND** Revision、metadata_version 与生产指纹不因保存视图、选区或播放头而变化

#### Scenario: 候选采用原子提交与回执丢失
- **GIVEN** 一个待处理候选绑定输入草稿和基准 Revision
- **WHEN** 采用在写入 Revision/head/草稿之后注入存储失败，或成功后回执丢失
- **THEN** 失败时 head、Revision、候选状态与输入草稿均保持原样，不出现部分提交
- **AND** 同幂等键重试只产生一个 Revision 并返回同一结果

#### Scenario: 备份包含命名版本与所选草稿
- **GIVEN** 项目具有命名版本、选定草稿与交付记录
- **WHEN** 用户执行一致性备份并恢复到新项目
- **THEN** 项目状态、历史、命名版本、所选草稿、项目资产引用与内容哈希在哈希校验后恢复，并记录来源项目/Revision，原项目保持不变
- **AND** 恢复不包含可用授权、运行租约、Job、审批、交付、自动继续的付费任务、未选择的草稿或来源项目私有资产权限

#### Scenario: 项目状态与元数据版本 CAS
- **GIVEN** 项目元数据版本为 7
- **WHEN** 一个基于版本 7 的改名/归档请求在版本已前进后提交
- **THEN** 请求返回冲突且不改变状态，客户端可重新读取后重试
- **AND** 归档或回收站状态阻止新写入与生产，在途任务按原授权处理

### Requirement: 活跃 Schema 与一次性迁移
后续重构 SHALL 以 V0.9.6 当前基线作为唯一活跃数据库/API/Composition/Pack Schema，不保留逐版本运行时兼容链或永久旧字段分支；升级 MUST 先备份，通过一次性版本化迁移或保留原文件只读处理，迁移失败 MUST 回滚并保留可读备份。浏览器原型的 localStorage 数据 MUST NOT 自动导入正式工作区。

#### Scenario: 旧快照不再形成运行时兼容负担
- **GIVEN** 一个早于当前基线的 Composition、Pack 或数据库快照
- **WHEN** 当前基线运行时打开或校验它
- **THEN** 运行时拒绝该旧版本，或仅由一次性离线迁移器转换/只读保留
- **AND** 不保留逐版本兼容分支与双重字段解释，不静默改写历史 Revision

#### Scenario: 迁移失败回滚并保留备份
- **GIVEN** 一次工作区升级在 Schema 迁移中途失败
- **WHEN** 系统执行回滚与恢复检查
- **THEN** 原数据库与可读备份保留，项目不进入可用新版本状态
- **AND** 用户可查看失败原因并以备份恢复或只读方式继续排查

#### Scenario: 原型数据不自动进入正式工作区
- **GIVEN** 浏览器原型中存在 localStorage 演示项目
- **WHEN** 正式桌面端首次打开工作区
- **THEN** 系统不自动导入这些演示数据，正式项目仍由 Core Host 管理
- **AND** 原型状态不构成正式 Revision、草稿回执或交付记录

### Requirement: 事件与审计游标
领域事件 SHALL 使用统一信封并携带关联与因果关系；事务 outbox MUST 以至少一次方式投递，消费者按 event_id 幂等，过期游标须返回完整快照提示，大型媒体与凭据 MUST NOT 进入事件 Payload。

#### Scenario: 断线后游标过期
- **GIVEN** 客户端持有已过期的读取游标
- **WHEN** 客户端请求增量事件
- **THEN** 服务返回游标过期提示或要求读取完整快照
- **AND** 不返回不完整增量并误导客户端

#### Scenario: 事件重复投递
- **GIVEN** 同一事件因 outbox 重试被投递两次
- **WHEN** 读模型消费者处理第二次投递
- **THEN** 它按 event_id 去重
- **AND** 业务权威状态不因事件重复而改变

#### Scenario: 事件信封只携带有限引用
- **GIVEN** 一个含大型媒体或凭据来源的领域操作需要发出事件
- **WHEN** 系统生成并校验 EventEnvelope
- **THEN** 事件只携带受限的 payload_ref 与关联/因果 ID，内联 data/base64 引用被拒绝
- **AND** 消费者通过受控引用读取内容，不从事件信封获得大媒体或凭据本体
