# V0.9.6/R4 UI 当前实现 vs 原型 R4 差距分析与下一轮计划

日期：2026-12-23  
当前 HEAD：`7bd46e9`（移动端范围已回退；本报告为桌面端范围）  
依据：

- `docs/映序_V0.9.5_UI交互原型_R4.html`（原型结构/CSS/交互脚本）
- `docs/映序_V0.9.5_UI-UE设计及开发指南_R4.md`（§01–§06）
- `docs/映序_V0.9.6_完整技术设计方案.md`（重点 §22.1 R4 工作台布局与交互合同）
- 当前桌面实现：`apps/workbench/src/**`、`apps/workbench/styles.css`
- 20a–20j 实现回执、D1–D6 截图矩阵、axe 审计、D6 优化报告

## 1. 方法与结论

本报告只针对**桌面**。移动端没有设计/批准，相关实现与基线已由 `09dafd5` 回退，不再引用 M1–M3 作为验收证据。

当前已不是 12-22 的“功能表单堆叠”：四视图内容面、可折叠左栏、mode-pills、图标按钮、16:9 shot cards、Inspector header/section、时间轴标尺/播放头/折叠、公共页面 hero/tiles/cards/summary、设置 cards、light/expert、axe 修复、D1–D6 基线都已落地。**剩余差距集中在合同里的少数入口/上下文能力、部分数据可视化、真实预览/缩略图以及验证债；不应再整体重做视觉。**

### 自动验证基线

- Node **237 passed**；Rust **391 passed / 2 ignored**；OpenSpec strict **8 passed**
- D1–D6 桌面六档均无 overflow；D6 优化后 timeline stage 174→215、animation 359→400
- axe D4 19 状态：**0 violations**；仍有 19 条 color-contrast incomplete（182 nodes）需继续人工/像素对比复核
- 桌面截图基线已含：current 6、主矩阵 60、variants 48、overlays 18、fault bridge 6、fault export 6

## 2. 对照后的当前状态

### 已基本对齐（不再作为下一轮主任务）

| 领域 | 当前实现 |
|---|---|
| 壳层 | ≥901px 的 100vh shell、brand 50、rail 66、statusbar 28、projectbar 固定单行 |
| 顶栏 | mode-pills 四视图、分组工具区、图标+文字/窄容器 icon-only、撤销重做、AI/检查/导出 |
| 左栏 | 可折叠、结构/草稿 tabs、场景与层树、状态徽标 |
| 舞台 | 980px 上限、按容器高度约束、preview-status/overlay、近似预览明确标识 |
| 分镜 | 16:9 shot cards 来自真实 layer 数据、空态、问题徽标、选中态 |
| Inspector | 统一 header/body、section 节奏、子滚动、kicker/target；四类 Inspector 一致 |
| 时间轴 | 185/34 高度、label 79、类型色、选中行、ruler/playhead/比例 clip、折叠 |
| 公共页面 | home hero/项目首字封面、asset 类型色块、jobs/delivery 真实计数摘要、设置 4 cards |
| 外围 | theme/expert 持久化、light token、expert-only、drawer sticky、reduced-motion |
| 质量 | D1–D6 矩阵、variants/overlays/faults、axe 0 violations、对比度修复 |

## 3. 仍存在的桌面差距

优先级依据：是否被 V0.9.6 §22.1 / UI-UE 指南明确要求 > 是否影响真实任务完成 > 纯原型观感。

| ID | 差距 | 证据 / 对照要求 | 影响 | 优先级 |
|---|---|---|---|---:|
| **G1** | **首页缺“创建目标/导入”入口** | V0.9.6 §22.1：“首页聚合最近项目、创建目标和导入入口”。当前 `home-page.mjs` 只有 hero、newProjectForm、最近项目网格、查看全部；`home.*` i18n 也无导入入口。 | 用户按目标/资料开始的入口不完整，只剩先建空项目；导入路径无正式入口 | P0（需区分现有合同与缺口） |
| **G2** | **我的项目没有列表/卡片切换** | V0.9.6 §22.1：“支持搜索和列表、卡片切换”。`projects-page.mjs` 固定 `.project-grid`，controller 只有 search/stateFilter/draftsOnly，无 viewMode；i18n 无列表切换。 | 大项目库扫读效率低；要求明确的切换缺失 | P0（低风险、可马上做） |
| **G3** | **左栏没有按视图给上下文内容** | V0.9.6 表：创作方案→资料/素材；脚本分镜→默认收起+定位；动画→素材/组件/场景层级；时间轴→轨道/素材导航。当前 `appendWorkbenchLeftPane` 无论 view 都是“结构/草稿”两 tab + 场景树 + 草稿 textarea。 | 左栏对当前任务仍偏通用，不能承担“当前任务需要的资源与导航” | P0（结构改动，中等） |
| **G4** | **没有通用 modal/dialog 浮层体系** | 原型有 `.modal-bg/.modal`、modal head/body/actions；V0.9.6 §22.1.2 要求 Esc 优先关顶层、回焦。当前 grep 无 `aria-modal`/通用 modal；只有 tool-drawer、assistant-drawer、project-menu 与 feedback toast。 | 需要阻断确认/多字段对话的场景没有统一容器；浮层焦点/回退规则不成体系 | P1 |
| **G5** | **任务运行进度只有文字，没有进度可视化** | V0.9.6 §22.1：“任务中心显示运行进度…”。当前 `jobs-page.mjs` 只渲染 “0/2 节点”文本（progress.completed_nodes/total_nodes），无 `<progress>`/进度条；原型有 progress/stat。 | 长任务扫读慢；用户需要读文字计算 | P1（小） |
| **G6** | **修改预演（candidate）视觉仍偏开发工具** | 原型有 `.proposal-card`、change-line、impact-strip；当前 `candidate-panel.mjs` 的高级命令 textarea 是 expert-only，预览主要给 `candidates.impact` 计数 + adopt/cancel；文本/时长有 diff 文案，但 transform/动画等未统一成原值→新值→目标→影响卡片。 | 候选采纳前的“改了什么/影响什么”弱，容易只看到命令或计数 | P1 |
| **G7** | **真实预览/项目/素材缩略内容尚未接入** | 当前 stage 对真实 layer 是可靠近似预览，状态如实标识 approx；`asset-card` 只有类型色块，project-card 只有项目名首字伪封面。真实 renderer/preview 的缩略帧未接入。 | 素材/项目卡和舞台仍不是“最终画面”的语言；但不能用假图填补 | P1/受阻（依赖真实渲染/缩略合同） |
| **G8** | **a11y incomplete / 键盘读屏验收债** | axe D4 0 violations，但 19 条 color-contrast incomplete（182 nodes）；当前仅对主要 gradient stops 做过手工抽样。真实 GUI 全页 Tab 环/读屏语义“后续专项验收”仍未完成。 | 未证明完整 WCAG 合规；回归风险在动态元素/主题 | P1 |
| **G9** | **无自动视觉 diff 或门槛** | 已有 PNG/manifest/hash 与 state 矩阵，但没有 pixel-diff 阈值门禁、没有每次构建自动判定“相比基线变化是否可解释”。 | 未来改动可能重新引入 layout drift 而不被 CI 拦住 | P1（工程） |
| **G10** | **公共页面空/错/加载态未统一提升** | 多数 public page 仍为 `<p>`/status text；原型有 card/empty/summary 层级。20h 已补 hero/cards/summary，但没有统一 `empty/error` 组件语言。 | 低数据量/故障时视觉完整性不足 | P2 |
| **G11** | **原型 demo 专属页面/流程尚未有真实合同** | 原型 nav 还有 kits/knowledge/packs，另有长视频 candidates；当前 nav 无这些入口。`V0.9.6` 对它们有未来发布单元/合同约束，但当前 Base 没提供可点入口 | 不能为了像原型而加假页面/假数据 | 范围门禁，不是立即 UI bug |
| **G12** | **首页 promptbox/起始 tiles 未实现** | 原型 hero 有 promptbox + 多入口 tiles；V0.9.6 §22.1 只明确最近项目、创建目标、导入入口，提示词/智能起点需要提案/后端能力 | 原型观感差距，但不应伪造 AI/意图提交 | P2/受阻 |

## 4. 下一轮任务拆分

### 第一组：合同明确、低/中风险，先做

| ID | 任务 | 实施要点 | 验收 |
|---|---|---|---|
| **R4-UI-24** | 我的项目：列表 / 卡片切换 | 在 project-ops UI-only state 加 `viewMode: grid|list`；页面保留现有全部筛选、搜索、操作按钮；新增两个 aria-pressed 按钮；可选 localStorage 持久化；同一 project card 复用数据 | 切换后数据/选择/筛选不丢，不写 Host；键盘可操作；无 overflow；D4/D6 与 light 截图；Node 结构测试 |
| **R4-UI-25** | 任务中心：真实进度条 | 用 `job.progress.completed_nodes/total_nodes` 渲染 `<progress>` 或 bar；indeterminate 使用真实 indeterminate；失败/取消/已完成状态不要伪造进度；保持进度文本 | 实际 2 个 job 的进度与现有 text 一致；aria-label/aria-valuetext；D4 截图确认；无新增空 label |
| **R4-UI-26** | 首页：目标入口与导入入口 | “创建目标”链接到真实新项目/创作方案流程，避免伪目标；“导入”只在 Host 已有导入 command 后开放；若无合同，显示诚实的不可用/下一步说明而不是 dead button | 每个入口有真实下一步；不调用未实现 API；键盘/aria；与现有新建项目、最近项目布局一致 |
| **R4-UI-27** | 左栏按视图上下文 v1 | 保持现状数据，不写 Host：creative=资料/素材占位+目标摘要；script=默认折叠（已有）+镜头定位；animation=场景/层树+可用资源；timeline=轨道/素材导航；每个视图给准确标题、空态和归位按钮；不复制 fields | 四视图左栏明显对应各自任务；切换仅改 UI 状态、不丢草稿、不写 Revision；键盘/焦点回归；D4/D6 matrix |
| **R4-UI-28** | Candidate 变更预演卡片 | 用真实 preview payload 统一显示原值→新值、目标、影响计数；文本选择/时长等已有 diff 改统一卡片；高级 JSON 仍 expert-only；确认/放弃/稍后查看状态清楚 | 真实预演选择后显示正确对象/值；adopt/cancel 行为不变；无伪造 before/after；现有 tests 升级 |
| **R4-UI-29** | Modal/dialog 统一层 | 新增可复用 dialog base：role=dialog aria-modal、标题/body/actions、背景、Esc 优先关闭、Tab trap、回焦；先只接一个真实需要确认的现有流程（如删除类），不引入假流程 | 键盘焦点完整、Esc 返回触发点；tool-drawer/assistant 不回归；DOM/a11y 测试 |

### 第二组：质量门禁与视觉完成度

| ID | 任务 | 实施要点 | 验收 |
|---|---|---|---|
| **R4-UI-30** | Axe incomplete 收敛 | 用渲染后像素/人工对比补齐 D4 19 条 incomplete（182 nodes）的结论；能修的颜色对比继续修，确认是工具限制的记录理由 | 每条 incomplete 有 owner/结论；violations 保持 0；不把 unknown 当 pass |
| **R4-UI-31** | 真实键盘/读屏专项 | 在 D4/D6、dark/light、4 视图跑完整 Tab 环、Esc 顶层、回焦、焦点可见、aria 名称/状态 | 结果表+问题修复；完整读屏语义逐控件核对；不靠自动 axe 替代 |
| **R4-UI-32** | 视觉 diff 门禁 | 把已存的 PNG/hash 基线用于 threshold diff；明确定义允许变化的白名单/像素阈值；报告 >threshold 差异的 state/viewport | 一次构建可产出 diff summary；不会把截图噪声当 regression；人工可复核 |
| **R4-UI-33** | 空/错/加载态统一 | 对 public pages：统一 empty/error/loading card 组件与帮助文案层级（只用真实状态）；含 0 项目、0 素材、失败重试 | D4 axe/截图；不改变失败/重试语义 |
| **R4-UI-34** | 真实缩略/预览接入（依赖渲染器） | 用真实 renderer/预览缩略替换首字伪封面/类型色块（能取到真实媒体帧时）；否则保持占位与“尚无帧” | blocked 于 renderer/preview 合同；不伪造图片 |

### 第三组：明确不纳入本轮（scope gates）

- 场景套件 `kits`、知识记忆 `knowledge`、能力与模型 `packs`、长视频候选 `candidates`：需要产品范围 + Host 合同，不能为了复刻原型增加假页面。
- 原型 promptbox/智能起点 tiles：需要真实意图/提案服务。
- 多轨预览/字幕/无静音音频等真实预览渲染：需 renderer 支持；当前只保持真实近似预览及“不支持”提示。

## 5. 建议执行顺序

1. **R4-UI-24** 列表/卡片切换（低成本、合同明确）
2. **R4-UI-25** 任务进度条
3. **R4-UI-26** 首页创建目标/导入入口（先判定合同是否足够）
4. **R4-UI-27** 左栏按视图上下文
5. **R4-UI-28** Candidate 预演卡片
6. **R4-UI-30 → R4-UI-31 → R4-UI-32** 可访问性/视觉门禁
7. **R4-UI-29** modal/dialog 统一（依赖真实使用场景）
8. **R4-UI-33** 空错加载；**R4-UI-34** 真实缩略/预览（依赖 renderer）

每条任务延续既有门禁：Node 结构/状态测试、Rust 相关回归、真实 Tauri/WebView UIA 验证、axe/D1–D6 截图；不得以原型演示数据/AI 假响应/假渲染填充。

## 6. 未决问题（需要产品/设计确认）

1. 首页“创建目标”与当前“新建项目”是同一个入口还是两步？导入入口目前是需求还是先提示不可用？
2. 左栏按视图内容的真实资料来源：项目资料/素材/组件目前有哪些 Host 投影可直接使用？尚无投影的部分是否显示空态还是隐藏？
3. 项目列表/卡片切换偏好是否要持久化？列表行需要显示哪些字段（时间/版本/目标/草稿）？
4. 是否批准新增确认类 modal 交互，还是保持现有 inline/drawer 风格？
5. 真实缩略帧/预览 UI 的批准范围与 renderer 能力边界（继续用诚实占位，还是暂停相关视觉任务）？

## 7. 执行更新

- **R4-UI-24 已实施并验收**（2026-12-23）：项目列表/卡片切换；见 [R4-UI-24 回执](S1-2026-12-23-v096-r4-ui-24-projects-view-toggle.md)。下一项按顺序为 R4-UI-25 任务进度条。
- 验证时 Host head 为 Revision 21（此前 17:12 的 5 次 adopt，非本轮视图切换引起），全桌面截图基线已统一重拍为 Rev21。

- **R4-UI-25 已实施并验收**（2026-12-23）：任务中心真实进度条，原生 progress/max/value/aria、indeterminate 无值、job-row 等宽；见 [R4-UI-25 回执](S1-2026-12-23-v096-r4-ui-25-jobs-progress.md)。下一项 R4-UI-26 首页入口。

- **R4-UI-26 已实施并验收**（2026-12-23）：首页“创建目标”真实表单+进入brief；“导入”明示Host通道未接入，仅真实“查看素材库”链接；见 [R4-UI-26 回执](S1-2026-12-23-v096-r4-ui-26-home-entry.md)。下一项 R4-UI-27 左栏按视图上下文。

- **R4-UI-27 已实施并验收**（2026-12-23）：左栏按视图上下文（资料/镜头/结构/轨道），真实 goal/assets/tracks，storyboard 默认收起；见 [R4-UI-27 回执](S1-2026-12-23-v096-r4-ui-27-left-context.md)。下一项 R4-UI-28 Candidate 预演卡片。

- **R4-UI-28 已实施并验收**（2026-12-23）：统一 Candidate 预演卡（原值→候选值、目标、影响、warnings/missing、稍后查看）；见 [R4-UI-28 回执](S1-2026-12-23-v096-r4-ui-28-candidate-preview.md)。下一项 R4-UI-29 modal/dialog 统一层。

- **R4-UI-29 已实施并验收**（2026-12-23）：modal/dialog 统一层，删除场景先确认后 preview；focus trap/Esc precedence/inert/回焦；见 [R4-UI-29 回执](S1-2026-12-23-v096-r4-ui-29-confirm-modal.md)。下一项 R4-UI-30 axe incomplete 收敛。

- **R4-UI-30 已实施并验收**（2026-12-23）：axe incomplete 分类收敛，修复真实 `.layer-tree-kind` 4.36→6.84；最终 violations0；见 [R4-UI-30 回执](S1-2026-12-23-v096-r4-ui-30-axe-incomplete.md)。下一项 R4-UI-31 键盘/读屏专项。

- **R4-UI-31 已实施并验收**（2026-12-23）：28 状态真实 Tab 环 + AX 树，906 停靠点全达/0 focus 缺失、934 交互节点 0 空名、4 landmarks 全覆盖；见 [R4-UI-31 回执](S1-2026-12-23-v096-r4-ui-31-keyboard-a11y.md)。下一项 R4-UI-32 视觉 diff 门禁。

- **R4-UI-32 已实施并验收**（2026-12-23）：视觉 diff 门禁脚本+一键捕获比较+阈值自测；144张基线 passed（119 same/25 minor noise/0 regression）；见 [R4-UI-32 回执](S1-2026-12-23-v096-r4-ui-32-visual-diff.md)。

- **R4-UI-33 已实施并验收**（2026-12-23）：统一 public-page state-panel，materials/jobs/delivery 失败改用真实 error+retry；home/projects空态统一；见 [R4-UI-33 回执](S1-2026-12-23-v096-r4-ui-33-state-panels.md)。下一项 R4-UI-34 真实缩略/预览（依赖 renderer）。

- **R4-UI-34 部分实施**（2026-12-23）：真实资产 `thumbnail` representation 已接素材卡（getAsset→thumbnail content_hash→mediaUrl img）；renderer 场景帧预览仍无 preview/frame 合同，blocked；demo 0 assets 无 live `<img>` 证据。见 [R4-UI-34 部分回执](S1-2026-12-23-v096-r4-ui-34-asset-thumbnails.md)。

- **真实预览帧合同方案评审（2026-12-24）**：R4-UI-34 根阻塞；比较 A 预览 Job 单帧（推荐评估）/ B 同步 HostRequest / C 仅已有成片 UI seek；建议先做 A 的 ADR/spec，未批准前不实现新 Host 请求。见 [预览帧合同方案评审](S1-2026-12-24-v096-preview-frame-contract-proposal.md)。

- **T03 回收站 UI 切片已完成（2026-12-24）**：项目卡新增移入回收站/还原路径，归档只读拒绝草稿但保留输入；T03 仍 partial（旧库迁移/备份恢复 E2E 未重验）。见 [T03 回收站 UI 回执](S1-2026-12-24-v096-t03-project-recycle-ui.md)。

- **R4-UI-34 live thumbnail 补证（2026-12-24）**：受信导入合成 PNG 后，真机素材卡 img.asset-thumbnail 实际加载 160×90，src 为真实 thumbnail hash；renderer 场景帧合同仍 blocked。见 [T04/T07 真实导入执行](S1-2026-12-24-v096-t04-t07-trusted-import-live.md)。
