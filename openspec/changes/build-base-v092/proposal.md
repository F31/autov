# Proposal

## Why

V0.9.6 在 V0.9.3/V0.9.5 的基础上，把创作者最常遇到的三件事列为 Base 阻断要求：本机是否已保存草稿、修改是否已采用为 Revision、指定版本是否已交付；三者分别由草稿写入回执、Revision 提交回执和交付记录证明。R4 将工作台定为创作方案/脚本分镜/动画编辑/时间轴四视图与右侧唯一编辑面板；V0.9.6 增加 EditingDraft、CreationProposal、NamedVersion、项目生命周期、视频检查快照与导出版本绑定，并明确手工路径始终可用、关闭 AI 不阻塞创作。Base 仍是首个可独立发布的单元；当前仓库已有生产 Rust 垂直切片、SQLite Schema v21、Composition Schema v7 与 61/124 项 Base 任务证据（Core Host/IPC、Revision、Plan/Job、Policy、导入、恢复、远程对账与验收导出，以及任务 14.1–14.7 及 14.6 项目/编辑部分的当前基线重构、项目生命周期、草稿与个人恢复位置持久化、候选预览/采用、项目逻辑备份与 GC 保留根、素材库项目引用/访问范围与撤权、15.1 检查快照聚合/过期重查、15.2 导出版本绑定、Host API 协议 12/CLI 映射），但 B01–B10 的完整产品、R4 工作台、候选 UI/Agent、候选/版本体验、视频检查、桌面/MCP、黄金 A/B、M1 与发布门禁仍未完成。详见 [V0.9.6 设计方案](<../../../docs/映序_V0.9.6_完整技术设计方案.md>) §10.6、§11.6、§16.5、§17.5、§22、§30.1、§39.3 与 [R4 UI/UE 指南](<../../../docs/映序_V0.9.5_UI-UE设计及开发指南_R4.md>)。

Base 的产品价值不是“能导出视频”，而是用户能用自然语言或普通向导，在不理解 Provider、Job、IR 的情况下得到可编辑、可局部修改、可追溯的真实成片，并且清楚知道草稿、已采用版本与交付的区别。黄金 A（文档培训）与黄金 B（长转短）是这条路径的必要证据；同时无 LLM 路径必须与 Agent 路径使用同一 IR 与命令语义，M1 必须真实完成受控自动组合。V0.9.6 的 R4 交互正确性（草稿恢复、项目生命周期、四视图、检查定位、导出版本绑定）同为 Base blocking；变更目录名保留历史创建名 `build-base-v092`，当前设计基线以 V0.9.6 + R4 为准。

## What Changes

- 新建 10 个 Base 能力规格：单写宿主与可靠存储、内容与导入、创作 IR 与 Revision、创作包与 2.5D、编译渲染与媒体、双计划与 Job 执行、授权与安全、Agent 与最小知识/记忆、分析长转短、交付与质量、统一交互与分发。
- 建立 Base 的阶段任务：S0 证伪实验、S0.5 六契约冻结、S1 M0 共用创作、S2 黄金 A 与 M1、S3 黄金 B 与 Base 发布验收。
- 固化不可协商的边界：单一可写 Core Host、唯一 Composition Revision、Plan 唯一图定义、准备结果经命令采用、同一 SQLite Unit of Work、精确有理时间、副作用先授权、故障可恢复且可检测。
- 按 V0.9.6/R4 扩展 Base 规格：EditingDraft、ProposalRecord、NamedVersion、项目 active/archived/recycled 生命周期与复制/恢复；视频检查快照与定位复查；导出确认固定 Revision、禁止静默漂移；R4 四视图、EditorContext、单辅助抽屉与右侧唯一编辑面板；内联 AI 与助手共享提案；素材库/跨项目引用/保留根；草稿与提案不进入正式生产。
- 新增任务组 14（V0.9.6 基线重构与编辑状态）与 15（R4 工作台、视频检查与导出版本）。任务 14.1 明确：V0.9.6 当前基线是唯一活跃 Schema/协议，按重构方式删除旧版本兼容分支与逐版本兼容测试；历史数据只经一次性离线迁移或只读保留处理，不再考虑逐版本兼容。
- 明确不属于本变更：Speech S（S01–S02）、Technical 3D Pack D（D301–D304）、生成式 G01、自适应 A01、知识增强 K01、高级三维 DA01、三维生成 DG01。它们分别由独立 change 规划，不得阻塞 Base，也不得在 Base 发布中替代或冒充。
- 交付可运行的 Base 垂直切片与对应证据：黄金 A、黄金 B、M1 同素材不同目标、无 LLM 向导、H0 设备、安装安全、许可与 §39.3 中 Base 适用的 blocking 证据。
- 将 V0.9.3 收敛优化映射到既有能力：有限语义目标寻址（V093-C01）、三级渐进能力说明与紧凑观察（V093-C02）、审核 recipe 必要前置复用（V093-C03）、完整安装/运行资源口径（V093-C04）；技术三维 MG01（V093-C05/C06）作为独立 change 的条件子能力，不阻塞 Base。
- 验收增补 V096-T01～T08：草稿保存与恢复、并发/陈旧候选/采用事务、命名版本与项目生命周期、跨项目素材保留、四视图与迟到预览、内联 AI 迟到结果、视频检查定位复查、导出版本绑定。R4 对 B01/B02/B03/B05/B07/B08/B09/B10 的约束均为 Base blocking。

## Capabilities

### New Capabilities

- `platform-runtime`: 单工作区单写 Core Host、最小微内核生命周期、SQLite Unit of Work、崩溃恢复、备份恢复与事件审计；V0.9.6 增加草稿/候选/命名版本/项目状态存储、草稿序号与一次性基线迁移。
- `content-management`: 不可变内容与表示、血缘/权利/保留、本地与授权直链导入、文档转换报告、视觉页覆盖及最小知识条目；V0.9.6 增加素材库、跨项目引用与草稿/提案保留根。
- `composition-authoring`: Project/Goal/Revision、唯一 Composition IR、字段级权威与互斥模式、精确时间、命令/预演/撤销、可编辑性合同，以及模板/组件/数据/2.5D 与受限 DSL；V0.9.6 增加草稿、提案、命名版本、项目生命周期与基线拒绝旧字段。
- `rendering-media`: 纯编译器与 MediaGraph、精确帧与音频合同、主 2D Renderer、FFmpeg 媒体、预览同源和保守段缓存。
- `planning-execution`: Operation/Preparation/Production 计划、canonical plan hash、采用与审批、Job/Attempt/Lease、取消恢复、提交一致性与远程对账；V0.9.6 增加导出版本绑定与草稿隔离。
- `policy-security`: 副作用授权与预算账本、可信签发与撤销、网络/文件/模型输入安全、包与工具信任边界；内容确认不等于外发/付费授权。
- `agent-knowledge`: 单内置 Agent、向导/辅助/自动模式、ContextBuilder、M1 受控组合、最小知识检索、用户偏好、记忆边界与经验统计；V0.9.6 增加内联 AI 与共享提案、迟到结果隔离。
- `analysis-repurpose`: 转录/大纲/候选/取景分析产物、作者字幕优先、长视频分段检查点、候选 stale 与复用边界。
- `delivery-quality`: DeliveryProfile/Revision、PublishKit 版本、AcceptanceReport、Q0/Q1 质量检查与来源/示意审阅；V0.9.6 增加视频检查快照、定位复查与验收证据完整性。
- `interfaces-distribution`: Tauri/CLI/MCP 统一入口与错误契约、普通/专家界面、高层工具与 Job 轮询、宿主插件/Skill 与能力包管理；V0.9.6 增加 R4 应用用例、四视图工作台与编辑上下文。

### Modified Capabilities

- 无。当前没有已归档的主规格；本变更在自身 Base 能力基线内扩展 V0.9.6/R4 行为要求，不新增独立能力或改变发布单元边界。

## Impact

- 当前已有生产 Rust 实现、Schema v21 与测试证据；任务 14.1 已按重构方式收敛当前基线，删除旧版 Composition/Pack/SQLite 运行时兼容链与兼容 fixture，并将 SQLite 改为单一基线 DDL；任务 14.2–14.7 及 14.6 的项目/编辑部分已实现项目状态/metadata_version、NamedVersion/ProjectOrigin、fork/restore、归档只读、回收站忙碌检查、EditingDraft/保存回执、个人恢复位置、CreationProposal/preview_change/adopt_proposal、项目逻辑备份恢复、GC 保留根、素材库项目引用/访问范围与撤权、Host API 协议 12/CLI 映射及 v15 离线迁移；15.1 已实现检查快照基础（list_checks/recheck、过期重查、缺失证据阻断标记）；15.2 已实现导出版本绑定（prepare_export/confirm_export、草稿确认、head 变化重选、空项目阻断）；其余任务 14–15 将继续补齐 Host API 请求/响应、Tauri 桌面工作台、候选 UI/Agent 与可能的前端结构，并需同步契约、迁移、权限、错误码与测试；V096-T01～T08 尚无完整证据。
- 影响未来的 apps（`core-host`、`desktop-tauri`、`cli`、`mcp-server`）、kernel、contracts、components、providers、storage、packs 与测试目录，对应关系见 `design.md`。
- Base 发布受独立门禁约束：必须在 H0 环境通过适用 blocking 项、形成 B01–B10 证据并验证无 Speech/3D/生成依赖的离线路径；S0 证伪失败或 S0.5 冻结不通过时不得进入受影响的实现阶段。
- 预期外部依赖包括 FFmpeg 构建及许可、一个经 PoC 选定的主 2D Renderer、一个经 PoC 选定的内置 Agent Runtime、字体与示例素材许可。未取得证据与许可的候选不得进入发布包。
- 任务勾选以实际测试与证据为准；未完成项保持未勾选。V0.9.3 新增的 Base 验收 V093-T01/T02 仍为 blocking，V0.9.6 新增 V096-T01～T08 为 Base blocking；技术三维 MG01 仅在拟发布时验证 V093-T03，不进入 Base/D 默认依赖。
- 任务 14.1 的重构将移除旧版本运行时兼容与逐版本兼容测试；这是用户明确要求的基线调整，需在实现时同步 ADR、架构约束、Schema/接口版本说明与迁移/备份策略。历史 Revision 的“版本可读”仅通过一次性离线迁移或只读保留处理，不保留长期运行时兼容分支。
