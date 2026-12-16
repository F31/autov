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
