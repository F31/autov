# 技术架构约束

> 状态：现行工程约束。适用于 V0.9.6 + R4 的设计、实现、评审、测试与归档。
> 设计基线：[映序 V0.9.6 完整技术设计方案](../映序_V0.9.6_完整技术设计方案.md)。
> 配套规范：[开发规范](../development/standards.md)、[编码质量标准](../development/coding-standards.md)、[OpenSpec 项目上下文](../../openspec/config.yaml)。
>
> 优先级与边界：产品范围以 V0.9.6 §30 为唯一入口，验收以 §39.3 为唯一矩阵；本文不新增产品范围、功能门禁或独立发布单元，只把设计中的架构约束固化为工程执行规则。若本文与设计原文冲突，以设计原文为准，并按开发规范提交 ADR 与本文修订。
>
> 关键词约定：**必须/禁止/不得** 表示强制要求；**应当** 表示默认要求，偏离必须有记录；**可以** 表示允许的选择。架构约束必须由代码依赖检查、接口契约、权限校验和自动化测试落实，不能只写在文档、注释或提示词中。

## 1. 总体架构与禁止事项

系统必须保持 **1 + 3 + 2 + N**，不得擅自新增架构层、核心组件、运行时、数据库、工作流引擎或独立服务：

- **1 个统一创作核心**：Core Host、Composition IR、Agent Harness。
- **3 项机制**：能力管理、智能编排、可靠执行。
- **2 项横向支撑**：知识增强、记忆与经验。
- **N 项按需工具能力**：Provider、Worker、内容包与交付连接器。

上述划分是逻辑职责，不是新增服务或数据库。所有创作写入同一 Revision；Plan 唯一定义执行图；Job 唯一管理执行状态。

逻辑分层沿用 L0–L6：L0 装配基础与最小微内核，L1 Provider/Worker 实现，L2 能力端口与编译，L3 领域，L4 应用与智能创作，L5 接入（Tauri/CLI/MCP），L6 产品分发（插件、Skill、模板、品牌、场景与能力包）。分层不表示独立进程，也不等同于动画能力 L1/L2/L3。

**部署形态**：桌面、CLI 与 MCP 必须发现或拉起同一个 Core Host；一个 OS 用户的一个活动工作区同一时刻只有一个可写 Host。采用 OS 互斥与用户私有 IPC，默认不监听 TCP；不得把锁文件存在当作进程存活证明。桌面 Rust command 只做 IPC 代理，不得在 Tauri 进程启动第二个核心。

## 2. 分层与依赖规则

依赖方向必须指向稳定抽象和领域契约，禁止反向依赖和循环依赖：

- **Domain** 不得依赖 SQLite/sqlx、Tauri、MCP、FFmpeg、渲染器、模型 SDK、文件系统事务实现或任何具体基础设施。
- **Application** 通过类型化 Repository Port、Unit of Work Port、Provider/SPI Port 编排用例；不得暴露 SQL、原始数据库连接、commit 或基础设施类型。
- **Infrastructure** 实现 Application/Domain 定义的端口；持有真实 SQLite 事务、Blob/outbox、文件系统与 IPC 适配，不得反向包含业务规则。
- **Adapter/UI**（Tauri、CLI、MCP、桌面界面）只做协议、展示和意图映射；不得直接访问数据库、Provider 或实现另一套业务校验、权限判断、Revision 或任务状态机。
- **Provider/Worker** 实现能力 SPI，不得依赖 UI、项目或资产的事实所有权；不得直接修改 Composition、Plan、Job 数据库或其他组件私有表。
- **装配根** 负责注入具体实现。Registry 只登记元数据和健康，不执行创作决策。

必须遵守的模块边界：

1. 组件只通过公开 API/Command/Query 或 Application UseCase 协作；禁止直接读写其他组件的私有数据表。
2. 禁止使用通用 Event Bus 承载所有业务调用；事件只用于状态通知、读模型、审计和跨组件副作用。大型媒体、凭据和密钥不得进入事件 Payload。
3. 依赖抽象必须有真实用例和可验证替换需求；禁止为“将来可能替换”建设大量 Adapter、通用框架或万能接口。
4. 允许的扩展点仅限设计列出的：Source/Import Adapter、ContentAnalysisProvider、ASR/TTS/Aligner/LLM/Generator、SceneRenderer、Scene3DRenderer、MediaEngine/Encoder、Delivery Connector、Template/Brand/Skill Pack。不得借扩展点修改 Revision、Job 状态机和权限模型。
5. 首版不加载任意原生动态库，不把不可信脚本、模板代码或插件直接放入核心进程；高级脚本/WASM 需要单独安全评审。
6. API、SPI 与持久化/交换 Schema 独立版本化；Schema 变更必须声明版本、一次性迁移或只读保留与明确拒绝策略，不保留逐版本运行时兼容链。

## 3. 状态单主与跨组件事务

每类状态只有一个权威写入组件：

| 权威状态 | 唯一写入者 |
|---|---|
| Asset、Artifact、Representation、RightsRecord、KnowledgeEntry | `content` |
| ImportSession | `ingest` |
| DocumentIR、ImportReport | `document` |
| Project、VideoGoalSpec、Composition Revision/分支头 | `project` |
| Composition IR 的纯命令与不变量校验 | `composition`（不独立持久化） |
| AnalysisArtifact、ClipCandidate | `analysis` |
| AgentRun、WorkingContext、ExperienceCandidate | `agent` |
| UserPreference | Profile（现有设置模块） |
| PolicyDecision、ApprovalGrant | `policy` |
| OperationPlan、PreparationPlan、ProductionPlan、PlanEstimate、RouteDecision | `plan` |
| Job、JobNodeAttempt、Checkpoint、ExecutionRecord | `job` |
| WorkerLease | `worker` |
| DeliveryRevision、AcceptanceReport、ReviewRecord、PublishKit 版本 | `delivery` |

强制规则：

- 所有跨组件写入必须由 Application UseCase 编排，并在同一个实际 SQLite 事务中完成；各仓储共享该事务，不得私自 commit 或另开连接。
- 领域对象不提交事务，不持有 SQL；Worker、网络、渲染、模型调用、文件拷贝不得处于长事务中。
- 影响台词、音轨、字幕/Cue、镜头、素材、时长、来源或可编辑参数的准备结果，必须经采用命令创建新 Revision；未采用候选、技术探测、Proxy、缓存和诊断不创建 Revision。
- Revision 必须经受控命令批次和 CAS 校验写入；撤销/重做是新的 Revision，不能删除历史。Scene、Timeline、Storyboard、RenderSpec、ShotSpec 等是投影或派生 Artifact，不能成为第二可编辑事实。
- 读取模型必须带有 `revision_id` 或 `aggregate_version`，可按事件游标刷新或回源；UI 缓存不得作为事实写回核心。
- 知识、记忆、摘要、历史经验和缓存都不得覆盖当前 Goal/Revision、Plan、Policy 或实际能力探测结果，也不得自行升级为规则。

## 4. Plan、Job、Policy、Agent 与 Worker 的职责边界

- **Agent** 只做意图理解、知识检索、创作规划和工具使用提案；通过 ToolGateway 调用应用命令，不得直接写 Composition、执行 Shell/FFmpeg/Blender 脚本、签发授权或声明生产成功。
- **Compiler** 只做确定性展开、类型/特性/许可/预算校验与能力绑定；纯计算，不启动软件、模型或网络，不修改项目。
- **Policy** 只做授权、预算、隐私、许可与审批决策；Agent、Skill、知识、MCP 和用户偏好不能替代授权。
- **Worker** 只执行已批准的节点，向受管 staging 写入结果，不持有数据库写权限；迟到、越界或未通过校验的结果必须被拒绝。
- **Job** 只管理运行状态、调度、取消、恢复与执行证据，只引用 Plan 的不可变图，不能保存修改后的第二份图或重新解释用户目标。

执行时必须保持：Plan 唯一拥有执行图、能力绑定、合同、输入哈希、授权边界和 `canonical_plan_hash`；PlanEstimate 与 ExecutionRecord 不参与计划身份。Job/Attempt 通过 Lease/epoch 围栏；移除组件、取消、崩溃或远程未知状态都必须进入可检测、可恢复或明确失败的路径。取消与最终提交的竞争由 Job 组件原子裁定。

## 5. 技术路线与能力扩展约束

- 技术路线基线为 Rust 核心、Tauri 2、Vue 3/TypeScript、SQLite/Blob 与独立 Worker；具体版本、构建配置和依赖由 S0/S0.5 及对应发布包专项冻结并登记。
- 优先复用成熟、稳定、许可兼容的开源组件；核心创新集中在统一创作语义、智能决策、参数化创作与可靠生产，不重复开发已有基础能力。
- 统一二维渲染语义；2.5D 是二维能力子集，必须复用主 2D Renderer。Native Lite3D 与 Blender/Eevee 共享后端中立的 Technical3DScene/ModelManifest/ShotSpec 合同，不建立独立三维项目、时间轴或项目数据库。
- wgpu、Bevy、Blender 等候选必须通过真实 PoC 与 ADR 才能成为正式默认；同一能力类别不得同时维护多个默认实现。真实三维后端之间不是同一计划内的静默等价 fallback。
- 必须按需安装、加载和释放模型及专业工具；Base 不得硬依赖语音模型、真实三维引擎或生成式 AI 模型。外部自管服务不得被强行卸载。
- 必须区分 CreativeIntent、Provider FeatureSet 与 Executable Capability；只有需要独立调度、复用、恢复和验收的生产边界才注册为 Capability，禁止把每个细粒度动画动作注册成独立工具。
- AI 生成的代码、脚本、素材、模型和建模配方必须经过契约、安全、权限、许可与人工审核，不得直接执行任意 Shell、Python、WGSL、Blender 脚本或不可信插件代码。生成式媒体必须经准备与采用，不能直接替代可控技术图形或谎称真实结构。
- 模型/权重、字体、模板、媒体与生成物的许可以及依赖 SBOM 必须分别登记；不能因工具可下载或公开可访问就视为获得商用、分发或再授权。

## 6. 发布范围、阶段与演进纪律

- 必须遵循 S0 证伪、S0.5 最小契约冻结、S1–S3 垂直切片路线；不得提前实现后续阶段的复杂功能，不得以临时兼容层或扩展预留破坏现有架构。
- 必须遵循独立发布单元：Base（B01–B10）、Speech S（S01–S02）、Technical 3D D（D301–D304）、G01/A01/K01/DA01/DG01 分别验收、分别发布；S、D、G/P1 不得阻塞 Base，不得把未安装/未验收能力宣传为已交付。
- 新增依赖、公共接口、核心组件、状态实体或改变数据契约前，必须评估必要性、替代方案、依赖影响、性能成本、安全风险和维护成本，并记录评审结论。
- 发现设计冲突时，必须修复根因，禁止用重复实现、旁路、特殊分支或补丁式架构掩盖问题。不得引入未经验证的另一套技术路线。
- 涉及核心架构、契约、发布范围、数据模型或安全边界的实质变化，必须形成 ADR，并同步更新相关规范、Schema、迁移/只读处置、契约测试与任务。ADR 至少包含背景、决策、备选方案、后果、迁移/回退、影响发布单元与证据链接。
- 未经实际验证，不得宣称技术选型成功、性能领先或功能已交付；未运行的验收项必须标记为 `not_run`。

## 7. 强制实施与验证

架构约束必须落实为可执行检查；只有文档说明或模型提示不算落实。至少包括：

1. **依赖检查**：自动化检查分层依赖、禁止反向依赖、循环依赖、Domain 对基础设施的禁用依赖、组件私有数据访问和未批准的公共接口；违规必须使 CI 失败，并为规则保留违规 fixture。
2. **契约检查**：API、SPI、事件、Schema、错误码、当前基线契约与一次性迁移/拒绝测试；持久化/交换 Schema 必须有版本、迁移/只读处置和当前基线 fixture，不要求逐版本运行时兼容。
3. **状态与事务检查**：验证状态单主、Job/Revision 唯一写入、禁止双写、Unit of Work 共享实际事务、CAS/幂等/回滚、Lease/epoch 和 Blob/DB 恢复。
4. **权限与安全检查**：ToolGateway/UseCase/Policy 的越权、自授权、过期、撤销、外发、预算、网络与不受信输入负向测试；没有自动化权限检查的能力不得进入发布清单。
5. **测试与证据**：架构、契约、单元、集成、Golden、故障注入、安全和性能测试按开发规范分层执行；时间、音频、Alpha、恢复与安全必须有确定 fixture 和证据记录。
6. **规划校验**：OpenSpec change 必须通过 `validate --all --strict`；相关任务必须有可执行验证方式，发布证据与任务勾选必须一致。

在代码与 CI 尚未建立的阶段，这些要求以 OpenSpec 任务、评审检查点和 ADR 约束；一旦对应代码落地，必须补齐自动化检查，否则视为架构债并阻断发布。任何临时例外必须经 ADR 批准，写明原因、负责人、失效条件和补偿测试。

## 8. 可追溯性

| 约束来源 | 本文章节 | 主要落实位置 |
|---|---|---|
| V0.9.6 §4–§9 | 1–4 | Base `platform-runtime`、`composition-authoring`、`planning-execution`、`policy-security`；Base 任务组 3、5、7、14 |
| V0.9.6 §17–§21、§23–§24 | 3–7 | Base 任务组 6–8、14–15、架构测试与恢复/安全测试 |
| V0.9.6 §27、§30、§39 | 6–7 | 各 release change 的 proposal/design/tasks；OpenSpec 发布门禁 |
| V0.9.6 §37–§38 | 5–7 | Technical 3D、Speech、G01、DA01、DG01、A01、K01 独立 change |
| 项目架构宪章（本次补充） | 1–8 | 本文、开发规范、`openspec/config.yaml`、根目录 `AGENTS.md` |

配套执行规则、任务完成自查清单和证据格式见 [开发规范](../development/standards.md)；代码级质量、工具检查与任务结束报告要求见 [编码质量标准](../development/coding-standards.md)。
