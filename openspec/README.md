# 映序（多场景动画视频工具）OpenSpec 功能规划

本目录把 [V0.9.6 完整技术设计方案](<../docs/映序_V0.9.6_完整技术设计方案.md>) 与 [R4 UI/UE 设计及开发指南](<../docs/映序_V0.9.5_UI-UE设计及开发指南_R4.md>)、[R4 交互原型](<../docs/映序_V0.9.5_UI交互原型_R4.html>) 转换为可执行的 OpenSpec 规格与任务。当前设计基线为 V0.9.6 + R4；历史 change 目录名保留 `*-v092` 创建批次标识，不再代表设计版本。Base 已形成生产 Rust 垂直切片、SQLite Schema v21 与部分任务证据；任务 14.1–14.7、15.1 的检查快照基础及 15.2 的导出版本绑定已完成当前基线重构、项目生命周期、命名版本副本、草稿与个人恢复位置持久化、候选预览/采用、项目逻辑备份与 GC 保留根、素材库项目引用/访问范围与撤权、检查快照聚合/过期重查、导出版本确认与草稿隔离、Host API 协议 10/CLI 映射及 v15 离线迁移，已提供并实测 Core/CLI 二进制部署包打包流程（Windows x64 release zip、manifest/SHA-256/SBOM），工作台前端基础（动态 Host 数据与 zh-CN/en i18n）已建立，Tauri 壳与完整 R4 四视图工作台仍待实现；V0.9.6/R4 的候选 UI/Agent、视频检查 UI 仍待实现，任务 14–15 的其余项保持未完成。

范围与验收只认新方案 §30 与 §39.3：Base 是 P0 主线；Speech S、Technical 3D Pack D（含可选 P1 子能力 MG01）、G01、A01、K01、DA01、DG01 是独立发布单元。独立单元不纳入 Base 门禁，也不能以 Base 未完成或失败为理由降低自身门禁。任何未运行的 blocking 项都会阻止其适用发布单元归档；MG01 仅在拟发布时适用 V093-T03，不阻塞 D 或 Base。V0.9.6 增加 V096-T01～T08，R4 对 B01/B02/B03/B05/B07/B08/B09/B10 的交互正确性约束均为 Base blocking。

当前规划规模：8 个独立 change、17 个能力规格、103 条 Requirement、233 个 Scenario、218 个可执行任务；其中 Base **61/124** 项已勾选并有实现/测试证据，其余任务尚未完成或未实现。2026-12-18 最新代码基线为 379 passed / 2 ignored，SQLite Schema v21（39 张表，单一基线 DDL + v15 离线迁移）、Composition Schema v7、Component Pack Schema v7、Host API 协议 10；任务 14.1–14.7、15.1 检查快照基础及 15.2 导出版本绑定已按重构方式收敛当前基线并移除旧版本运行时兼容链。除 14.1–14.7、15.1 检查快照基础、15.2 导出版本绑定及 14.6 项目/编辑部分外，V0.9.6/R4 新增能力尚无实现与测试证据；任务勾选与测试通过不等同于 Base 完整发布，§39.3 的 blocking 与证据仍须按发布单元逐项记录。规划结构须持续通过 OpenSpec 2.4.1 `validate --all --strict`。

当前实现证据可参见 [M0 核心切片报告](../reports/M0-2026-12-16-runnable-core-slice.md)、[7.8 远程对账证据](../reports/S1-2026-12-17-remote-operation-reconciliation.md)、[3.2 Host 锁与 IPC 证据](../reports/S1-2026-12-17-host-lock-ipc-isolation.md)、[供应链与安全证据](../reports/S1-2026-12-17-supply-chain-security.md)；V0.9.6/R4 审视与本次 OpenSpec 更新见 [V0.9.6/R4 设计审视与 OpenSpec 更新](../reports/S1-2026-12-18-v096-design-review-openspec.md)，任务 14.1 当前基线重构证据见 [V0.9.6 任务 14.1 基线重构报告](../reports/S1-2026-12-18-v096-baseline-refactor.md)，任务 14.2 项目生命周期证据见 [V0.9.6 任务 14.2 项目生命周期报告](../reports/S1-2026-12-18-v096-project-lifecycle.md)，任务 14.3 草稿与保存回执证据见 [V0.9.6 任务 14.3 草稿与保存回执报告](../reports/S1-2026-12-18-v096-drafts.md)，任务 14.4 候选与原子采用证据见 [V0.9.6 任务 14.4 候选与原子采用报告](../reports/S1-2026-12-18-v096-proposals.md)，任务 14.5 项目备份与保留根证据见 [V0.9.6 任务 14.5 项目备份与保留根报告](../reports/S1-2026-12-18-v096-backup-retention.md)，任务 14.6 项目/编辑 Host/CLI 部分证据见 [R4 Host/CLI 合同进展报告](../reports/S1-2026-12-18-v096-r4-host.md)，任务 14.7 素材库与项目引用证据见 [素材库、项目引用与访问范围报告](../reports/S1-2026-12-18-v096-asset-library.md)，任务 15.1 检查快照证据见 [检查快照报告](../reports/S1-2026-12-18-v096-checks.md)，任务 15.2 导出版本绑定证据见 [导出版本绑定报告](../reports/S1-2026-12-18-v096-export-binding.md)，任务 15.3 前端基础证据见 [工作台前端基础报告](../reports/S1-2026-12-18-v096-workbench-frontend.md)，Tauri 最小桌面壳证据见 [Tauri 桌面壳报告](../reports/S1-2026-12-18-v096-desktop-shell.md)，Core/CLI 二进制部署包证据见 [二进制部署包报告](../reports/S1-2026-12-18-v096-binary-release-package.md)，V0.9.3 设计审视见 [V0.9.3 审视与 OpenSpec 更新](../reports/S1-2026-12-17-v093-design-review-openspec.md)，最小接口合同证据见 [V0.9.3 最小合同与测试向量](../reports/S1-2026-12-17-v093-s05-minimal-contracts.md)，语义/能力说明子集见 [V0.9.3 语义目标与能力说明子集](../reports/S1-2026-12-17-v093-semantic-capability-slices.md)，Host/CLI 能力披露见 [Host 能力披露接口](../reports/S1-2026-12-17-v093-capability-disclosure-host.md)，L2 输入 Schema 见 [L2 Capability 输入 Schema 导出](../reports/S1-2026-12-17-v093-capability-schema-l2.md)，Component/Model 语义声明源见 [Component Pack / ModelManifest 语义声明源](../reports/S1-2026-12-17-v093-component-model-semantic-source.md)，ComponentInstance IR 见 [ComponentInstance 最小 IR 与 Composition Schema v2](../reports/S1-2026-12-17-v093-component-instance-ir.md)，Reviewed Component Pack 注册与实例化见 [Component Pack 最小清单、受信任注册与 InstantiateComponent](../reports/S1-2026-12-17-v093-component-pack-instantiate.md)，声明式模板与 Compiler 展开见 [Component Pack 模板与 Compiler 展开](../reports/S1-2026-12-17-v093-component-template-expansion.md)，组件参数编辑与手工锁见 [Component Slot 参数编辑与组件手工锁](../reports/S1-2026-12-17-v093-component-slot-editing.md)，受控数据绑定见 [Component 数据绑定与受控数据集展开](../reports/S1-2026-12-17-v093-component-dataset-binding.md)，Detach 预览与损失报告见 [Component Detach 预览、损失报告与原生固化](../reports/S1-2026-12-17-v093-component-detach.md)，人工覆盖与可编辑性声明见 [Component 人工子对象覆盖与 E1/E2 可编辑性声明](../reports/S1-2026-12-17-v093-component-overrides-editability.md)，样式覆盖与动画意图见 [组件级 Style Override 与 Animation Intent](../reports/S1-2026-12-18-v094-component-style-animation-intent.md)，覆盖属性独立手工锁见 [覆盖属性独立手工锁](../reports/S1-2026-12-18-v095-component-override-locks.md)，2.5D 示意与主 2D 渲染见 [2.5D 等距示意标记与主 2D Renderer 渲染](../reports/S1-2026-12-18-v096-isometric-illustration.md)，2.5D 叠层/拆解模板见 [2.5D 叠层/拆解示意模板](../reports/S1-2026-12-18-v097-isometric-stack-templates.md)。

### V0.9.6 / R4 收敛映射

| 变更 ID | 内容 | 能力/任务落点 | 验收 |
|---|---|---|---|
| V096-U01 | 草稿、候选、命名版本三种状态分离，保存回执与并发冲突 | `composition-authoring`、`platform-runtime`、`interfaces-distribution`；14.2–14.6 | V096-T01/T02/T03 |
| V096-U02 | 项目生命周期、复制、归档、回收站与版本恢复 | `composition-authoring`、`content-management`；14.2、14.5、14.7 | V096-T03/T04 |
| V096-U03 | 四视图工作台、右侧唯一编辑面板、统一抽屉、EditorContext | `interfaces-distribution`；15.3、15.4 | V096-T05/T06 |
| V096-U04 | 内联 AI 与助手共享提案，迟到结果隔离 | `agent-knowledge`、`policy-security`；15.5 | V096-T06 |
| V096-U05 | 视频检查快照、定位复查与导出版本绑定 | `delivery-quality`、`planning-execution`；15.1、15.2、15.4 | V096-T07/T08 |
| V096-R01 | 不以旧版本兼容为约束，收敛为 V0.9.6 唯一活跃 Schema/协议 | `platform-runtime` 与全部能力；14.1 | 当前基线合同与重构证据 |

### V0.9.3 收敛优化映射

| 优化 ID | 内容 | Base/Technical 3D 落点 | 任务 |
|---|---|---|---|
| V093-C01 | 人机共用接口、有限语义目标解析、稳定引用 | `composition-authoring`，验收 V093-T01/V09-T02 | 13.1（13.5、13.9；5.9 前置） |
| V093-C02 | 三级渐进说明、紧凑真实反馈、权限与版本 | `agent-knowledge`、`interfaces-distribution`，验收 V093-T02/V09-T34 | 13.2（13.6、13.7、13.8 子集） |
| V093-C03 | 目标驱动审核 recipe、必要前置复用，不新增规划器 | `planning-execution`、`agent-knowledge`，验收 V09-T07/T09 | 13.3 |
| V093-C04 | 完整包体/进程树成本、可选包、候选减法 | `delivery-quality`，验收 V09-T03/T11/T41、V091-T10 | 13.4 |
| V093-C05 | 建模/动画/渲染分责，MG01 可选且不依赖 D304 | `technical-3d`（条件），验收 V093-T03 | 2.5、7.1–7.3（Technical 3D） |
| V093-C06 | Sculta 许可、独立验证、关联项目有限参考 | `technical-3d`（条件），验收 V093-T03 | 2.5、7.1–7.3（Technical 3D） |

## 工程规范

- [技术架构约束](../docs/architecture/constraints.md)：1+3+2+N、分层与依赖方向、状态单主、Plan/Job/Policy/Agent/Worker 边界、技术路线与能力扩展、发布纪律、强制实施方式。
- [开发规范](../docs/development/standards.md)：OpenSpec 工作流程、代码与契约规则、测试与证据、ADR、评审、完成定义与每个任务的架构漂移自查。
- [编码质量标准（Coding Standards）](../docs/development/coding-standards.md)：SOLID/KISS/DRY/YAGNI、Rust 与 Vue 3/TypeScript 规范、数据/接口/可靠性、安全与性能、测试与交付纪律、任务结束报告模板。
- [AGENTS.md](../AGENTS.md)：工程代理与开发者的统一入口。规范层级、优先级与冲突处理见各规范正文；它们不扩大 §30 范围或 §39 门禁。

任何实现任务必须按开发规范第 13 节闭环推进并以其第 11 节检查架构偏移、职责越界、状态双写、循环依赖、重复实现、过度设计、未经批准的技术路线变化与范围/证据边界；按编码质量标准执行质量检查并提交任务结束报告。代码完成/编译通过不等于功能完成，未实际运行、契约测试或验收证据不得标记通过；普通实现细节在已批准范围内自主推进，核心架构、破坏性数据、权限扩大、外部费用或重大范围调整按第 14 节取得明确批准，真实外部阻塞保留成果并记录而不伪造完成。发现的问题在本次任务内修复。架构约束必须由代码依赖检查、接口契约、权限校验与自动化测试落实，不能只依赖文档、注释或提示词。

## 变更与发布单元

| 发布单元 | OpenSpec change | 能力规格 | 源文档范围 |
|---|---|---|---|
| Base | `changes/build-base-v092` | `platform-runtime`、`content-management`、`composition-authoring`、`rendering-media`、`planning-execution`、`policy-security`、`agent-knowledge`、`analysis-repurpose`、`delivery-quality`、`interfaces-distribution` | §30.1 B01–B10 与 R4 约束、§31.1–31.2/31.5、§39.3 B（含 V096-T01～T08） |
| Speech 语音增强 S | `changes/add-speech-v092` | `speech-enhanced` | §30.1.1 S01–S02、§33.2、§38.2 |
| Technical 3D Pack D | `changes/add-technical-3d-v092` | `technical-3d` | §30.2 D301–D304、§31.3、§37；MG01 条件项 |
| GenAI 图像生成 G01 | `changes/add-generative-image-v092` | `generative-image` | §30.3 G01、§38.1 |
| 高级三维 DA01 | `changes/add-advanced-3d-v092` | `advanced-3d` | §30.3 DA01、§37 |
| AI 三维资产 DG01 | `changes/add-generative-3d-v092` | `generative-3d-assets` | §30.3 DG01、§37.3.3、§38.1.1 |
| Adaptive Composition A01 | `changes/add-adaptive-composition-v092` | `adaptive-composition` | §30.3 A01、§31.4、§39.4 |
| 知识与经验 K01 | `changes/add-knowledge-experience-v092` | `knowledge-experience` | §30.3 K01、§14.9–14.10、§24.9 |

## Base B01–B10 范围映射

| 源范围 | 覆盖能力 | 主要任务组 |
|---|---|---|
| B01 本地桌面、单写 Host、微内核、SQLite/Blob、历史/备份、权限/租约/双计划 | `platform-runtime`、`planning-execution`、`policy-security`、`interfaces-distribution` | 3、7、8 |
| B02 PPTX/PDF、图片、视频、音频、SRT/VTT、CSV/JSON 与最小授权直链导入 | `content-management` | 4 |
| B03 图文动画、画布/故事板/时间轴、关键帧/转场、截剪/拼装、音量/字幕/旁白/BGM/手工取景、IR/撤销/锁/覆盖/预演 | `composition-authoring`、`rendering-media`、`analysis-repurpose` | 5、6、9 |
| B04 主 2D Renderer、FFmpeg、导入旁白/作者字幕/Cue、精确音频与同步、无模型路径 | `rendering-media`、`content-management` | 6、4 |
| B05 黄金 A/B、主题/脚本转二维、16:9/9:16、PublishKit | `analysis-repurpose`、`delivery-quality`、`interfaces-distribution` | 9、11、12 |
| B06 有限 L2 组件、数据组件、2.5D 等距/叠层/拆解示意 | `composition-authoring`、`content-management` | 4、5、6 |
| B07 单 Agent、M1 受控组合、有限语义目标寻址、必要前置复用、缺口与批准等价编码替代 | `agent-knowledge`、`planning-execution`、`rendering-media` | 6、7、10、13 |
| B08 ContextBuilder、渐进能力说明、紧凑诊断、来源、最小知识、显式偏好、工作记忆与基础统计 | `agent-knowledge`、`content-management` | 4、10、13 |
| B09 Tauri/CLI/MCP、宿主 Plugin/Skill、Job 轮询、普通/专家交互、包管理 | `interfaces-distribution` | 8 |
| B10 保守段缓存、Q0/Q1、来源/示意审阅、等价备用、恢复/安全/许可/资源隔离与完整安装/运行资源口径 | `rendering-media`、`planning-execution`、`policy-security`、`delivery-quality` | 6、7、11、12、13 |

## 依赖与推进顺序

```mermaid
flowchart LR
  S0["S0 证伪"] --> S05["S0.5 六契约冻结"]
  S05 --> BASE["Base B01–B10"]
  S05 --> SP["Speech S"]
  S05 --> TD["Technical 3D D"]
  S0 --> TD
  BASE --> GI["Generative Image G01"]
  TD --> GI
  GI --> ADP["Adaptive Composition A01"]
  TD --> ADP
  BASE --> ADP
  BASE --> KE["Knowledge/Experience K01"]
  TD --> DA["Advanced 3D DA01"]
  TD --> DG["Generative 3D DG01"]
  GI --> DG
```

必须遵守的推进纪律：

1. 先做 Base 的 S0 证伪与 S0.5 契约冻结；选型、阈值与失败证据未登记前，不进入对应实现。V0.9.6 在 G05/G06 增加局部改写、找回草稿、草稿写入失败、回执丢失与切项目竞争观测；在 C02/C03/C05/C06 固定草稿序号、采用 CAS、引用保留、导出版本与 AI 范围（15.6）。
2. Base 的 S1（M0）、S2（黄金 A + M1）、S3（黄金 B + Base 验收）可先内部预览；只有 B01–B10、R4 对 B01/B02/B03/B05/B07/B08/B09/B10 的约束、M1、§39 blocking（含 V096-T01～T08）与 H0 安装/安全/许可证据齐备才发布 Base。
3. Speech S、D 与各 P1 单元可以先做独立尖刺，但不能互相或反向阻塞 Base；任何独立单元门禁未过不得宣称已交付。
4. 禁止以 2.5D 或预录结果冒充真实 3D；禁止以手工截剪冒充黄金 B 的智能候选；禁止把未采用的准备结果藏进生产计划。
5. 所有 change 在完成并满足对应发布清单后才归档；未实现前不把它们当作已部署能力。
6. V0.9.6 起以当前基线为唯一活跃 Schema/协议，按重构方式推进；旧版本兼容不再是实现约束，历史数据只经一次性迁移或只读保留处理（任务 14.1）。

## 能力边界摘要

- **唯一事实**：Project/Revision 是创作事实，Plan 是唯一执行图定义，Job/Attempt 是运行状态，Content 是资产事实，Delivery 是交付与验收事实。
- **三种状态**：草稿（本机持久回执）、已采用 Revision（项目事实）、交付记录（产物与验收）必须分离；草稿与未采用提案不得进入正式 Plan。
- **唯一宿主**：工作区只有一个可写 Core Host；桌面、CLI、MCP 通过 ToolGateway 与应用服务共享业务校验。
- **采用与授权**：影响创作的准备结果经 `adopt_prepared_artifacts` 进入新 Revision；外发、收费、覆盖与发布在动作前授权；Agent/MCP/Skill/知识不能自授权。
- **时间**：整数 Tick + 有理 Timebase、半开区间、整数帧号；精确模式零非预期帧偏差；音频按样本格对齐。
- **AI 边界**：Base 只有单内置 Agent 与 M1 受控 recipe 组合；不建设任意 DAG、通用搜索、自动改策略或在线训练。
- **独立性**：Base 无 Speech/3D/生成包也必须可生产；D 的真实黄金 C 独立；G/DA/DG/A/K 各自按门槛独立验收。

## 当前工作目录

- 项目上下文与写作规则：`config.yaml`
- 各 change 的正式规划文件：
  - `changes/<change>/proposal.md`：为什么与范围；
  - `changes/<change>/design.md`：架构决策、备选方案、门禁与风险；
  - `changes/<change>/specs/<capability>/spec.md`：可验收的 ADDED Requirements/Scenarios；
  - `changes/<change>/tasks.md`：带验证方式的实施与证据清单。
- 当前没有主规格；实现完成并经评审后，由 `openspec archive` 合并到 `specs/`。

## 常用校验

```bash
npx -y @fission-ai/openspec@2.4.1 list
npx -y @fission-ai/openspec@2.4.1 list --specs
npx -y @fission-ai/openspec@2.4.1 validate --all --strict
npx -y @fission-ai/openspec@2.4.1 status --change build-base-v092
```

上述命令只检查规划结构与格式，不证明任何功能或验收已经通过。真实证据必须按各任务要求的 fixture、设备、输入输出哈希、实际轨迹与审阅记录产生。
