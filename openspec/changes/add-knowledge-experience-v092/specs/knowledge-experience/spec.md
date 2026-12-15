# Spec Delta

## Purpose

定义 P1 知识与经验增强：在权限、来源、版本和人工审核约束下扩展知识生命周期、检索、项目摘要与经验复用，并让任何自动归纳或统计路由都可回退到 Base 固定策略。

## ADDED Requirements

### Requirement: 通用知识生命周期与版本
KnowledgeEntry MUST 具备 candidate/reviewed/stale/revoked 状态、版本、来源/权利/定位、适用范围与审核记录；更新 MUST 创建新版本且可回滚，撤销或过期条目 MUST 不再作为有效依据。知识/摘要/经验 MUST 按 workspace/project/actor 隔离，查询前后均校验权限，禁止通过命中计数、摘要或历史结果泄漏跨域存在。
#### Scenario: 撤销知识立即失效
- **GIVEN** 一个已审核的 KnowledgeEntry 被授权项目引用
- **WHEN** 审核者撤销该条目
- **THEN** 后续检索与 ContextBundle 不再包含它
- **AND** 已交付历史的最小合法审计仍保留，新任务不依赖已撤销结论

### Requirement: 收益驱动的增强检索
大规模 FTS、专业文档 RAG、本地 Embedding/混合召回与重排 MUST 在独立实验证明收益后逐项启用；检索结果 MUST 带来源与定位并经二次权限校验，模型推断不替代事实；中文短词/术语与权限 fixture MUST 验证，收益不足或不可靠时必须可回退到 Base 标签/关键词/直接引用且不得虚构精确检索结果。
#### Scenario: 检索增强不可用
- **GIVEN** 一个项目启用了增强检索，但 Embedding 服务不可用
- **WHEN** 用户检索专业资料
- **THEN** 系统按策略回退到可用的标签/关键词检索或报告能力缺口
- **AND** 不返回无来源的模型摘要冒充检索结果

#### Scenario: 检索收益对照失败
- **GIVEN** 同一模型与任务的有/无增强检索对照完成
- **WHEN** 结果未显示质量/成本收益
- **THEN** 该增强不成为默认，不宣称已提升
- **AND** 保留 Base 固定路径与失败记录

### Requirement: 派生项目摘要无权威
项目自动摘要 MUST 只由当前 Goal/Revision/Content 与授权知识派生，附带源 revision/hash 可重建，MUST NOT 成为脚本、资产或执行状态的权威；Agent 恢复或计划编译 MUST 重新读取当前 Revision/Job/授权，摘要过期或缺失 MUST NOT 改变项目事实。
#### Scenario: 摘要过期
- **GIVEN** 一个项目摘要在 Revision r3 时生成而当前为 r5
- **WHEN** Agent 恢复并引用该摘要
- **THEN** 系统将摘要标为 stale 并重新读取 r5 或重新生成
- **AND** 不把旧摘要写入 Composition 或 Job

### Requirement: 经验候选与审核治理
经验候选 MUST 从真实执行/审阅统计派生并记录样本数、失败数、设备、版本、质量配置与适用范围，只有经审核、版本化和有效期确认后才能成为知识引用；系统 MUST NOT 在线训练、自修改 Skill/Compiler/Policy 或把单次成功/用户接受当作优化依据；统计辅助路由和 Skill 改进 MUST 是受约束的提案，可回退固定策略。
#### Scenario: 自动归纳的经验未审核
- **GIVEN** 系统归纳出一条“某 Provider 在同类任务更快”的候选经验
- **WHEN** 后续任务路由
- **THEN** 未审核候选不改变默认选择或权限
- **AND** 只有审核者在范围内确认后才作为可检索证据

#### Scenario: 经验过期
- **GIVEN** 一条经验登记的设备/Provider 版本已不再适用
- **WHEN** 系统在当前版本上路由
- **THEN** 过期经验不覆盖当前探测或硬约束
- **AND** 记录其失效/回退原因
