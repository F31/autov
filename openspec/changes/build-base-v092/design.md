# Design

## Context

设计来源为 [V0.9.6 完整技术设计方案](<../../../docs/映序_V0.9.6_完整技术设计方案.md>)、[R4 UI/UE 设计及开发指南](<../../../docs/映序_V0.9.5_UI-UE设计及开发指南_R4.md>) 与 [R4 交互原型](<../../../docs/映序_V0.9.5_UI交互原型_R4.html>)；V0.9.2/V0.9.3 原文与既有 ADR 包作为历史基线保留。§30.1 是 Base 唯一范围，§39.3 是 Base 唯一验收矩阵；V0.9.6 增加 V096-T01～T08，R4 对 B01/B02/B03/B05/B07/B08/B09/B10 的交互正确性约束均为 blocking。工程实现还受 [技术架构约束](../../../docs/architecture/constraints.md)、[开发规范](../../../docs/development/standards.md) 与 [编码质量标准](../../../docs/development/coding-standards.md) 约束；本文的设计决策、规格与任务不得违反这些规范，规范冲突按前者基线处理。当前仓库已有生产 Rust 实现、SQLite Schema v21（39 张表，单一基线 DDL）、Composition Schema v7、Component Pack Schema v7、Host API 协议 10、379 项测试与 61/124 项已勾选 Base 任务；任务 14.1–14.7、15.1 的检查快照基础及 15.2 导出版本绑定已完成当前基线重构、项目生命周期、草稿/个人恢复位置、候选采用、项目逻辑备份与 GC 保留根、素材库项目引用/访问范围与撤权、检查快照聚合/过期重查、导出版本确认与草稿隔离、Host/CLI 映射及 v15 离线迁移，未完成项及其证据边界保持在 tasks.md 与报告中。V0.9.6 不新增架构层、数据库服务或默认引擎，其优化落到现有组件与规格增量；其余任务 14–15 的实现将新增必要的本地表、应用用例、协议与工作台界面。

实现目标是先形成一条可运行、可证伪的本地垂直链路：目标/素材 → 上下文 → 人工或 Agent 提案 → Composition Revision → 准备与采用 → 编译 → 授权 → Job/Worker → 质量检查 → PublishKit。Base 不能依赖 Speech S、Technical 3D Pack 或任何生成模型；无 LLM、无独显的向导路径也必须可以完成真实成片。

## Goals / Non-Goals

**Goals:**

- 固化 Base 的唯一事实链与状态所有权，使桌面、CLI、MCP 共享同一业务校验与 Revision。
- 用 S0 真实实验决定二维、媒体、文档、Agent 与直链路径；用 S0.5 冻结最小 Schema/测试向量，再进入规模实现。
- 用黄金 A、黄金 B 与 M1 证明“真实成片 + 可修改 + 受控智能组合”，而不是只证明组件存在。
- 把失败恢复、权限、许可、精确时间与证据记录作为架构的一部分，不留给 UI 或提示词兜底。
- 以现有组件内部优化提供 AI 原生接口、渐进说明、紧凑反馈与按需生产，不新增平台层或重复入口。
- 以 R4 四视图、EditorContext、草稿回执、候选采用、命名版本与导出确认落实“已保存草稿/已采用版本/交付记录”三种状态分离，使普通用户无需理解内部 IR 即可继续编辑和导出正确版本。
- 按重构方式推进 V0.9.6：当前基线的 Schema/协议是唯一活跃合同，不保留旧版本运行时兼容链；历史数据只经一次性迁移或只读保留处理。

**Non-Goals:**

- 不实现 Speech S、真实 3D、生成式图像/三维、M2/M3 复杂规划、通用 KnowledgeEntry 生命周期或大规模检索；这些是独立 change。
- 不做分布式微服务、通用 Agent Runtime 或工作流引擎、完整非线性编辑器、多 Runtime 热切换、任意原生插件或脚本执行。
- 不承诺跨设备逐像素一致、任意 PPT/PDF 完全可编辑、自动公开发布，或未经实测的性能数字。
- 不在本变更冻结 3D 后端、生成工作流或高级搜索参数；仅保留已有扩展点，避免影响 Base 的兼容性。
- 不实现跨设备同步、实时多人编辑、永久清空自动化、全媒体智能诊断或复杂自动修复；浏览器原型的状态容器与 localStorage 数据不得迁入正式工作台。

## Decisions

### D1. 单写 Core Host 与静态装配

Core Host 是工作区唯一可写业务宿主，持有 SQLite writer、Job scheduler 与本地 IPC 服务；Tauri command 只做代理，CLI/MCP 发现或拉起同一宿主。最小微内核提供 Component/Capability/Contract Registry、Config、RunContext、EventEnvelope、Health 与受信任 ExtensionLoader；核心组件静态登记，首版不做运行期任意热卸载。所有业务调用使用显式 Command/Query，事件只做通知、审计与读模型。

备选是桌面进程内直接运行核心、或每个入口各自打开数据库；这会产生多 writer、状态分叉和无法围栏的 Job，拒绝。

### D2. Composition Revision 与字段级权威

`project` 是 Project、VideoGoalSpec、Revision 与分支头的唯一写入者；`composition` 只提供纯命令与校验。一次命令批次在同一 SQLite 事务内验证 base revision、写 IR 快照、CAS 更新 head、记录幂等结果与 outbox。撤销/重做产生新 Revision，永不删除历史。

Scene 不保存可写顺序或放置模式；主场景轨使用互斥 tagged union `Sequential | Free`。口播文本、字幕文本/时间、Cue、组件覆盖、交付意图各自只有一个权威字段。解析出的 Scene/Timeline/Storyboard 视图全部是投影，用稳定 ID 关联。

备选是分别维护 Scene IR 与 Timeline IR；这会产生双事实来源与不可解释的同步，拒绝。

### D3. 双计划、唯一图与显式采用

OperationPlan（导入/代理/探测/预览）、PreparationPlan（需授权副作用的准备）与 ProductionPlan 共享执行器与 PlanEnvelope，但按 typed body 和 scope 独立。Plan 唯一保存图、绑定、合同、输入 hash、授权边界与 canonical hash；Job 只引用计划节点并保存运行状态。

任何影响台词、音轨、字幕/Cue、镜头、素材、时长或来源的准备结果，必须经 `adopt_prepared_artifacts` 创建新 Revision；技术探针/Proxy/缓存不创建 Revision。计划身份排除 plan_id、Job、审批凭证、估算与执行观察，但包含规范化后的成本/资源上限、目的地、有效期与替代白名单。准备或正式编译缺输入返回 `missing_inputs`，不隐式调用模型。

备选是让 Job 复制和修改图，或把准备产物直接放进 Project；前者破坏唯一图，后者回避审批与 CAS，拒绝。

### D4. 精确时间、媒体与渲染

内部时间使用整数 Tick + 有理 Timebase；输出帧格使用有理 fps 与整数帧号，半开区间 `[start,end)` 的首末帧按统一公式计算，整片从零计算，禁止逐段舍入再累加。源 VFR 按有效展示 PTS 映射；音频按目标采样格计算并独立验证 mux 偏移。StreamCopy 仅在编码/关键帧/容器合同满足时可用，否则明确近似并切换已批准重编码。

S0 用同一最小 RenderSpec 对照 Lumina、HyperFrames、rust-skia，只冻结一个默认 2D Renderer；若 HyperFrames 胜出，必须运行在独立无网络 Chrome Worker 中，HTML/JS 仅为受控派生输入。FFmpeg Worker 负责解码、滤镜、混音、编码与封装；Compositor 复用同一 Worker 的受控后端。预览与最终共享 IR、时间解析和渲染语义，低分辨率/Proxy 可接受，但不能跳过关键动画、字幕或取景。

备选是把 Tauri WebView 当最终渲染器、浮点累计时间或让 SmartCut 成为精确裁剪前提；均被 §19/§21 禁止。

### D5. 可靠性、授权与安全

Job 状态机由 Job 组件独占；节点由有效 Lease/epoch 的 attempt 执行。Worker 只写受管 staging，提交先落 Blob 再在同一 DB 事务登记 Artifact、引用、节点结果与 outbox；崩溃按 journal 恢复，未知远程状态进入 reconciling 并先对账。取消与最终提交竞争由 Job 组件原子裁定。

副作用在发生前由 Policy 校验并消费授权/预留预算；ApprovalGrant 绑定 workspace/project、actor、计划 hash 或 AgentRun、目的地、数据类别、资源/成本上限、期限与 policy epoch。Agent、MCP、Skill、知识或模板都不能签发授权或把本地请求改成远程。预算未知按未知保留，不视作零。直链下载必须逐个 DNS/IP/重定向检查并绑定已验证 IP；私有网络、元数据地址和未授权重定向拒绝。

### D6. Agent、知识与记忆

首版只实现一个内置 Agent Runtime（oi-kit 或精简 Loop 经 S0 PoC 二选一）。ContextBuilder 只读检索当前 Goal/Revision、授权资料、审核 Playbook/Skill/ScenarioKit、能力摘要与显式偏好，输出带来源/版本/权威级别/token 计数的 ContextBundle。Agent 只能提出提案和工具调用，写操作经 ToolGateway 与命令；用户手工路径与 Agent 路径共用同一 IR。

M1 限定为从审核 recipe 检索候选、LLM 理解目标/分镜并填 Slot、Compiler 按快照校验并完成默认绑定、用户或限定的自动授权采用；Base 不做自由 DAG 生成、全图评分或 beam 搜索。最小知识用标签/关键词/直接引用即可，FTS/向量/自动摘要不进入 Base 门禁。用户偏好必须显式保存且可撤销，不视为授权；运行中 AgentRun 中断不能取消已授权 Job，也不能改变生产成功判定。

### D7. 交付与质量

DeliveryProfile 是可版本化预设，DeliveryRevision 绑定 Composition Revision、profile、变体覆盖、Plan 与 Artifact，不复制创作事实。PublishKit 每个版本都是完整可独立校验目录，文案更新复用旧视频 Blob 并生成 `changes.json`。AcceptanceReport 将 technical、review 与 delivery 状态分开；Job 技术成功不等于交付 accepted，Agent 的自然语言声明更不能替代报告。

Q0 是阻断性确定性检查，Q1 是定位问题与辅助修订，复杂自动修复 Q2 不在 Base。来源审阅区分 measured/sourced/illustrative；真实设备内部结构无证据时必须拒绝“已核实”结论。

### D8. 代码组织与依赖方向

逻辑目录按 §23 落地为 apps、kernel、contracts、components、providers、adapters、storage、packs、tests；小模块初期可合并 crate，但依赖规则保持：Domain 不依赖 SQLite/Tauri/MCP/Provider SDK；Application 通过无存储细节的 UoW/Repository 端口访问；Infrastructure 实现 SQLite/Blob/outbox；Provider 不依赖 UI；组件不访问他者私有表。CI 用依赖图检查与真实 SQLite 故障注入验证这些规则。

### D9. 阶段与门禁

实现按 S0 → S0.5 → S1 → S2 → S3 推进，不预设工期。S0 记录二维/媒体/文档/AI 价值/可靠执行/直链的真实证据；S0.5 冻结六份最小契约与九 ADR 核心子集；S1 完成 M0 共用创作与真实短片；S2 完成黄金 A、M1、最小知识与偏好；S3 完成黄金 B、MCP/宿主接入、PublishKit 与 Base 全量验收。语音、3D、生成和 P1 的失败或延期不阻断 Base；Base 也不得提前宣称这些能力。

### D10. V0.9.3 收敛优化
V0.9.3 不改变单写 Host、唯一 Composition/Plan、Job/Worker 与独立发布门禁，只收敛现有接口和实现：

- 有限语义目标寻址复用现有 ID、组件稳定子对象、ModelManifest 部件/锚点与已声明 Slot/Group/Role；单对象必须唯一命中，语义键不成为权限、事实或第二可写事实。
- 能力与工具说明分为 L0 目录、L1 审核摘要、L2 完整合同；外部 MCP 保持稳定高层目录，内部函数不与外部工具一一对应。
- 紧凑结构化观察复用 Job/ExecutionRecord/IssueRecord/预算/报告投影，保留原状态、证据引用、阻断错误与待审标记，不新建 Observation 服务、日志副本或第二状态机。
- 审核 recipe 只对同权限、输入 hash、参数、实现版本与合同相同的纯计算前置共享节点；副作用不合并，缓存与共享不改变承诺图或 Plan hash，也不跳过验收。
- 安装与运行资源按完整包、增量 Pack、额外运行时、下载量、全进程树内存与冷/热/空闲/任务测量记录，不以单个二进制大小代表整套系统。
- 技术三维 MG01 与 Sculta 候选只属于 `add-technical-3d-v092` 的条件 P1 子能力；候选许可、预筛替换与失败退出不进入 Base 依赖。

### D11. V0.9.6 编辑状态与项目生命周期

EditingDraft、CreationProposal 与 NamedVersion 均由 project 状态所有者持有并进入同一 SQLite Unit of Work；草稿以 `(workspace, project, actor, kind, target)` 与 `draft_seq` 条件写入，只有事务提交后的回执才算“已保存”。`preview_change` 与 `adopt_proposal` 使用固定 base_revision、草稿序号/摘要、目标锁、权限与幂等键；采用只创建一个 Revision，只消费匹配草稿，失败全部回滚。NamedVersion 只引用不可变 Revision；复制、从命名版本恢复或从项目备份恢复创建独立项目，不继承授权、Job、审批、验收、交付或未选择草稿。项目资产引用由 project 显式登记意图、content 校验 asset_id/不可变版本与访问范围；项目私有资产不得被其他项目引用或经复制/恢复继承，撤权阻止新的草稿、候选、命令与生产使用但不改写历史 Revision。项目 active/archived/recycled 状态与 metadata_version 由 Project 管理，归档/回收站阻止新写入与生产但不取消已授权在途任务。EditorContext 仅属于桌面会话与个人恢复位置，不进入创作事实、Plan 或 MCP 私有工具。备选是把草稿/候选放进浏览器 localStorage 或在 UI 中直接修改 IR；前者无法满足本地单写与多窗口一致性，后者违反 Revision 唯一事实，拒绝。2026-12-18 任务 14.2–14.7 及 14.6 的项目/编辑部分已实现 ProjectState/metadata_version、NamedVersion/ProjectOrigin、fork/restore、归档只读、回收站忙碌检查、EditingDraft/保存回执、个人恢复位置、CreationProposal/preview_change/adopt_proposal、项目逻辑备份恢复、GC 保留根、素材库/项目资产引用/访问范围/撤权、Host API 协议 10/CLI 映射与 v15 离线迁移；15.1 检查快照基础已实现 CheckIssue/CheckSnapshot、Host list_checks/recheck 与过期重查；15.2 已实现 prepare_export/confirm_export 版本绑定、草稿确认、head 变化重选与空项目阻断；真实 analysis 聚合、检查详情再校验、候选 UI/Agent 与 R4 工作台仍待实现。

### D12. R4 四视图、视频检查与导出版本绑定

桌面工作台以创作方案、脚本分镜、动画编辑、时间轴四视图共享同一 Revision 投影；右侧唯一编辑面板跟随稳定选区，同一时刻至多一个辅助抽屉；项目名 ▾ 打开保存与版本。视图/选区/播放头切换不创建 Revision、不使生产缓存失效；异步预览按项目、版本、请求代次与帧匹配，迟到结果必须丢弃，切项目清理旧会话状态。视频检查以 CheckIssue/CheckSnapshot 聚合各校验器结果，带规则集版本、输入摘要、范围、严重度/覆盖、证据与定位；修改后旧结论过期重查，权限与详情二次校验；检查通过不自动接受交付。正式导出必须由用户确认固定 revision_id，等待在途提交并刷新 head/草稿；草稿只告警、不进入 Plan，head 变化要求重选；预览作用域不登记交付。备选是让 UI 直接读取数据库或用最新 head 隐式导出；前者违反单写与权限，后者会把未采用内容混入成片，拒绝。

### D13. V0.9.6 基线重构：无旧版本运行时兼容

用户明确要求后续按重构方式推进，不把旧版本兼容作为实现约束。活跃的 Composition、Component Pack、SQLite、Host API 与前端协议收敛为 V0.9.6 当前基线；新增/修改的任务不得为旧字段、旧协议或旧 Schema 保留长期运行时兼容分支、双写解释与逐版本兼容测试。已有工作区升级前备份，通过一次性版本化迁移器转换或保留原文件只读；迁移失败回滚并保留可读备份；历史 Revision 的读取不要求当前运行时同时维护多版本执行路径。旧浏览器原型（含 localStorage 演示数据）不自动导入正式工作区。此决策不降低历史不可变性与审计要求：已交付 Blob、审计记录与历史 Revision 仍以只读方式保留，但不再为“旧运行时兼容”增加产品范围。

2026-12-18 任务 14.1 已落实该决策：删除 Composition v1–v6、Component Pack v1–v6 与 SQLite v1–v14 的运行时兼容/迁移代码和 fixture；SQLite 改由单一 `schema_baseline.sql` 创建；RightsRecord 旧布尔字段移除；Host/Worker 仅接受当前协议；旧数据库/旧快照返回 `UnsupportedSchemaVersion`。任务 14.2–14.7 及 14.6 的项目/编辑部分已将当前基线推进到 SQLite Schema v21（39 张表，Host API 协议 10），并实现 v15→当前基线的离线迁移入口：先 `VACUUM INTO` 备份、拒绝活动任务/未知远端、单事务升级、失败回滚。完整测试为 379 passed / 2 ignored；更旧版本数据库仍不在迁移范围内，需按发布迁移策略补齐。证据见 [基线重构报告](../../../reports/S1-2026-12-18-v096-baseline-refactor.md)、[项目生命周期报告](../../../reports/S1-2026-12-18-v096-project-lifecycle.md)、[草稿与保存回执报告](../../../reports/S1-2026-12-18-v096-drafts.md) 与 [候选与原子采用报告](../../../reports/S1-2026-12-18-v096-proposals.md)、[项目备份与保留根报告](../../../reports/S1-2026-12-18-v096-backup-retention.md) 、[R4 Host/CLI 合同进展报告](../../../reports/S1-2026-12-18-v096-r4-host.md) 、[素材库、项目引用与访问范围报告](../../../reports/S1-2026-12-18-v096-asset-library.md) 、[检查快照报告](../../../reports/S1-2026-12-18-v096-checks.md) 与 [导出版本绑定报告](../../../reports/S1-2026-12-18-v096-export-binding.md)。

## 验证策略

- 架构/契约：依赖图检查、状态所有权、SQLite 同事务故障注入、幂等与 CAS 测试。
- 时间/媒体：CFR/VFR/PTS oracle、半开区间、速度/转场、音频样本与脉冲同步、色彩/Alpha 与编码元数据 fixture。
- 导入/安全：真实 PPTX/PDF/视频/音频、缺字体/损坏/宏/外链、直链 SSRF/DNS rebinding/重定向/超限与签名脱敏。
- 恢复/可靠性：Host、Worker、DB、Blob、取消与迟到结果、磁盘不足、备份恢复、未知远程对账。
- V0.9.3 收敛：语义键唯一/歧义/换版与权限测试；L0/L1/L2、旧合同重取、紧凑摘要截断与详情权限测试；必要前置复用/副作用不合并/缓存不改 hash 测试；完整安装与进程树资源口径。
- 产品/价值：黄金 A/B 真实成片、M1 同素材不同目标、无 LLM 向导、普通用户任务测试与有/无知识的同任务对照；收益指标为证据要求，不篡改为正确性。
- V0.9.6/R4：草稿条件写入/回执/冲突/恢复、提案陈旧与采用原子性、命名版本复制与项目生命周期、跨项目素材保留、四视图与迟到预览、内联 AI 结果隔离、视频检查快照与定位复查、导出版本绑定；以真实桌面/故障注入/DB 快照验证 V096-T01～T08。
- 重构基线：当前 Schema/协议合同、一次性迁移/只读保留与失败回滚；验证不保留逐版本运行时兼容分支、双字段解释或旧协议回退路径。
- 每项验收记录 fixture、版本、设备、输入输出 hash、实际轨迹、失败与审阅；未运行的项保持 not_run。

## Risks / Trade-offs

- 设计面大、实现容易过度平台化 → 以 S0 证伪和 S0.5 最小契约约束范围，先做固定拓扑/受控 recipe，不建设通用规划器。
- 2D Renderer、Agent Runtime 与主链路尚未选型 → 用预登记、同样本对照和退出条件决定，未通过的候选不进入发布包。
- 文档事实与实现可能漂移 → 规格只写行为；版本、阈值和许可由 S0/S0.5 证据冻结并在任务中验证。
- Blob/DB 非原子与 Worker 不可信 → staging/rename/journal/DB 事务 + Lease 围栏 + 故障注入，不以事件补偿替代核心提交。
- AI 价值可能不足 → 固定向导与手工路径为底线，自动模式仅在授权和真实证据内启用；不预设效率优势。
- 3D/生成/Speech 易反向阻塞 Base → 能力、规格、任务与门禁分离，Release 清单逐项核对。
- R4 工作台涉及多状态与异步预览，容易出现旧帧/旧候选泄露或 UI 缓存成为第二事实 → 统一以 Host/Revision 为权威，EditorContext 仅会话态，迟到结果按代次丢弃，所有写入走应用用例。
- 基线重构已删除旧兼容代码/测试（任务 14.1）；v15→当前基线（v21）离线迁移已实现（任务 14.2–14.7），但更旧数据库、未来 Schema 变化与完整 Blob 升级流程仍需按发布策略继续验证。

## 待冻结决策

| 决策 | 冻结关卡 | 影响的任务组 |
|---|---|---|
| 主 2D Renderer 与字体/中文排版方案 | S0 G01 + ADR | S1 渲染、黄金 A/B |
| Agent Runtime 与工具调用协议 | S0 G05 + ADR | S2 Agent/ContextBuilder |
| canonical hash 算法、Schema 字段与错误码 | S0.5 C05 + 测试向量 | S1 Plan/Job |
| 二维/媒体/文档/授权的最小可验证子集 | S0.5 C01–C06 | S1–S3 全部实现 |
| 性能/资源/容忍阈值与 H0 具体设备 | S0 实测后登记 | S3 发布验收 |
| 宿主插件与 Skill 的交付格式 | S3 一个实测宿主 | S3 MCP/分发 |
| 语义键范围、稳定性与 ID 映射合同 | S0.5/S2 契约测试 | Base 5.x、10.x 与编译器 |
| L0/L1/L2 与紧凑观察的字段/权限投影 | S2 契约测试 | Base 8.x、10.x |
| 必要前置复用的等价判定与副作用白名单 | S2 编译器/执行证据 | Base 6.x、7.x、10.x |
| 完整安装/运行资源预算与 H0 口径 | S3 H0 实测 | Base 11.x、12.x |
| 草稿防抖/保存阈值、冲突恢复副本与最近位置范围 | S0/S0.5 与 G06（参考 350ms 起测，不作固定门禁） | Base 14.x、15.4 |
| 视频检查规则集版本、检查阶段与复用证明 | S0.5/S2 契约测试 | Base 15.1、15.6 |
| R4 四视图/抽屉断点与可达性基线 | 桌面交互评审与 V096-T05/T06 | Base 15.3、15.4 |
| 离线迁移器与历史数据迁移策略 | 任务 14.2–14.7 已实现 v15→当前基线（v21）的数据库备份/迁移/回滚；更旧版本与后续 Schema 变化待发布迁移策略 | Base 发布前按需 |
