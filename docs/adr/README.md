# V0.9.2–V0.9.6 核心 ADR 索引

本目录承载 `build-base-v092` 任务 2.7 要求的 V09-ADR01 至 V09-ADR09 Base 核心决策记录，以及 V0.9.3/V0.9.5/V0.9.6 归入既有 ADR 的合同补充。规范来源为 [V0.9.6 完整技术设计方案](<../映序_V0.9.6_完整技术设计方案.md>) §29.1 及其继承的 V0.9.2 原文，交互细节以 [R4 UI/UE 指南](<../映序_V0.9.5_UI-UE设计及开发指南_R4.md>) 为准；产品范围以 §30、验收以 §39.3 为唯一入口，ADR 不得另行扩大范围或降低门禁。

## 状态约定

- 本批 ADR 均已于 2026-12-16 由用户接受为 **Accepted**；S0.5 任务 2.1–2.8 已勾选，最小契约冻结完成。用户接受不改变此前“M0 核心优先、G05 与任务 1.8 延后”的范围事实，也不代表完整 Base 或 S1 实现通过；V0.9.3 最小合同补充见 ADR03/ADR08。
- 以下事实已在仓库或本会话中成立，并在相关 ADR 中按实际范围记录：
  - G01 报告已冻结 rust-skia 为 S0 默认 Renderer（仅 S0 最小切片，完整 R1–R5/性能/安全门槛仍为 S1 门禁）。
  - 用户在本会话（2026-12-16）批准：以 M0 核心先行推进 S0.5/S1；G05（任务 1.5）与任务 1.8 作为 Base 后续缺口延后；不宣称完整 Base S0 已通过。
  - S0.5 任务 2.1–2.6 已验证并勾选；证据见 `reports/S0.5-2026-12-16-*.md` 与 [M0 报告](../../reports/M0-2026-12-16-runnable-core-slice.md)。
- 独立技术评审（2026-12-16）发现的过时状态、证据链接和范围引用问题已按 [ADR 评审记录](../../reports/ADR-REVIEW-2026-12-16.md) 修订，随后用户接受九份 ADR；评审记录保留完整审批链。
- 2026-12-17/18 V0.9.3 不新增 ADR 包，只在 V09-ADR03 增加有限语义目标寻址合同、ComponentInstance 最小 IR、组件级手工锁、Detach 历史边界、人工覆盖/Editability、命名 Style/animation intent、覆盖属性独立锁与 2.5D 示意标记（Composition v7）、在 V09-ADR04 增加 Reviewed Component Pack 清单/Slot Schema、声明式模板、受控数据集绑定、Detach 损失、E1/E2 Editability、命名 Style/animation intent、覆盖锁目标校验、2.5D 组件声明与 IsoStack 模板（Pack v7）、在 V09-ADR02 记录 Host API 协议 4、受信任组件包注册与只读 Detach 预览、在 V09-ADR07 记录 Compiler 展开的派生 RenderSpec/数据集/Detach/覆盖/样式与 intent/锁/2.5D 示意确定性边界、在 V09-ADR08 增加 L0/L1/L2 与紧凑结构化观察合同；对应 S0.5 契约测试为任务 2.8，生产集成仍由 13.1/13.2 验收。组件实例合同由任务 5.9 准备，Pack 注册与 InstantiateComponent 由任务 5.10 准备，模板展开由任务 5.11 准备，参数编辑与手工锁由任务 5.12 准备，受控数据绑定由任务 5.13 准备，Detach 预览/固化由任务 5.14 准备，人工子对象覆盖与 E1/E2 声明由任务 5.15 准备，命名 Style 与 animation intent 由任务 5.16 准备，覆盖属性独立手工锁由任务 5.17 准备，2.5D 等距示意标记由任务 5.18 准备，2.5D 叠层/拆解模板由任务 5.19 准备，5.5/5.6/6.x 仍未完成。
- 2026-12-18 V0.9.6/R4 不新增 ADR 包，在 V09-ADR03 增加 EditingDraft、CreationProposal、NamedVersion、项目生命周期与当前基线重构决策（任务 14.1–14.7），在 V09-ADR02 增加 R4 应用用例、EditorContext 与工作台代理边界（任务 14.1–14.6、15.3–15.5），在 V09-ADR05 增加导出版本确认与草稿隔离（任务 15.2/15.4），在 V09-ADR08 增加内联 AI 共享提案与四视图交互（任务 15.3–15.6），在 V09-ADR09 增加 V096-T01～T08 与 R4 Base blocking 约束；任务 14.1–14.7、15.1 的检查快照基础及 15.2 导出版本绑定已完成当前基线重构、项目生命周期、命名版本/来源关系、草稿保存回执、个人恢复位置、候选预览/采用、项目逻辑备份/GC 保留根、素材库项目引用/访问范围与撤权、检查快照聚合/过期重查、导出版本确认与草稿隔离、Host API 协议 11/CLI 映射与 v15 离线迁移，其余 V0.9.6/R4 能力尚未实现，§39.3 为唯一验收矩阵。

## 决策包

| ID | 主题 | 文件 | 冻结关卡 |
|---|---|---|---|
| V09-ADR01 | 产品定位、统一能力驱动、知识增强、非目标 | [V09-ADR01.md](V09-ADR01.md) | S0.5 |
| V09-ADR02 | Core Host、静态装配、单写、UoW、IPC；V0.9.3 只读能力披露、组件包受信任注册与 Detach 只读预览；V0.9.6/R4 工作台应用用例与 EditorContext 代理边界 | [V09-ADR02.md](V09-ADR02.md) | S0.5 |
| V09-ADR03 | Composition、Revision、Content、采用与提交；V0.9.3 有限语义目标寻址、ComponentInstance IR、组件包记录、组件级手工锁、数据集绑定、Detach、人工覆盖/Editability、Style/animation intent、覆盖属性锁、2.5D 示意标记与叠层模板；V0.9.6/R4 草稿、候选、命名版本、项目生命周期与基线重构 | [V09-ADR03.md](V09-ADR03.md) | S0.5 |
| V09-ADR04 | 能力三层、Provider、组件/recipe、M0/M1；Reviewed Component Pack/模板/数据集绑定/Detach/Editability/Style/animation intent/覆盖锁校验/2.5D 声明/IsoStack 模板与后端中立 3D/限时选型 | [V09-ADR04.md](V09-ADR04.md) | S0.5 核心；S2 验证 M1；D 专项冻结三维实现 |
| V09-ADR05 | 双计划、计划 hash/估算/执行、授权与预算；直链 OperationPlan 安全范围；V0.9.6/R4 导出版本确认与草稿隔离 | [V09-ADR05.md](V09-ADR05.md) | S0.5 |
| V09-ADR06 | Job/Attempt、WorkerLease、故障恢复、远程对账 | [V09-ADR06.md](V09-ADR06.md) | S0.5 |
| V09-ADR07 | 时间/帧、媒体/二维选型、确定性/缓存与 Compiler 组件/数据集/覆盖/样式与意图/锁/2.5D 示意确定性边界 | [V09-ADR07.md](V09-ADR07.md) | S0.5（真实 PoC） |
| V09-ADR08 | 单 Agent、上下文/记忆/知识、MCP、用户体验；V0.9.3 渐进说明与紧凑观察；V0.9.6/R4 四视图与内联 AI/共享提案 | [V09-ADR08.md](V09-ADR08.md) | S0.5 核心；S2/S3 冻结子集 |
| V09-ADR09 | Base/Pack 独立发布、需求追踪、验收与实证指标；V0.9.6/R4 的 V096-T01～T08 与 Base blocking 约束 | [V09-ADR09.md](V09-ADR09.md) | S0.5 后逐发布单元冻结 |

## 维护约定

- 每份 ADR 固定包含：背景、决策、备选方案、后果、迁移/回退、影响发布单元、证据/链接、评审状态。
- Schema、测试向量与实现任务应链接到对应 ADR；ADR 不复制出第二份权威规范，冲突时以设计 §30/§39 为准并走 ADR 修订。
- 旧版材料如需归档，使用 `docs/adr/archive/`；当前本目录只保存活跃决策。归档不改变历史任务与证据。
- 评审通过前不将 ADR 标为 Accepted，不在发布清单中把草案视为已冻结决策。
