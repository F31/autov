# V0.9.6/R4 工作台与原型 R4 的视觉/布局差距分析与优化规划

> **范围纠正（2026-12-23）**：用户指出移动端从未设计/批准。M1–M3 移动基线、移动专属 CSS（单列恢复/jobs 行/底部导航）与对应专用报告已回退移除；本页中 mobile/M1–M3 段落仅为撤回前历史记录，**不作为当前验收依据**。见 [范围纠正报告](S1-2026-12-23-v096-r4-ui-scope-correction.md)。


日期：2026-12-23
对照原型：`docs/映序_V0.9.5_UI交互原型_R4.html`
对照实现：`apps/workbench/styles.css`、`apps/workbench/src/components/**`、`apps/workbench/src/pages/**`
前置分析：`reports/S1-2026-12-22-r4-ui-ux-gap-analysis-and-plan.md`

## 1. 结论

当前工作台已经不是 12-22 时的“功能表单堆叠”：四视图内容面、可折叠左栏、分组项目条、Inspector 分组、时间轴标尺/播放头、固定状态栏、Toast、可固定 AI 助手、图标 rail 等都已落地。因此本轮不应重复执行旧 P0 计划，也不应重新换一套色板。

**剩余差距主要是“原型级视觉完成度”和统一组件系统，不是功能缺口。** 对照代码/DOM（本轮无截图肉眼比对）观察到的最大差距是：

1. **全局壳层没有严格锁成内嵌工作区**：原型是视口锁定的 header/rail/content/statusbar 结构、紧凑尺寸和分级断点；当前 `.shell` 仍是 min-height，`.projectbar` 可换行，三栏仍为 290/350，而不是原型最终叠层的约 216/326（工作板 200/342）。
2. **顶栏/按钮体系仍是“文字表单按钮”风格**：视图切换是下划线 tab，不是 mode-pills；撤销/重做是字符；检查/候选/导出/助手的 action 始终占字；没有紧凑 icon+label 模式，也没有稳定的 primary/secondary/icon 按钮语法。
3. **左栏的信息架构仍是长表单**：草稿 textarea、保存、场景列表、添加文字/矩形、新文本输入顺序堆叠；没有原型的左栏 tabs、当前镜头/层树、只读标记、上下文折叠按钮。
4. **中区缺少原型最有辨识度的卡片语言**：没有 `r2-shot-grid` / 16:9 分镜缩略卡、场景编号/时长徽标、`hero/tiles`、`stage-overlay`、`preview-status`。当前 stage 最大 760px，原型约 980px；故事板仍是小号列表型按钮。
5. **页面仍是“标题 + 段落 + 列表/卡片”**：原型首页有 hero/prompt、项目卡有 16:9 图，素材卡有类型色块图标，任务/交付有统计/进度结构，设置是两列 setting rows；当前大多为普通 p/h3 + 文本行。
6. **原型的外围系统仍未实现**：浅色主题（`body.light`）、普通/专家模式（`.expert-only`/`mode-pills`）、模态（`modal-bg`）、统一窗格/抽屉 chrome、hover/loading/empty 的视觉层级。

**基础色板与排版并不差**：当前深色 token 与原型 R4 接近，13px 正文/1.55 行高、accent 色、圆角、阴影方向一致。建议做“结构与组件对齐”，而不是全量换肤。

## 2. 原型与当前的关键数值

| 项目 | 原型 R4（多层样式叠后） | 当前 | 影响 |
|---|---|---|---|
| 壳层 | `100vh` 锁定网格；rail 约 66px；brand 约 48–50px；projectbar 约 62px；statusbar 26–28px | `.shell` 为 `min-height:100vh`，`grid-template-rows:auto auto 1fr` 加隐式 statusbar 行；brand min 58；projectbar min 58 且 `flex-wrap` | 工作区可能超出视口；层级更松散；不同窗口宽度下栏高/密度不一致 |
| 工作区三栏 | 约 216/1fr/326；工作板约 200/1fr/342；窄屏约 180/300 | 290/1fr/350；左栏折叠后 1fr/350 | 当前左栏过宽、中央舞台被挤压，和原型比例明显不同 |
| 视图切换 | `.mode-pills` 圆角实心选中态；约 12–13px；组内紧凑 | `.view-tab` 下划线选中态；在 projectbar 中独立成 nav | 视觉重心和“模式切换”感不同，原型更像模式切换而非页面 tab |
| 顶栏动作 | 图标按钮 + tooltip/aria；动作成组；窄屏隐藏按钮文字 | `top-action` 大多为 11px 文字；撤销/重做是普通字符；所有 action 直接平铺 | 横向拥挤、可扫读性弱，和原型按钮风格差距最直观 |
| 顶栏尺寸 | 单行、紧凑、分组明确 | 可 wrap，长标题/断点下会成多行 | 1440/1366 等窗口的稳定布局未保证 |
| 时间轴 | 160–185px 固定高度；折叠 34px；track 28px；类型色块、label 列、ruler/playhead | 有不等高 padding；大致 28–34px 行与 ruler；无 `.timeline.collapsed`、无高度锁定 | 当前“时间关系”已有，缺版式一致性与可折叠性 |
| 舞台画布 | 由容器高度决定宽度，最大约 980px；点阵 stage；`stage-overlay` / `preview-status` | 宽度上限 760px；有圆点背景；无 overlay/状态点 | 画布显小、状态不可见，视觉上不像主舞台 |
| 卡片 | 项目/场景/素材/分镜都有 16:9 视觉区；tile、stat、plansteps、kit-preview | 项目卡是渐变文字卡；场景是文本 button；素材卡文本为主；无 shot 网格 | 页面“像文档而不像创作工具”；缩略图和层级是最明显的视觉落差来源 |
| 主题/专家 | `body.light` token；`body.expert .expert-only`；普通/专家切换 | 仅深色；无 theme/expert UI 状态 | 原型的外围视觉体验缺失；但属于 P2，不应先做 |
| 断点 | 约 1450/1120/950/680 多层（加视图内 1350/1120） | 1360/1100/950/900/700；主 290/350 在此前基本不缩 | 部分窗口宽度下会换行/挤压；需对齐布局密度而非简单缩字 |

## 3. 逐屏差距（只列仍未对齐的）

### 3.1 全局壳层与 rail

- 原型把应用做成“固定视口的桌面工具”：`shell` 100vh、rail 固定、状态栏在底；当前工作台在 `min-height` 下自然增长，项目栏可换行，底部状态栏依赖隐式第 4 行。
- 原型 rail 约 66px，图标 20px，项高约 55px；当前 rail 70px、图标 17px、项高 46px（min-height）。图标和标签层级偏小。
- 原型有 `kits`/`knowledge` 等入口；当前 rail 只有 home/projects/workbench/materials/jobs/delivery/settings。**这些是否进入 Base/R4 需产品确认，不能为了像原型而新增假页面。**

### 3.2 顶栏、视图切换、动作按钮

- 原型最终以 `.mode-pills` 作为四视图切换主体；当前 `.view-tab` 只是带下划线的 tab。
- 当前 projectbar 把名称、revision、保存状态、视图、左栏、撤销/重做、检查、候选、导出、助手全部平铺；原型拆分“名称+版本+状态 / 视图切换 / 工具动作”，并有图标按钮和窄屏显隐规则。
- 当前按钮大小/边框/主次不统一：很多 `top-action` 是小号文字按钮，`primary` 在面板中不一致；原型具备明确的 iconbtn、primary、outline、quiet、disabled 层。

### 3.3 左栏

- 原型左栏有 `leftTabs` + 就地折叠按钮 + pane-scroll 内容；不同视图显示不同资源的树/列表。
- 当前左栏永远是“草稿文案 → 保存 → 场景列表 → 添加场景/文本/矩形/删除”的纵向表单流；没有场景/图层树结构；草稿输入占用最显眼位置。
- 原型有当前镜头编号、层行/图标、选中态、只读标记、编辑提示；当前场景列表只有 id + 元信息小字。
- 左侧折叠按钮当前在项目条，文案“收起左栏/展开左栏”；原型是在左栏 tab 头内的图标按钮。

### 3.4 创作方案 / 脚本分镜 / 中区舞台

- 当前 `creative-surface` 和 `script-workspace` 都已有，但视觉上原型的分镜是 `r2-shot-grid` 16:9 缩略卡 + 标题/时长徽标；当前是文本 `script-nav` 行和 `script-detail` 面板。
- 当前中央舞台是 760px 上限 + flex 居中的文字层预览；原型是视口等高（container query 约 980px）的 16:9 画布 + 点阵背景 + 顶部状态点 + loading/failed overlay。
- 当前有 `preview-layers` 叠层，但没有“封面/缩略图/分镜画面”的视觉；从原型看，分镜和卡片是第一眼是否像“视频创作工作台”的决定性元素。
- 创作方案当前已有可编辑字段（brief fields），但布局是普通 panel 表单，不是原型 `creative-form` + `creative-grid` 的分组布局（2 列 brief + 右侧计划摘要）。先不要新增无合同字段。

### 3.5 右栏 Inspector

- 当前已有 `inspector-section`、折叠 advanced JSON、clip field，但各 inspector 仍像字段清单：缺统一的 kicker/eyebrow 标题、section header、属性两列网格/fieldline、底部动作区和 sticky 焦点动作。
- 需保留真实的 “影响/警告/预览/采用/取消” 文案和语义；视觉统一不能改动这些流程。
- 需兼顾 350px（当前）改到 326px 后长文本不溢出。

### 3.6 时间轴

- 已经具备 ruler/playhead/proportional clip/drag；这部分只做视觉与容器对齐，不重做逻辑。
- 缺原型 `timeline.collapsed`（34px）和固定高度；track label 列原型约 79px，当前 90px；clip 类型色目前仅有统一蓝色/绿色调，原型 audio/caption/overlay 语义色更明确。
- 缺原型 `tracks-label` 图标/选中行背景的视觉表达，以及时间轴 head 的紧凑工具区。

### 3.7 公共页面

- **首页**：当前只有 kicker/title/lead + 最近项目卡 + “全部项目”；原型是 hero + promptbox + 3 张起步 tile + `recentProjects`。可以迁移“hero/开头行动”，但 promptbox/假推荐内容不能假实现。
- **我的项目**：当前 project-card 为 220px min 的文字渐变卡，缺缩略图 `pic4`（16:9）、列表/网格切换、最近编辑徽标形态和工具栏节奏。
- **素材**：当前 asset-card 文本 + 选中图预览；原型是类型色块缩略图、2 列栅格、搜索框和分类筛选。需用真实资产类型与真实缩略/占位，不伪造素材。
- **任务/交付**：当前 `delivery-row` 是 flex/grid 文本条；原型有表格、状态 tag、进度条/统计块。可先做计数摘要、状态徽标、进度条。
- **设置**：当前 h2 + 平铺 p/input；原型是 settingrow 两列 + switch + 分组。可迁移布局与开关视觉（保持实际 AI 设置语义）。
- **Jobs**：当前文本行，无任务状态/进度图形；原型 `progress`/`.statgrid` 结构值得复用。

### 3.8 外围：主题、专家、浮层、动效

- 当前没有 `body.light` / 主题切换 / `expert-only` / `body.expert`（grep 验证）。
- 当前 tool-drawer 固定 right/top/bottom/width 390；原型 drawer4 右/上/下留 12/110/34、宽 368、圆角 14、sticky head。当前无 `modal-bg` 体系。
- 现有 toast 已实现；可补 `prefers-reduced-motion` 与过渡统一。
- **重要边界**：原型含 `kits`、`knowledge`、`candidates`、`packs` 等页面以及假示例数据/AI/渲染。这些不是纯视觉任务；没有对应 Host 合同/范围批准时，不新增可点击假入口。

## 4. 建议任务拆分与顺序

> 编号沿用现有 R4-UI；`20` 为“原型对齐/视觉系统”新序列。全部以真实数据为前提、无新增核心状态；每项结束必须保持现有 Node/Rust/OpenSpec 基线明显不下降。

### Phase 1 — 先统一骨架（P0，最大收益）

| ID | 任务 | 关键改动 | 验收 |
|---|---|---|---|
| **R4-UI-20a** | 壳层、尺寸 token 与响应式重排 | 锁定 100vh 的工作台壳；对齐 rail/brand/projectbar/statusbar 高度；三栏改到约 216/326（工作板 200/342）；统一 `--space-*`、字号、圆角、阴影；移除过时尺寸 | 1920×1277 / 1440×900 / 1366×768 下工作区内无页面级纵向滚动；顶栏不换行；1920 下左/右栏宽度与目标一致；切项目/切视图/焦点回归 |
| **R4-UI-20b** | 顶栏与按钮系统 | 四视图换 `mode-pills`；projectbar 分组为项目/模式/状态/动作；统一 iconbtn、有标签按钮、quiet、primary 尺寸；撤销/重做用图标按钮，ARIA 保留；窄屏隐藏文字而非挤压 | 一个可见项目名入口；四视图 active 由 pressed/aria 可读；1440/1100 顶栏不 wrap；按钮均有可访问名与 focus 环；原所有 action 登录/回归 |
| **R4-UI-20c** | 左栏信息架构 v2 | 左栏加 context tabs（建议：结构 / 资源；文案与实现根据真实数据定），拖出折叠按钮；把场景/图层树作为主内容，草稿 textarea 移入可折叠“草稿”块或 drawer；底部统一添加/删除 action，危险操作降低显眼度；避免复制字段 | 脚本分镜默认收起/展开状态仍按既有偏好；展开可见场景→层行、选中/只读/问题徽标；Tab 环闭合；折叠后 canvas 变宽；不写 Revision/不丢草稿 |

### Phase 2 — 中区与内容卡片（P1）

| ID | 任务 | 关键改动 | 验收 |
|---|---|---|---|
| **R4-UI-20d** | 舞台与预览状态 chrome | `.stage` 按容器高度约束（接近 980px 上限）；添加真实的 preview-status（loading/ready/unsupported/失败）与 stage overlay；状态只能来自真实数据，不可用假进度 | 无 fake；1366/1920 不溢出；阻塞/未渲染状态与已存在的 export 警告一致；真实 stage 截图/无障碍 text |
| **R4-UI-20e** | 分镜/脚本视觉卡片 | 引入 `r2-shot-grid` 风格 16:9 场景卡：编号/时长徽标/选中框/问题徽标/短旁白；保持真实 layer/text；把重复列表用途收敛到选中详情 | 每个 scene 来自真实 Composition；选择/排序/空态/长文本 ellipsis；现有脚本双栏的测试与焦点不变 |
| **R4-UI-20f** | Inspector 统一视觉语法 | 统一 kicker/section header/section-line、字段 label+helper、两列字段、主次按钮、危险区、advanced `<details>` 位置；保持 Host 影响/警告/预检/采用流程 | 四类 Inspector rail/aria 同构；关键按钮在 1920 无需滚动可见；键盘 Tab/Esc 回焦；不改变业务文案含义 |
| **R4-UI-20g** | 时间轴视觉对齐 | 固定 160–185px/chrome 与 34px collapse；track label 79px；类型语义色（audio/caption/overlay）；保留已实现的 ruler/playhead/比例 clip/drag；增加 head 工具状态 | 5s/10s clip 宽度与时长比例回归；折叠/展开不改数据；拖动/键盘/撤销回归；Rust 渲染语义不受影响 |

### Phase 3 — 公共页面与外围系统（P1/P2）

| ID | 任务 | 关键改动 | 验收 |
|---|---|---|---|
| **R4-UI-20h** | 首页/项目/素材卡片语言 | 首页 hero + 真实最近项目；项目缩略图槽（有真实画面才显示，否则类型占位）；素材类型色块/真实预览；任务/交付状态徽标与统计；筛选 toolbar 节奏 | 不增加假示例数据/假 prompt；空项目/0 素材/加载/失败均有分级；筛选/打开/归档/权限操作回归；1440 与 1920 网格列数合理 |
| **R4-UI-20i** | 设置与状态页密度 | 设置分组两列、settingrow、switch 视觉；任务/交付进度条与 statgrid；toast/statusbar/错误 helper 统一 | 不改变 AI/本地设置真实语义；禁用/保存/失败明确；读屏可读；截图尺标 |
| **R4-UI-20j** | 主题、专家模式与浮层系统 | `body.light` token；持久化 theme；普通/专家切换 + `expert-only` 技术字段；统一 modal/drawer sticky head 与窄屏覆盖；prefers-reduced-motion | 默认深色；刷新/切换只改 UI 偏好不写 Revision；浅色对比度检查；expert 隐藏/揭示真实 raw IDs 而不暴露秘密；键盘/焦点完好 |

### Phase 4 — 视觉回归门禁

- 建一个 `UI 视觉验收清单`（1920×1277、1440×900、1366×768、1100×800、950×768、680×900 六档；浅/深 + expert 2 态）。
- 每个改动至少补：DOM 结构断言（不丢 aria/focus key）、键盘 Tab/Esc 回归、真实 GUI 树确认；能运行截图对比时再加截图差异。
- 以“内容层级/间距/边界/滚动/按钮主次/响应式不溢出”为度量，不以“看起来像”一项代替功能保持不变。
- 真正需要新 Host 合同的控件（如新的目标编辑字段、真实缩略帧）单独列为 blocked，先不做假按钮。

## 5. 推荐执行顺序（可直接作为下一次迭代清单）

1. **R4-UI-20a → 20b → 20c（一个迭代）**：先把骨架、按钮、左栏从“表单风”改成原型级工作台。
2. **R4-UI-20d → 20e → 20f → 20g**：舞台/分镜/ Inspector / 时间轴，完成应用内视觉一致。
3. **R4-UI-20h → 20i**：公共页面卡片与密度，统一视觉语言。
4. **R4-UI-20j**：主题/专家/浮层；最后做，避免先加壳。

## 6. 风险与边界

- 原型是演示页，包含假数据、假 AI、假渲染和未在 Base/R4 范围内的页面。**不得把它们照搬成 UI 行为**；使用真实 Composition / Revision / Checks / Delivery / Job 数据，缺数据时走空态与“下一步”。
- 当前 Node 229、Rust 391/2 ignored、OpenSpec 8 是回归基线；涉及结构重排后必须重跑或至少保持这些测试通过。
- 当前没有自动截图对比基础设施；实施 20a 前应先拍 6 个尺寸的基线截图（人工/支持图片的模型或 DOM 测宽），否则“像原型”无法客观验收。
- 本报告是**分析与规划**，本轮不修改运行时 UI 代码、不改 OpenSpec 勾选、不把任何既有任务标完。

## 7. 视口基线与桌面/移动端适配建议（2026-12-23 补充）

### 7.1 先修正“6 档基线”的范围

当前 Tauri 窗口配置是默认 `1280×820`、`minWidth 960`、`minHeight 640`。因此上一轮建议里的 `950×768`、`680×900` **不能作为真实 Tauri 桌面窗口尺寸**；它们只能作为 Web/浏览器窄视口或 CSS 测量视口，不能用来宣称“真实桌面已验证”。

建议拆成两套矩阵：

**桌面 Tauri 必测 6 档**（全部 ≥ 当前最小窗口）：

| 档位 | 视口 | 用途 |
|---|---|---|
| D1 | `1920×1277` | 大屏/双栏检查，原型完整密度 |
| D2 | `1440×900` | 常见桌面大窗 |
| D3 | `1366×768` | 常见笔记本 |
| D4 | `1280×820` | 默认窗口 |
| D5 | `1100×800` | 紧凑桌面（目前仍应保持可用） |
| D6 | `960×640` | Tauri 最小窗口，必须不横向溢出、不出现三栏挤压 |

另做一次 Windows 缩放检查（125% / 150%，逻辑 CSS 像素可能约为 1092 / 853 宽）：目的是确认最小逻辑视口与系统缩放组合，不应把缩放截图伪装成独立尺寸。

**移动/窄屏 Web 必测 3 档 + 1 可选**（仅当明确要做移动端/窄 Web 时）：

- 平板：`768×1024`
- 手机主流：`390×844`
- 小屏手机：`360×800`
- 可选横屏：`844×390`（若移动端允许横屏编辑）

不要在每一台手机上各拍一张；用一个主流手机 + 一个小屏边界即可控制截图成本。若只做 Tauri 桌面，则手机档仅作为 CSS 回归/未来预留，不应宣称移动端已支持。

### 7.2 “切换按需选择”怎么定义

推荐把“切换”分为两层，避免让用户长期维护一个“移动端模式”开关：

1. **产品运行时自动适配**
   - 根据窗口/容器宽度自动切换布局；用 CSS 断点 + `container-type`，状态仍是同一 EditorContext/Revision。
   - 建议语义断点：
     - `≥1440`：完整三栏，宽画布；
     - `1100–1439`：紧凑三栏；
     - `960–1099`：紧凑桌面，动作按钮隐藏文字、保留 aria/tooltip；
     - `<960`（仅 Web/移动端目标）：rail 改底部导航或折叠菜单，左/右栏改全屏 sheet；不能继续压三栏；
     - `≤680`：单列，舞台/时间轴主要查看，复杂图层拖拽等重度编辑降级为“转到桌面端”。
2. **QA/验收工具的手动选择**
   - 只在开发/验收工具或截图脚本里切换 D1–D6 / M1–M3，用于对比同一状态。
   - 不在正式数据里持久化“设备模式”；最多可提供局部“紧凑视图”偏好，也必须与后端事实无关。

### 7.3 移动端范围建议

移动端不应试图把桌面四栏硬塞进 390px。建议先明确定位为：

- 可做：项目/分镜/检查的只读浏览、审阅意见、轻量文字修改、查看导出状态/警告。
- 不必在第一期做：三栏同时可见、精确拖拽时间轴、组件高级覆盖、命令 JSON。
- 若要求手机有完整编辑闭环，应另立任务与 ADR，明确输入方式、时间轴手势和安全区；不能仅靠 CSS 缩放宣称完成。

### 7.4 基线执行方式

- 截图应在**确定的 CSS 视口**下拍，而不是 Windows 外框随机大小；同时记录 `deviceScaleFactor`、主题、语言、项目/Revision。
- 每档至少拍：工作台（四视图）、项目页、素材页、交付/设置、一个错误或空状态。
- 先拍 `D1–D6` 的现状基线（6 档，桌面基线），移动端若纳入范围再加 M1–M3；没有基线前不启动 20a 的视觉验收。
- 验收不只比对截图：还要读窗口 accessibility tree，确认无横向溢出、关键操作可 Tab 到达、按钮可见、无被遮挡的主要操作。

## 8. 实施进度回执 — R4-UI-20a（2026-12-23）

已实施首版：
- `[src/app.mjs]`（`apps/workbench/src/app.mjs`）为工作台 root 加 `workbench-mode`；公共页保持 `shell`。
- `styles.css` 末尾追加大屏视口锁定规则：在 ≥901px 生效的 `--shell-header-h:50px`、`--shell-rail-w:66px`、`--shell-status-h:28px`、`--shell-projectbar-h:62px`、`--workspace-left-w:216px`、`--workspace-right-w:326px`。workbench 为 50/auto/1fr/28 四行，page-content 自身滚动；三栏 216/326，≤1450 为 180/300，≤1120 为 160/280（包含 left-collapsed / assistant-pinned 变体）。<900 旧移动路径保留未动。
- app 测试加 root class 断言：公共页 `shell`，工作台 `shell workbench-mode`。

真实窗口测量（当前 Windows 150% 缩放，UIA bounds 为物理像素）：
- 默认窗口，Document 1920×1230物理 = CSS 1280×820；brand 75=50、rail 99=66、status 42=28、左栏 270=180、右栏 450=300、中间余量约734 CSS。
- UIA `Transform.Resize` 到 Document 1629×1145物理 ≈ CSS 1086×763：左栏 240=160，命中 ≤1120 断点；状态栏仍 28。
- 到 Document 1440×960物理 = CSS 960×640 最小档：工作区仍贴底不溢出，左栏160；顶栏此时会换行（属于 R4-UI-20b，尚未处理）。
- 已恢复窗口至 1924×1277 bounds。

测试：Node 229 passed / 0 failed；Rust 391 passed / 2 ignored（未改 Rust）；OpenSpec strict 8 passed。构建：desktop 4m37s（仅 desktop，无 Rust 改动无需重编 app bins）、zip 26,134,916 bytes SHA-256 `a6608448e3eaaaefc2a9c43f01cff2911795c7cbe6d9740d34ccfa16a700eda0`，Host 36696 / desktop 46568。

**未完成 / 下一步**：R4-UI-20a 还需补 D1–D6 六档截图基线与自动几何断言（本轮用真实窗口与 UIA bounds，尚未做全六档截图）；R4-UI-20b 顶栏/按钮系统尚未开始；960 下顶栏换行需由 20b 收敛。

### R4-UI-20b 实施回执（2026-12-23）

已实施：
- `workbench-project-bar.mjs`：保留 `.view-tabs/.view-tab` 与 aria-pressed；四个工具 action（checks/candidates/export/assistant）及 left-toggle 增加 `data-icon`、`aria-label`、`title`。撤销/重做保留原图标按钮/aria/title 与键盘快捷键。
- `styles.css`：view-tabs 视觉改 prototype 圆角 mode-pills；desktop projectbar `nowrap`，projectcrumb 可收缩，actions 独立分组分隔；新增 CSS SVG mask 图标；≤1360 隐藏文字只留 32×32 图标按钮（aria-label 保留）。
- 测试：format-components 增 data-icon/aria-label 断言；Node 229 passed / 0 failed。

真实 UIA 验证（150% DPR）：
- 默认 CSS 1280×820：四个 view tab 仍为 Toggle、active/pressed 正确；六个 action 有可读 aria name，actions 物理 48–49px=32–33 CSS；最右 AI 助手 1946<文档右界 1970，未溢出。
- 缩至 CSS 960×640：顶栏保持单行（左栏顶 y254 与 1280 时相同，20a 曾为 314 的两行），最右 AI 助手右界 1466<文档右界 1490；四个模式按钮/六个动作仍可访问。
- 已恢复窗口。
- 未覆盖：>1360 的 icon+label 显示态因屏幕宽度受限未实际截图；完整六档截图基线仍待自动截图工具。

构建：desktop 5m11s，zip 26,135,597 bytes SHA-256 `3ed135cc573cb44cf4cc79a7780a86db6ec71179d0bbd6765a294432d53cad5b`；Host 35520 / desktop 55644。

### R4-UI-20c 实施回执（2026-12-23）

已实施：
- `workspace-ui-controller.mjs`：新增纯 UI `leftTab`（`structure` / `drafts`，切项目重置 structure）。
- `app.mjs`：向左栏传 `leftPaneOpen / leftTab / onChangeLeftTab / onCollapseLeftPane / onSelectLayer / checks`。
- `workbench-project-bar.mjs`：projectbar 的 toggle 只在左栏收起时渲染（作为“显示左栏”恢复入口）；展开时由左栏 header 的同一 `data-focus-key=left.toggle` 折叠按钮负责，避免重复焦点键。
- `workbench-left-pane.mjs`：header 增加 `结构` / `草稿` tablist 与折叠按钮；结构面板显示真实场景→当前场景的 layer 树（层类型、选中态、sceneIssueSummary 问题徽标、原添加/删除按钮）；草稿 textarea/保存/冲突/恢复提示移入草稿 tab。inactive 面板用 `is-inactive` + aria-hidden。
- CSS：left-pane 固定 header、tabs、树行、选中态、层行 ellipsis；无新业务状态。
- i18n：新增 leftPane.tabsLabel/structure/drafts/noLayers/layerRow。
- tests：左栏测试适配嵌套 DOM，新增 20c 树/tab/collapse 用例。Node **230 passed / 0 failed**。

真实 GUI 验证（protocol20）：
- 左栏 header：Tab「结构」selected=true，「草稿」selected=false；`收起左栏` button in left pane。
- 结构树显示 3 个场景，当前 scene 展开显示「文本 · layer-1797821152224-3」；其余场景保持折叠。
- 点击草稿 tab：草稿内容 textarea + 保存草稿 + 未采用草稿状态可见，结构树隐藏；切回结构正常。
- 通过 ExpandCollapse.Collapse 收起：左栏消失，projectbar 出现「显示左栏」；Expand 后 tabs/树恢复。
- 窗口未改变。

构建：desktop 5m03s；zip 26,137,890 bytes SHA-256 `7ca8de3500bd1cadf662e91e92f766bc0042f979f088b562ec815f8b326ddf6c`；Host 53644 / desktop 50148。

### R4-UI-20d 实施回执（2026-12-23）

已实施：
- `revision-controller.mjs`：新增 state = idle / loading / ready / failed；loading 时与成功/失败时 render。失败保持清空旧 revision。
- `app.mjs`：StageCanvas 传入 revisionState 与 unsupportedTrackCount（复用 countUnsupportedRenderTracks）。
- `stage-canvas.mjs`：previewtoolbar 增加 preview-status（状态点 + aria status + data-status），文案覆盖 approx/loading/failed/noScene/unsupportedTracks；loading/failed 显示 stage-overlay（role=status、aria-live=polite）；unsupportedTracks 显示非阻塞 stage-warning，保留 canvas 的点击选择。
- `styles.css`：stage 使用 container-type:size；canvas 以 `min(100%, (100cqh - 4px)*16/9, 980px)` 按可用空间缩放；新增 preview-status、stage-overlay、stage-warning 样式。
- i18n：中英新增预览状态与 overlay/warning 文案。
- tests：workspace-state 更新 loading render 次数（2）与 state；新增 stage 状态单测覆盖 loading/failed overlay、unsupported nonblocking warning、ready 正常。Node **231 passed / 0 failed**。

真实验证：
- CUA protocol20 Rev16：toolbar 显示「已采用版本 · 编辑近似预览」，同时保留 Canvas 预览 / Revision 16 / 1920×1080 · 工作版本。
- loading/failed 的实时状态没有人为制造（没有 Delay）；仅由单元测试覆盖。
- 现有 20a/20b/20c 的壳层/topbar/左栏功能未被 Node 测试覆盖回退。

构建：desktop 4m25s；zip 26,138,396 bytes SHA-256 `aed87e368c130b604ef441887118e66d2c20eb9eeb0148429c6f4cc95f079246`；Host 55512 / desktop 45856。

### R4-UI-20e 实施回执（2026-12-23）

已实施：
- `script-workspace.mjs`：新增 `renderShotPreview`，从真实 layer（颜色/尺寸/opacity/text/transform）和 canvasSpec 生成 16:9 数据缩略；空图层显示 emptyShot；卡片加入镜头编号、图层数/时长、scene id、真实口播摘要与 sceneIssueSummary 徽标。app 传入 canvasSpec。
- `styles.css`：`.script-layout` 改上方 shot grid、下方详情；`.script-index` auto-fit 16:9 卡片网格；`.script-nav.scene-shot` 预视 + body；修复 `align-items:start` 导致 flex column 子项不拉伸（首版仅175 CSS）。
- i18n：hint 文案改为“选择镜头卡片…”，新增 scriptWorkspace.emptyShot；列表文案均来自真实 Composition，无假数据。
- tests：旧结构断言改新嵌套；新增 shot preview 真实 layer 值断言（文本/颜色、rect 25%宽高、opacity、image label、空态）。Node **232 passed / 0 failed**。

真机验证（protocol20 Rev16）：
- 脚本分镜 3 张卡，物理 419×418 = CSS 279×279；按 279 CSS 宽 16:9 缩略图 + body。
- 3 列布局；镜头 1/2/3 的编号、图层数/时长（1 个图层·8.0秒 / 0 个图层·5.0秒 / 1 个图层·5.0秒）和真实口播文本可见。
- 点击镜头 2 后 card aria-pressed=true，下方详情更新；镜头文本与 scene id 均来自真实 Revision。

构建：desktop 5m08s；zip 26,139,198 bytes SHA-256 `99a37d3505a6e2a7e2999010a9a75f894d0f9493c943447df6176f633b0a253a`；Host 50500 / desktop 12152。

### R4-UI-20f 实施回执（2026-12-23）

已实施：
- `app.mjs`：右侧内容改为 `inspector-head`（kicker「当前编辑」、`panel.<view>` 标题、当前真实选区摘要）与 `.inspector-body`；brief/storyboard/animation/timeline 所有 inspector 调用改投 `inspector-body`，回调与组件参数不变。
- `styles.css`：rightpane flex column + header 固定 / body 独立滚动；统一 inspector section 间距和 border、summary 双列卡、field/helper/primary 节奏与文本区域；原 `inspector-section`、`inspector-danger`、clip fields 保留语义。
- `i18n.mjs`：新增 `inspector.kicker` 中英。
- `app.test`：view-switch 测试逐视图断言 inspector-head / inspector-body 存在并包含 Inspector 文案。Node **232 passed / 0 failed**。

真实 GUI（protocol20 Rev16 脚本分镜）：
- 右栏可见 `当前编辑` kicker、`镜头编辑` 标题，body 内 `镜头详情` 仍存在；
- 原有选择、镜头操作与输入均由 Node/app 测试覆盖，没有因包装重构而移出。

构建：desktop 4m48s；zip 26,139,758 bytes SHA-256 `90d88403bda985a6c80cbbe0104e6f3b59c01669719c3378dad4783323f6a66e`；Host 13916 / desktop 21028。

### R4-UI-20g 实施回执（2026-12-23）

已实施：
- `workspace-ui-controller.mjs`：`timelineCollapsed` UI 状态（默认 false，切项目重置）。
- `timeline.mjs`：head 增折叠按钮（展开/折叠文案、aria-expanded、aria-controls），timeline class `collapsed`；rows/clips 增 `data-track-kind` 和 `data-selected`，保留原 `.track-clip` class；原 ruler/playhead/比例 clip/drag/键盘逻辑未改。
- `styles.css`：timeline 185px/collapsed 34px 固定高；body 独立滚动；label 列 79px；scene/audio/caption/overlay 类型色；selected row 底色/描边。
- i18n：timeline.collapse/expand。
- tests：workspace-state 新增 timelineCollapsed 切换/重置；新增 timeline collapse aria/click 与 track-kind 属性测试；Node **233 passed / 0 failed**。

真机验证（protocol20 Rev16 时间轴）：
- `折叠时间轴` button expanded=true → ExpandCollapse.Collapse → `展开时间轴` expanded=false → Expand 恢复 `折叠时间轴`。
- 轨道 acceptance-audio、轨道属性、时间轴与轨道等文字仍存在；原有编辑内容未丢失。
- 类型色/选中高亮由 data-track-kind/data-selected 单测覆盖，未做像素截图对比。

构建：desktop 6m16s；zip 26,140,369 bytes SHA-256 `b9f047e11ae29153277065703d4b0848404c0721331240c1ca777e8625bebfb7`；Host 37048 / desktop 3736。

### R4-UI-20h 实施回执（2026-12-23）

已实施：
- home：前三段（kicker/title/lead）包入 `.home-hero`，hero 渐变卡片排版。
- home/projects：project-card 增加 data-card-initial（真实项目名首字），CSS ::before 渲染 16:9 首字封面，保持 fake DOM textContent 断言不变。
- asset-card：新增 assetVisualKind(media_type) 与 asset-visual 类型块 image/audio/video/caption/data（真实类型标签，不伪造素材）。
- jobs/delivery：新增共用 page-summary 真实计数摘要，行状态 span 加 job-state/delivery-status 语义 class；计数来自输入数据。
- CSS：home-hero、project cover、asset-visual、page-summary、状态色。
- tests：页面测试断言 hero/data-card-initial/summary 数值/asset-visual；新增 assetVisualKind 映射测试。Node **234 passed / 0 failed**。

真机（protocol20）：
- 首页 hero + 项目卡 R 首字封面可见；真实项目列表仍显示。
- 交付页摘要：全部1 / 已接受0 / 待审阅1 / 阻塞0，与真实报告一致。
- 任务页摘要：全部2 / 进行中0 / 已成功1 / 失败1，与真实 Job 一致。
- 素材当前0条，因此无真实素材卡可验；类型视觉由单测覆盖，未宣称真实素材已导入。
- 未造成既有查看/操作数据变化。

构建：desktop 6m02s；zip 26,142,354 bytes SHA-256 `d922760c98fdf65518b5e067ff5ea70fffd79cdd8448e094bfe7e1c316d02ebd`；Host 33096 / desktop 21092。

### R4-UI-20i 实施回执（2026-12-23）

已实施：
- `settings-page.mjs`：平铺 h2/p 改为 settings-grid 四张 settings-card（运行时、语言与隐私、本地恢复副本、AI 辅助）；语言 select、AI checkbox/url/model 输入、save 回调与文案不变。
- `styles.css`：两列 settings-grid、卡片壳体与间距、setting-switch 视觉、primary 保存按钮，≤900 单列。
- tests：设置测试改为 flattenNodes 并断言 4 cards / setting-switch / primary；Node **234 passed / 0 failed**。

真机（protocol20）：真实设置页显示运行时/界面语言/本地恢复副本/AI 辅助卡片；语言 ComboBox 与 启用本地 AI 端点 CheckBox 可访问、保存按钮可见；未启用 AI 状态仍明确。

构建：desktop 5m34s；zip 26,143,005 bytes SHA-256 `204c81450bc368388a352446d77bbe38d3b5be6045d6367c1395b80f3faf8646`；Host 23716 / desktop 50720。

### R4-UI-20j 实施回执（2026-12-23）

已实施：
- 新增 `ui-preferences.mjs`：localStorage key `autov.workbench.ui-preferences.v1` 保存 theme (dark/light) 与 expert (boolean)；损坏 JSON/非法值回退；storage 失败不抛出；不进入 Host/Revision。
- app：传入 theme/expert 给 header，render 设置 root data-theme/data-expert 与 body.light/body.expert。
- app-shell header：新增 `切换主题` 与 `切换专家模式` 按钮（title/aria-label/focus key；expert aria-pressed）。
- candidate advanced `<details>` 加 `expert-only`：普通模式隐藏，body.expert 显示。
- CSS：body.light 关键 token 与硬编码覆盖；header-prefs 紧凑样式；expert-only；tool-drawer sticky head；prefers-reduced-motion。
- tests：新增 ui-preferences 持久化/损坏/异常 storage 测试，app-shell toggle 测试，app root data-theme/expert 与点击切换断言。Node **237 passed / 0 failed**。

真机（protocol20）：
- 初始 header「深色」「切换专家模式 pressed=false」；点击主题和模式后变「浅色」、专家按钮 pressed=true；打开候选可见「高级：命令 JSON」。
- 仅重启 desktop 后仍浅色+专家（localStorage 持久化）；随后切回深色/普通模式。
- 未写 Revision/项目数据，UI 偏好独立。

构建：desktop 5m54s；zip 26,146,720 bytes SHA-256 `383f9904bf88e8cf00ece9e9a6274fa531b3f9cc06444d074f76fc0e087e7d2e`；Host 40892 / desktop 44196（desktop 已重启并恢复默认偏好）。

## 9. D1–D6 视口基线已捕获（2026-12-23）

已新增 `scripts/capture-ui-baseline.mjs`，通过 WebView2 localhost CDP `Emulation.setDeviceMetricsOverride` + `Page.captureScreenshot` 捕获确定性 CSS 视口，写 PNG + `manifest.json`（state、overflow、region bounds、SHA-256、sourceCommit）。脚本不写应用数据，末尾清除 emulation。

本轮基线：源 `83b82f4`，工作台·时间轴、dark、standard、Rev16。产物见 `reports/ui-baselines/2026-12-23-r4-workbench/` 与 [视口基线报告](../../../reports/S1-2026-12-23-v096-r4-ui-viewport-baseline.md)：D1 1920×1277、D2 1440×900、D3 1366×768、D4 1280×820、D5 1100×800、D6 960×640；六档均 `overflow.x/y=false`。

边界：这是**当前时间轴单视图**的基线，不是四视图/项目/素材/交付/设置全 screenshot matrix；`--preset mobile` (M1–M3) 已预留但未运行。D6 的 stage 仅 454×174 而 timeline 固定 185，虽无页面溢出，仍是后续移动/窄窗布局优化证据。

## 10. M1–M3 移动基线后补与横向溢出修复（2026-12-23）

先用现成 harness 跑 `--preset mobile` 发现：M1 仍三栏压缩；M2/M3 scrollWidth 552、stage40×24。根因是后置 `@media(max-width:1100px)` 覆盖旧 `max-width:900px` 单列。已在 CSS 末尾补最终移动覆盖（shell 自然流、横向可滚 rail、单列堆叠 center→left→right、侧栏取消内滚、header 可换行），只影响 ≤900。

修复后 M1–M3 `overflow.x=false`，stage 分别 760×237 / 382×206 / 352×206，timeline 185；纵向页面滚动为预期。基线与修复前后数据见 [视口基线报告](../../../reports/S1-2026-12-23-v096-r4-ui-viewport-baseline.md) 和 `reports/ui-baselines/2026-12-23-r4-workbench-mobile/`。这是可用的单列恢复，不是完整移动交互设计（无底部 tab、抽屉、手势）。

## 11. 桌面全状态截图矩阵完成（2026-12-23）

扩展 `scripts/capture-ui-baseline.mjs --states`（current/views/pages/all 或逗号 id），通过 CDP 自动切换 rail page 与 view tab，等待 aria-current / aria-pressed 后捕获。对 `e62a076` 的 10 个状态（6 公共页 + 工作台 4 视图）× D1–D6 = **60 张 PNG**，全部 0 overflow，dark / standard，工作台 Rev16。矩阵 manifest、逐张 hash、state 与 regions 在 `reports/ui-baselines/2026-12-23-r4-desktop-matrix/`；报告见 [桌面全状态矩阵](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-matrix.md)。

与旧 timeline 基线比较：5 档 PNG 字节级相同；D4 仅 34 像素微差（bbox 257,626–968,657），几何完全一致。未做 light/expert/drawer/错误等额外态，也未做主观逐图审查。

## 12. 补充状态截图：light / expert / drawer / focus / hover（2026-12-23）

`capture-ui-baseline.mjs --states variants` 新增 6 个补充状态，在 D1–D6 上各捕获一次 = **36 张 PNG**，全部 0 overflow。验证到 theme=light（light-timeline/light-home）、expert=true + tool=修改候选 + candidateAdvancedOpen/display=block（expert-candidate）、assistant=true（assistant-open）、focus key=theme.toggle（focus-theme）、hoveredProjectCard=true（hover-project）。随后自动恢复 dark/standard/timeline；`--states extended` 可同时跑主矩阵与变体。产物/细节见 [补充状态截图报告](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-variants.md) 与 `reports/ui-baselines/2026-12-23-r4-desktop-variants/`。错误/故障注入与其它 drawer/modal 仍未覆盖，未做逐图主观审查。

## 13. 其它 overlay 截图：checks / export / project menu（2026-12-23）

harness 增 `--states overlays`（3 状态）并纳入 `extended`。D1–D6 × 3 = **18 张 PNG**，全部 0 overflow：checks tool-drawer（aria-label 检查问题，6/6，真实 2 个问题 错误1/阻断1/提示1，含 delivery.review_pending / job.failed）、export tool-drawer（aria-label 导出，6/6）、project-menu（.menu-panel，6/6）。探测确认 Escape 关闭菜单；结束后恢复 dark/standard/timeline 无浮层。报告见 [浮层截图报告](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-overlays.md)。故障注入/错误态与逐图主观审查仍未覆盖。

## 14. 故障态截图：bridge 不可用 / 项目数据读取失败（2026-12-23）

新增 `scripts/capture-ui-fault-bridge.mjs`：通过 CDP document-start 注入 `window.__AUTOV_HOST__` Proxy bridge（所有调用 reject）、`window.__AUTOV_ACTOR__=local-user`，reload 后进入真实 `项目数据读取失败 + 重试` 状态（view=创作方案、theme=dark），不杀 Host、不写数据。D1–D6 = 6 PNG，全部 0 overflow；fault-evidence 记录 installed/errorText/hasRetry。finally removeScript+reload，恢复时间轴/dark/standard/1280×820。报告见 [故障态截图报告](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-faults.md)。只覆盖 bridge 失效 loadFailed，不含 CAS 冲突/保存失败等其它错误；未做逐图主观审查。

## 15. 导出准备失败截图（2026-12-23）

新增 `scripts/capture-ui-fault-export.mjs`：已加载工作台时间轴上，真实打开导出 drawer，包装 `__TAURI_INTERNALS__.callbacks.set` 并在这次 `export.prepare` 的 error callback 注册时立即以 Error 调用，使 Promise reject；导出 controller 进入 catch，出现 `feedback-toast` 文案“操作失败，请根据错误详情重试”。D1–D6 = 6 PNG（852,416 bytes），全部 0 overflow；fault-evidence 记录 invokedError=true/feedbackText/toastRole=status。finally reload 恢复时间轴/dark/standard/结构 tab/1280×820。报告 [导出失败截图报告](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-fault-export.md)。这是客户端注入的请求失败呈现，不是真实 CAS 冲突；未改草稿或 Revision。

## 16. 可访问性审计与修复（axe-core 4.10.2，2026-12-23）

通过 capture-ui-baseline 增 `--axe` / `--viewports`；D4 全 19 状态审计发现 18 状态/41 条 violations（heading-order12、landmark-unique10、color-contrast8、landmark-one-main8、aria-allowed-role3）。已修：公共页 role=main、左右 pane aria-label、structure/draft/menu/jobs/delivery heading aria-level、menu 子标题 aria-level3、tool drawer aside→div、dark timeline muted labels→sub/unbound opacity1、light --muted #566278 与 stage note。最终重建 c2cbf78e 后 D4 19 全 0 violations、M2 主 10 全 0；axe incomplete 仍 23/14 需人工复核；只审计 D4+M2。报告 [可访问性审计](../../../reports/S1-2026-12-23-v096-r4-ui-accessibility-audit.md)、原始 before/after axe json 在 reports/ui-audits/2026-12-23-r4-axe/。既有 screenshot baseline 为 a11y 前历史基线，待刷新。

## 17. a11y 后基线刷新（2026-12-23）

按 3b86d79 刷新 7 个截图集合共 135 张：D1–D6 6、M1–M3 3、主矩阵 60、variants 36、overlays 18、fault bridge 6、fault export 6。比较旧 manifest：87 张变化、48 张相同、0 缺失；fault bridge 6 张全同，其余各集合因对比度/ARIA 修复后重绘部分或全部更新。所有新 manifest sourceCommit=3b86d79；sourceDirty=true 仅因旧截图文件被重写。详见 [基线刷新报告](../../../reports/S1-2026-12-23-v096-r4-ui-baseline-refresh.md)。旧报告文字/哈希标记为历史，当前以 manifest 为准。构建仍 c2cbf78e，Host29304/desktop55588；Node237/Rust391/OpenSpec8。

## 18. axe incomplete 复核与 filter-bar role 修复（2026-12-23）

对 D4 19 状态 / M2 10 状态的 after axe.json 以完整 nodes/check data 复核：最初 incomplete 23/14；其中 aria-prohibited-attr 4 instances /5 nodes/视口（`.project-filters` div 带 aria-label 无 role）。已给 `createFilterBar` 加 `role="group"`并补测试，重建 `6fa92df7…`，复验 D4/M2 violations 仍 0，incomplete 降为 19/10（全部 color-contrast）：D4 nodess 182（gradient127/nontext33/short19/obscured3），M2 162（gradient134/nontext12/short10/obscured2/unable4）。其余属 axe 无法判定的 colors/gradients/icon glyphs，未改判为 pass；需渲染后人工像素 contrast 复核。报告 [incomplete复核](../../../reports/S1-2026-12-23-v096-r4-ui-accessibility-incomplete-review.md)。desktop build 6fa92df7、zip 26,147,662；Host36740/desktop976；Node237/Rust391/OpenSpec8。

## 19. 手动对比复核与 light-storyboard 补漏（2026-12-23）

对 axe incomplete 的 gradient/icon/short-text 做 CSS gradient-stop 对比核算。发现 body.light 下 `.scene-shot-thumb .shot-empty` 仍用 `--muted` #566278 在固定深色渐变上仅 2.42–2.79，已修 `body.light .scene-shot-thumb .shot-empty {color:#b0b9c9}`，实测 7.54–8.68（computed rgb(176,185,201)）。新增 light-storyboard / light-animation 变体（variants 6→8，48张，D1–D6 全 0 overflow），D4 8 variants axe 0 violations、各1 incomplete。报告 [手动对比复核](../../../reports/S1-2026-12-23-v096-r4-ui-accessibility-manual-contrast.md)。构建 bf51273d desktop5m25s zip26,147,656；Host43680/desktop36416；Node237/Rust391/OpenSpec8。其它 obscured/unable 与未逐一计算的 gradient 仍未判定。

## 20. M2 jobs 行布局修复与 obscured 点测（2026-12-23）

M2 `.delivery-row` 无移动断点，h3/多个 p 宽度0、detail按钮21×136 → axe unable4+obscured1。已在 `@media(max-width:700px)` 改单列、子项 grid-column1/justify-self:start、ID overflow-wrap anywhere。修复后 h3 180×19、计划190×17、terminal reason319×51、按钮99×35；M2 violations0、incomplete10、nodes162→157（jobs unable/obscured消失）。obscured点测 brief-description/code-field 均命中 TEXTAREA，未证实真实遮挡。报告 [手动对比](../../../reports/S1-2026-12-23-v096-r4-ui-accessibility-manual-contrast.md)。构建 3ca1e268 desktop5m33s zip26,147,474 Host51976/desktop43124；Node237/Rust391/OpenSpec8。

## 21. 移动端底部导航（2026-12-23）

在 ≤900px 最终移动覆盖中把 rail 改为 fixed bottom 7 等分 nav（icon+文字、active 顶部指示、safe-area），shell 增加 62px 底部 padding，toast 上移到 72px。M2 实测 position=fixed/display=grid/7列/7项、top787 bottom844、宽382高57、active工作台、shell padding-bottom62、scrollWidth382 no x overflow。重拍 M1–M3 current 基线（3张全变，rail 57px；scrollHeight 1728/1767/1787）；M1–M3×10 主状态 axe 全 violations0，incomplete 各10，M2 nodes157。报告 [移动端底部导航](../../../reports/S1-2026-12-23-v096-r4-ui-mobile-bottom-nav.md)。构建 bd8871d1 desktop5m11s zip26,147,693 Host35984/desktop47972；Node237/Rust391/OpenSpec8。移动抽屉/手势仍待继续。

## 22. 范围纠正：撤销未批准的移动端开发（2026-12-23）

用户明确指出移动端从未设计/批准。已按指示停止移动端开发：移除新增的 mobile-only CSS 块（≤900/700 单列、M2 jobs 行、底部导航）、移除 capture harness 的 mobile preset/M1–M3、删除移动基线/底部导航报告与 mobile bottomnav axe artifact；保留桌面 20a–20j、D1–D6 基线/矩阵/variants/overlays/faults、axe/light 修复。历史文档中 M1–M3 内容已加“范围纠正”横幅，仅作撤回前历史，不作为验收。详见 [范围纠正报告](../../../reports/S1-2026-12-23-v096-r4-ui-scope-correction.md)。移动端在未获用户设计/规格前不再推进。

## 23. 桌面短窗口优化 D6（2026-12-23，mobile 回退后）

D6 960×640 的 centerpane 497px 被 toolbar46/stage174/transport51/timeline185/note41 占满。加 `@media (min-width:901px) and (max-height:700px) { .mainpane > p {display:none} }`；D6 timeline stage 174→215、animation 359→400，D1–D5 与回退后捕获逐 hash 相同，全部0 overflow。重拍 current/matrix/variants/overlays/faults/fault-export 桌面基线（current same1 changed5; matrix 39/21; variants34/14; overlays4/14; faults6/0; fault-export2/4）。报告 [D6 桌面优化](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-d6-density.md)。构建 786e68de desktop4m55s zip26,147,358 Host19724/desktop48264；Node237/Rust391/OpenSpec8。移动端仍已撤销/不在范围。

## 24. 当前实现 vs R4 原型/指南/技术方案：下一轮差距分析（2026-12-23）

已形成新的桌面-only 差距分析与后续任务计划，见 [下一轮 UI 差距分析与计划](../../../reports/S1-2026-12-23-v096-r4-ui-next-gap-analysis-and-plan.md)。重点剩余：首页创建目标/导入入口（G1）、项目列表/卡片切换（G2）、左栏按视图上下文（G3）、modal/dialog 体系（G4）、任务进度可视化（G5）、candidate 预演卡片（G6）、真实预览/缩略图（G7，依赖 renderer）、a11y incomplete/键盘读屏验收（G8/G9）。原型 demo 的 kits/knowledge/packs/candidates 不在未获合同前新增。建议先做 R4-UI-24→25→26→27→28→质量门禁。

## 25. R4-UI-24 我的项目 列表/卡片切换（2026-12-23）

已实现 UI-only `viewMode`（grid|list，默认 grid）与 accessible toggle（role=group、aria-pressed、focus key）。同一 project card 数据切 `.project-grid`/`.project-list`，搜索/状态/草稿筛选与操作不变；跨页面保持 UI 状态，未写 Host。D4 真机 11 项目 grid↔list 切换、aria、导航返回保持、无 overflow；D6 list 11 项无 x/y overflow；D4 list axe 0 violations。构建 b6b67e73 desktop4m13s zip26,148,191 Host38328/desktop41036；Node238/Rust391/OpenSpec8。注意：验证时 Host head 已为 Revision21（17:12 的 5 次 workbench-adopt；早于本轮），全桌面基线已按 Rev21 重拍。报告 [R4-UI-24](../../../reports/S1-2026-12-23-v096-r4-ui-24-projects-view-toggle.md)。下一项 R4-UI-25 任务进度条。

## 26. R4-UI-25 任务中心真实进度条（2026-12-23）

任务行 `.job-progress` 内加原生 `<progress class=job-progress-bar>`：max/value=total/completed_nodes，indeterminate/无有效 total 不设 value；aria-label/aria-valuetext、data-state、data-progress；job-row 三列固定1.3/1/1防长 terminal_reason 挤窄。真机2 job：failed 0/2、succeeded2/2；D4 bar274×5、D6 240×5；无 overflow；D4 axe violations0/incomplete1。Node239；构建5e864dd9 desktop5m24s zip26,149,018 Host39888/desktop46960；matrix 60→19变（jobs6实质+13微漂移，state不变）。报告 [R4-UI-25](../../../reports/S1-2026-12-23-v096-r4-ui-25-jobs-progress.md)。下一项 R4-UI-26 首页创建目标/导入入口。

## 27. R4-UI-26 首页创建目标/导入入口（2026-12-23）

首页新增 `.home-entry-grid`（≥901桌面）：左卡复用真实 newProjectForm 并改为“创建目标/目标名称/创建目标”等；新建后既有 switchProject 自动进入 brief（新增断言）。右卡“导入资料与素材”明示“暂未开放/Host 导入通道未接入”，唯一动作“查看素材库”真实跳转 materials（flush→setActivePage→loadLibrary），无伪导入。真机 D4：grid1146×140、列793.8/340.2，导入卡仅1个真实按钮；D6 grid838×140无overflow；D4首页axe violations0/incomplete1(21node)；variants48 axe 0/0。Node240；构建85731d63 desktop3m12s zip26,150,853 Host35048/desktop23924；matrix13变(variants21)中 home为实质变化，非home抽样maxdiff≤4。报告 [R4-UI-26](../../../reports/S1-2026-12-23-v096-r4-ui-26-home-entry.md)。下一项 R4-UI-27 左栏按视图上下文。

## 28. R4-UI-27 左栏按视图上下文 v1（2026-12-23）

左栏主 tab id 仍 structure（focus/状态不变），文案随 view：brief资料/storyboard镜头/animation结构/timeline轨道；标题：项目资料/镜头导航/场景列表/轨道导航。brief显示真实goal与projectAssets（目标R4时间轴时点验收、可用素材空态）；timeline显示主场景轨3镜头+1轨道1片段；storyboard默认收起(leftExists=false)后打开镜头导航3 scene rows；animation保留结构树+summary(场景3/图层2/可用素材0)。新增view/tracks/assets props，app传context.view/composition.tracks/projectAssets；i18n/样式/测试；Node241；构建d4746df1 desktop3m10s zip26,151,931 Host53172/desktop28152。全桌面6集合重拍且overflow全false；all60 axe0 violations/60 incomplete rules/514 nodes；variants48 0/48/441；新增left-context元素无incomplete命中。更正UI26误写variants0/0为0violations/48rules/441nodes。报告 [R4-UI-27](../../../reports/S1-2026-12-23-v096-r4-ui-27-left-context.md)。下一项 R4-UI-28 Candidate 预演卡片。

## 29. R4-UI-28 Candidate 修改预演卡片（2026-12-23）

创建 preview-summary.mjs：用 previewCommands+当前composition推导18类command的labelKey/target/before/after，未知命令 before=— after=截断JSON；candidate-controller暴露previewCommands；candidate-panel新增统一candidate-preview-card（待采用修改/尚未采用、基于rev-21、真实targets、原值→候选值、影响计数、warnings/missing、pendingNote）、adopt/cancel/稍后查看；app传previewCommands/composition/onLater=closeActiveToolPanel（关闭不丢preview并回焦tool.candidate）；expert-only高级JSON保持。真机storyboard文本层：新文本→R4 UI28 预演文本，目标scene/layer，影响1对象/1场景/0警告，稍后查看关闭重开仍保留，Revision仍21，D4/D6无overflow，axe0 violations/1 incomplete。Node243；构建8913abda desktop4m29s zip26,154,862 Host39216/desktop52220。另修复UI27基线污染：验证时storyboard左栏展开态被带入旧重拍；重启后重拍matrix/variants，storyboard6档leftPane全null。报告 [R4-UI-28](../../../reports/S1-2026-12-23-v096-r4-ui-28-candidate-preview.md)。下一项 R4-UI-29 modal/dialog 统一层。

## 30. R4-UI-29 Modal/dialog 统一层（2026-12-23）

新增 components/modal.mjs renderConfirmDialog（backdrop/role=dialog/aria-modal/labelledby/describedby/modal.cancel+confirm）。唯一真实接入：animation 左栏“删除选中场景”→ 先确认 modal、确认后才调用已有 previewRemoveScene，预览/采用语义不变；打开时背景header/rail/projectbar/editorbody/statusbar inert+aria-hidden，取消/Esc/backdrop回焦scene.remove，Esc优先于候选tool drawer（Esc1关modal保留drawer/焦点scene.remove；Esc2关drawer焦点tool.candidate）。D4真机title移除这个镜头？/message含scene id/buttons保留镜头+继续生成候选；Node244；构建d4d140b6 desktop5m23s zip26,156,939 Host10660/desktop47752；D4/D6 modal无overflow，axe0 violations/1 incomplete；无modal基线state diff0（all60:52same8hash drift；variants48:38same10drift）。报告 [R4-UI-29](../../../reports/S1-2026-12-23-v096-r4-ui-29-confirm-modal.md)。下一项 R4-UI-30 axe incomplete 收敛。

## 31. R4-UI-30 axe incomplete 收敛（2026-12-23）

真实发现：选中图层 `.layer-tree-kind`（--muted #8993a5 on #2a2e3c）4.36<4.5 → 改 color:var(--sub)，同背景6.84，全量violations回到0。另给brand `.mark` 与project-back/undo/redo装饰字形加aria-hidden（可访问名仍h1/aria-label；axe可见文字仍incomplete，不计reduction）。最终：all60 0violations/60incomplete rules/526nodes（gradient400,short60,icon48,obscured18）；D4 0/10/78；variants48 0/48/453。obscured较UI27+12因文本层选区呈现2个额外storyboard textarea×6viewport；5点elementFromPoint均命中自身。手算主要gradient token最差比值均达AA但未宣称WCAG通过。Node244；构建0910f2cf desktop6m18s zip26,157,153 Host46824/desktop19788；matrix/variants基线重拍。报告 [R4-UI-30](../../../reports/S1-2026-12-23-v096-r4-ui-30-axe-incomplete.md)。下一项 R4-UI-31 键盘/读屏专项。

## 32. R4-UI-31 键盘 / 读屏（AX 树）专项（2026-12-23）

新增 scripts/audit-keyboard-a11y.mjs：真实 CDP Tab 循环（D4 全部10状态×dark/light + D6四视图×dark/light =28）+ Chromium Accessibility.getFullAXTree。结果：focusable906=Tab停靠点906/unreached0、focusVisibleMissing0、outlineMissing0；AX节点5866、交互节点934、空名称0；28/28具有banner/navigation/main/contentinfo。未发现新问题，无运行时源码变更；沿用UI30 build0910f2cf Host46824/desktop19788。边界：非真实Narrator语音读屏；高对比/放大镜/屏幕键盘未覆盖。报告 [R4-UI-31](../../../reports/S1-2026-12-23-v096-r4-ui-31-keyboard-a11y.md)。下一项 R4-UI-32 视觉 diff 门禁。

## 33. R4-UI-32 视觉 diff 门禁（2026-12-23）

新增scripts/check-ui-baseline-diff.py（阈值noiseChannel4/maxSignificantPixels24；状态/缺失/多余/尺寸变化均fail；allowlist需reason；JSON+MD summary exitcode）及check-ui-visual-diff.ps1一键捕获6组144张并比较。capture-ui-baseline截图前将所有scrollTop/scrollLeft与window归零（消除Tab/内部滚动引起1px假差异）。滚动规范化前曾发现D1 projects底部1px行/D6 checks-open 37px max8两项，规范滚动并同状态重拍后消失（非产品回归）。最终gate passed：144=119 same+25 minor noise（sig0 maxdelta≤4）+0 regression/missing/extra/stateMismatch；selftest delta5 pixel pass、5x5 block fail、allowlist pass。6组baseline全部重拍。Node244/OpenSpec8，无运行时改，build0910f2cf Host46824/desktop19788。报告 [R4-UI-32](../../../reports/S1-2026-12-23-v096-r4-ui-32-visual-diff.md)。

## 34. R4-UI-33 空/错/加载态统一（2026-12-23）

新增 components/state-panel.mjs renderStatePanel（section状态卡+h2+hint+可选真实action；loading role=status aria-busy，error role=alert，empty/info role=status；marker脉冲/reduced-motion）。home(0项目)、projects(搜索筛选空)、materials(loading/idle、failed修正原误用empty、empty、chooseProject)、jobs(同)、delivery(scope all/project loading/failed/empty/chooseProject) 和app workspace loading/hostMissing/loadFailed改用统一panel；app接materials assetsController.loadLibrary/jobs jobsController.load/delivery scope-aware loadAll|loadCurrent真实retry。Node246。真机D4 materials 0素材empty(role=status)、projects搜索无匹配empty、jobs Tauri回调故障注入error(role=alert/重试按钮jobs.retry)后点击重试恢复2 job。axe all60 0violations/60rules/514nodes，variants48 0/48/441；无新violations。UI33 gate(重拍当前clip selection基线) 144=102same+42noise+0reg passed。报告 [R4-UI-33](../../../reports/S1-2026-12-23-v096-r4-ui-33-state-panels.md)；build cc464b3c desktop4m14s zip26,160,397 Host2600/desktop27972。

## 35. R4-UI-34 真实缩略 / 预览接入（部分：资产缩略图，2026-12-23）

**资产真实缩略图已接**：assets-controller 在搜索成功后对 image/video asset 调现有 getAsset，读取真实 representations 中 representation_kind=thumbnail 的 content_hash，缓存 thumbnails map（token 失效保护/reset清空/单资产失败不影响library）。asset-card/renderMaterialsPage/app 接 thumbnail + mediaUrl，有真实 hash 时渲染 `<img class=asset-thumbnail loading=lazy decoding=async alt>` 并移除视觉区aria-hidden；无缩略/无mediaUrl保持原类型色块fallback。i18n+CSS；Node248。视觉gate 144=95same+49noise+0reg；axe all60 0/60/514、variants48 0/48/441。构建5m06s zip26,162,158 SHA b8b5767d… Host25348/desktop7952。

**未完成（blocked）**：真实 renderer 场景帧/视频预览无 Host preview/frame 合同（CLI只有完整render，且有轨道支持边界）；项目卡/场景卡仍保留诚实占位。demo workspace assets=0/representations=0，无法live看到`<img>`；`<img>`路径只有Node单测，不算整项验收。报告 [R4-UI-34 部分回执](../../../reports/S1-2026-12-23-v096-r4-ui-34-asset-thumbnails.md)。
