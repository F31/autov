# Proposal

## Why
Base 已验证最小标签/直接引用、显式偏好与真实 Job 统计，但通用 KnowledgeEntry 生命周期、项目自动摘要、跨项目审核经验、专业文档检索与经验候选归纳可以显著提高复用能力，也可能引入权限泄漏、过期经验和自动改策略的风险。V0.9.3 保留 V0.9.2 的 K01 P1 独立增强定义，只有真实收益和治理证据才投入。详见 [设计方案](<../../../docs/多场景动画视频工具 V0.9.3 完整技术设计方案.md>) §14.9–14.10、§30.3、§39.4。

## What Changes
- 建立通用 KnowledgeEntry 生命周期（candidate/reviewed/stale/revoked）、版本、适用范围、来源/权利与权限隔离，更新生成新版本可回滚。
- 按收益增加项目自动摘要、跨项目知识/审核经验查询、大规模 FTS、专业文档 RAG、本地 Embedding/混合召回与重排。
- 从真实执行与审阅结果派生经验候选，经人工审核、版本/有效期/适用范围后供未来任务检索；版本化统计可辅助路由，Skill 改进只能形成提案。
- 评估字段级依赖追踪、自动事实审查、跨受众/风格迁移、多角色旁白等增强是否值得实现；它们不被本 change 自动承诺。
- 不包含：在线训练模型、自动修改 Policy/Compiler/默认模板、跨租户共享生产数据、以检索或摘要改变当前 Revision/授权。

## Capabilities

### New Capabilities
- `knowledge-experience`: 通用知识生命周期、增强检索、派生摘要、经验候选治理与证据化统计路由的行为边界。

### Modified Capabilities
- 无。Base 最小知识/偏好行为继续有效；扩展作为新增能力独立发布，失败可回退到 Base 固定策略。

## Impact
- 独立 change；不阻塞 Base/S/D/G。无增强时系统仍使用 Base 的最小检索与审核 Playbook。
- 影响 Content/Agent/Job 查询模块、审核与设置入口，不新增独立 Knowledge Engine/Memory Engine 服务或 Runtime。
- 依赖权限隔离、来源/版本/有效性、人工审核与真实收益对照；未通过项保持未完成，不自动升格为默认能力。
