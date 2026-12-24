# V0.9.6 工作台 UI/UE 优化 · Phase C 实施报告（浮层与次级页面）

日期：2026-12-24
范围：`apps/workbench` 前端（无依赖 ESM）— `src/components/checks-inspector.mjs`、`candidate-panel.mjs`、`assistant-drawer.mjs`、`project-menu.mjs`、`workbench-project-bar.mjs`、`app-shell.mjs`、`page-header.mjs`（新增）、`asset-card.mjs`、`src/candidate-controller.mjs`、`src/pages/jobs-page.mjs`、`projects-page.mjs`、`home-page.mjs`、`materials-page.mjs`、`delivery-page.mjs`、`settings-page.mjs`、`src/i18n.mjs`、`styles.css` 与对应 Node 测试
依据：用户确认「按 Phase A → B → C → D 顺序开始执行」「原型里的『场景套件 / 知识记忆 / 能力』页面本次默认不纳入」；方案来源 [工作台 UI/UE 差距分析与优化方案](S1-2026-12-24-v096-workbench-ui-ue-gap-plan.md) §8 Phase C。

> 本报告覆盖 **C1a 检查抽屉、C1b 候选面板、C1c AI 助手抽屉与项目菜单、C2 任务中心、C3 我的项目/首页/素材库/交付/设置、C 验证与报告**（均已完成并通过验证）。原型「场景套件 / 知识记忆 / 能力」页面按约定不纳入。

## 1. 结论

- **C1a 检查抽屉（完成）**：`checks-inspector.mjs` 改为「工具条（状态 Badge `role=status` + 唯一主按钮『检查当前版本』）→ 汇总（按严重度计数 Badge + 草稿预检计数）→ 按严重度分组的问题卡」。每条问题卡：本地化规则名（未知规则回退原规则名）+ 规则 ID 小字副标签 + 草稿 `badge-info` 标签 + 人读目标（`project / scene / layer / asset` 等，镜头与图层用 `sceneDisplayTitle` / `layerDisplayLabel`）+ 建议 + 缺失证据/证据计数 Badge + 次操作「定位」「复查此项」；原始证据列表收进 `details.checks-tech`「技术详情」折叠。空态为「当前版本未发现问题」。
- **C1b 候选面板（完成）**：`candidate-panel.mjs` 改为结构化预览——「待采用修改」卡（`badge-warn` 尚未采用，基础版本 + 人读目标）→ 变更分组（目标人读化：镜头/图层/主场景轨片段/实例/脚本段/放置等；逐项前后值 diff 以「之前 → 之后」呈现；无字段细节时给出说明）→ 影响提示 / 警告列表 / 缺失需求列表 → 待采用说明 → 操作区（次操作「放弃」+ 主操作采用）→ 状态 Badge `role=status` 与失败技术详情折叠（`candidate-error-tech`）。控制器传递人读上下文（镜头/轨道/放置）。
- **C1c AI 助手抽屉与项目菜单（完成）**：
  - `assistant-drawer.mjs`：标题「AI 助手」+ 模型配置 Badge（已配置 ok / 未配置 neutral）+ 固定（pinned）与关闭；上下文行显示当前选中对象；消息流 `role=log`（不可用说明 / 范围与本机就绪说明 / 生成中 / 空回复 / 失败 / 建议结果）；结果卡带快捷动作（采用/忽略，采用为主按钮）；快捷动作 chips；输入区 textarea + 提示 + 次操作/主操作（有结果时为「重新生成」次按钮）；未配置模型时提供手动入口「打开选中文本预演」；未配置时提示需先在设置中启用本机 OpenAI 兼容端点，不伪造对话结果。
  - `project-menu.mjs`：标题「保存与版本」+ 关闭；保存状态区（版本 Badge + 草稿 Badge）；命名版本（保存时间 `保存于 …` + 版本号 + 恢复为副本按钮 + 空态）；保存命名版本（输入 + 主按钮「保存命名版本」）；交付汇总（状态 Badge + 目标标题 + 简短交付 ID，加载/不可用状态）；备份区（说明 + 创建备份次按钮 + `details`「备份 JSON 与恢复」折叠 textarea 与恢复按钮）。
  - `workbench-project-bar.mjs` / `app-shell.mjs`：项目栏三段布局、保存状态 Badge `role=status`、导出唯一主按钮、`left-toggle` 纯图标、`rail-item-*` 与 header 分组（Phase A 已建立，C1c 同步项目菜单触发器的 `aria-label` 与焦点键）。
- **C2 任务中心（完成）**：`jobs-page.mjs` 重写——共享页面头（标题「任务中心」+ 副标题 + 当前项目名）→ 工具栏（状态筛选 all/active/succeeded/failed/cancelled + 有筛选时「清除筛选」）→ 三张统计卡（进行中 / 已完成 / 失败·取消，`page-summary.jobs-stats`）→ 任务列表（`article.delivery-row.job-row[data-state]`）：人读标题 `jobDisplayTitle`（项目名 · 任务类型，如「HBM 与 GPU 协同原理 · 生产任务」）+ 状态 Badge（`jobStateLabel` + tone 映射 neutral/info/ok/warn/danger）+ 进度条（保留 `progress[data-state][data-progress]`、`aria-valuetext`、`aria-valuemax` 语义）+ 阶段行（有 `progress.phase` 时）+ 失败摘要（`errorDisplay(job.terminal_reason)` 本地化，例：「当前渲染器尚不支持叠加、字幕或未静音的音轨」）+ 操作区（取消任务 / 显示详情·收起详情，保留 `focusKey`）+ 技术详情折叠（任务 ID、计划 ID、原始原因）。已取消/成功/失败/取消中不显示取消按钮。
- **C3 我的项目 / 首页 / 素材库 / 交付 / 设置（完成）**：新增共享 `components/page-header.mjs`（`renderPageHeader`：`h1` + 副标题 + 当前项目名 + 右侧动作区）与 `styles.css` 共享类 `.page-head / .page-toolbar / .page-hint / .page-result-count`，五个次级页面统一头部、工具栏同行布局与紧凑断点。
  - **我的项目**：页面头 + 新建项目表单 + 工具栏（状态筛选全部/进行中/已归档/回收站/有草稿 + 结果数 + 搜索框 + 卡片/列表视图切换）→ 项目卡（`data-card-initial` 渐变首字母封面、标题、状态 Badge 进行中/已归档/回收站、目标、更新时间、草稿数、唯一主按钮「继续编辑」、`•••` 更多菜单 `details.project-more` 收纳改名/复制/归档·撤回/移入回收站）；改名进入卡片内联表单（保存/取消）；列表视图用紧凑行。
  - **首页**：hero 内嵌新建项目表单（`.home-hero-create`）；移除「导入素材（暂未开放）」占位卡，改为两张真实入口卡「素材库」「我的项目」；最近项目卡保留；移除底部与入口卡重复的「查看全部项目」按钮。
  - **素材库**：页面头（含当前项目名）+ 导入提示 + 工具栏（可用性筛选 + 作用域筛选 + 清除筛选 + 搜索框 + 清除搜索）→ 结果数 → 素材卡（缩略图/类型占位、文件名、类型与体积人读元信息、可用性 Badge、作用域 Badge、所有者、用途 `select`、附加入口/解除绑定、显示/隐藏详情、`details.checks-tech` 技术详情折叠 `asset_id` 与版本短哈希）。
  - **交付历史**：页面头右侧作用域切换按钮（全部项目 / 当前项目）+ 筛选工具栏 → 4 张统计卡（全部 / 已接受 / 待审阅 / 受阻）→ 交付行（目标标题为主、可选项目名、Revision、状态 Badge 已接受/待审阅/受阻、`details.checks-tech` 技术详情折叠交付编号 + 查看详情区）。
  - **设置**：页面头 + 运行时 / 界面语言 / 本地恢复副本 / AI 辅助四张卡；AI 卡字段改为 `label.settings-field`（`span` 标签 + `input.field`），保留原 `aria-label` 与焦点键；修复 `.field` 原语 `min-height:96px` 导致设置页单行输入框过高的问题。
- 验证读数：Node 测试 **274/274 通过**；axe-core 4.10.2 **23 个状态 0 violations**（incomplete 恒 1 项 `color-contrast`）；键盘与无障碍树扫描 **12 个状态**全部可聚焦元素 Tab 可达（unreached 0）、outline 缺失 0、可交互匿名控件 0；**23 张截图**（1440×900 / 1280×820 / 960×640、深/浅色、4 类浮层、5 个次级页面、2 种项目视图）全部 `docOverflowX: false`、`overflowNodes: []`，除 `overlay-checks*` 一处正则误报（夹具规则 ID `scene-empty-layers` 被 `/scene-[A-Za-z0-9]/` 命中，非真实场景 ID 上屏）外 `rawIds: []`。

## 2. 变更清单

### 2.1 C1 浮层（C1a 检查抽屉 / C1b 候选面板 / C1c AI 助手与项目菜单）

- `apps/workbench/src/components/checks-inspector.mjs`：本地化映射 `checks.rule.*` / `checks.target*` / `checks.targetSceneLayer`；问题卡结构改为 `issue-card-head`（`strong.issue-rule` + `span.issue-rule-id` + 草稿 Badge）→ `p.issue-target` → 建议 → `issue-tags`（缺失证据 warn、证据计数 neutral）→ `issue-actions`（定位 / 复查此项）→ `details.checks-tech.issue-tech`（`summary` 技术详情 + 证据列表）；顶部 `checks-toolbar`（状态 Badge `role=status` + 刷新主按钮）、`checks-summary`（严重度计数 Badge + 草稿预检计数）、按严重度分组的 `checks-group`（分组头 + 计数 + 严重度 Badge）。
- `apps/workbench/src/components/candidate-panel.mjs`：目标解析 `describeTarget` / `describeChange`（镜头标题、图层标签、轨道片段、放置、实例、脚本段等）；`candidate-preview-card`（`h3` aria-level 3 + `badge-warn` 尚未采用 + 基础版本/目标 + 变更分组 + 影响 + 警告/缺失列表 + 待采用说明）；`candidate-preview-actions`；状态 `candidate-status`（Badge `role=status` + `details.checks-tech.candidate-error-tech` 错误技术详情）。
- `apps/workbench/src/candidate-controller.mjs`：预览请求携带人读上下文（镜头、轨道、放置、素材名），避免面板回退显示机器 ID。
- `apps/workbench/src/components/assistant-drawer.mjs`：`role=complementary` + `aria-label`；头部标题 + 模型配置 Badge + 固定/关闭；`assistant-body`（上下文行、`role=log` 消息区、结果动作、快捷动作 chips、composer textarea + 主/次按钮 + 提示、手动预演入口）。
- `apps/workbench/src/components/project-menu.mjs`：`section.menu-panel`（`h3` aria-level 2 标题 + 关闭）→ 保存状态（版本 Badge + 草稿 Badge）→ 命名版本（`menu-version-card`：名称 + `保存于 …` 时间 + 版本号 + 恢复为副本）→ 保存命名版本（输入 + 主按钮）→ 交付汇总（状态 Badge + 标题 + 简短 ID）→ 备份区（说明 + 创建备份 + `details.menu-backup-details` 折叠 JSON 与恢复）。
- `apps/workbench/src/components/workbench-project-bar.mjs`、`app-shell.mjs`：同步触发器语义与焦点键（`project.menu`、`assistant.open`、`tool.*`）。

### 2.2 C2 任务中心

- `apps/workbench/src/pages/jobs-page.mjs`（重写）：新增 `STATE_TONES`/`stateTone`、`CANCEL_HIDDEN_STATES`、`failureSummary`；人读标题 `jobDisplayTitle`、状态 `jobStateLabel`、错误 `errorDisplay`（`presentation.mjs`）；结构见 §1；筛选值域不变（`all / active / succeeded / failed / cancelled`），`active` 仍覆盖 `queued / running / verifying / input_required / reconciling / retry_wait / cancelling`。
- `apps/workbench/src/components/page-header.mjs`（新增）：`renderPageHeader({document, copy, titleKey, subtitleKey, project, actions})`。
- `apps/workbench/src/i18n.mjs`（中英同步，C2）：新增 `jobs.summary.active`、`jobs.summary.succeeded`、`jobs.summary.failedCancelled`、`jobs.failedSummary`（「失败原因：{message}」）、`jobs.failedNoReason`、`jobs.techDetails`、`jobs.techJob`、`jobs.plan`、`jobs.rawReason`。

### 2.3 C3 我的项目 / 首页 / 素材库 / 交付 / 设置

- `apps/workbench/src/pages/projects-page.mjs`（重写）：`PROJECT_STATE_TONES`；页面头 + 工具栏 + 结果数 + 卡片/列表视图；项目卡（封面 `data-card-initial`、标题、状态 Badge、目标、更新时间、草稿数、继续编辑主按钮、`details.project-more` 更多菜单、内联改名表单）；列表视图 `project-list`；空态/状态消息沿用原 `actionState`。
- `apps/workbench/src/pages/home-page.mjs`：hero 内 `.home-hero-create` 包裹新建项目表单；`.home-entry-grid` 改为「素材库」「我的项目」两张入口卡；移除导入占位卡与底部重复的查看全部项目按钮。
- `apps/workbench/src/pages/materials-page.mjs`：页面头（含当前项目名）+ `.page-hint` 导入提示 + 工具栏（可用性/作用域筛选 + 搜索 + 清除）+ 结果数 + `asset-grid`。
- `apps/workbench/src/components/asset-card.mjs`：视觉区（缩略图或类型占位）+ `h3.asset-name`（`aria-level="2"`）+ 人读元信息 + 可用性/作用域 Badge + 所有者 + 用途 select + 加入/解除按钮 + 显示详情 + `details.checks-tech.asset-tech`（`asset_id` 与版本短哈希）；`asset_id` 不再上屏主信息区。
- `apps/workbench/src/pages/delivery-page.mjs`（重写）：`DELIVERY_TONES`；页面头 + `actions` 中的作用域切换按钮；筛选工具栏；4 张统计卡；`renderRow`（目标标题、可选项目名、Revision、状态 Badge、`details.checks-tech.delivery-tech` 折叠交付编号 + 详情）；不再直接 import `rawIdShort`。
- `apps/workbench/src/pages/settings-page.mjs`：页面头；AI 卡字段改 `label.settings-field`（`span.settings-field-label` + `input.field`），保留 `aria-label` 与焦点键；其余卡片与开关不变。
- `apps/workbench/src/i18n.mjs`（中英同步，C3）：新增 `home.materialsNote`、`home.projectsNote`、`projects.subtitle`、`projects.more`、`materials.importHint`、`materials.techDetails`、`delivery.untitled`、`delivery.techDetails`、`delivery.acceptanceId`；更新 `materials.subtitle`；删除 `home.importTitle`、`home.importNote`、`home.importBadge`。
- `apps/workbench/styles.css`：
  - 共享：`.page-head / .page-head-text / .page-head-actions / .page-hint / .page-toolbar / .page-toolbar-group / .page-toolbar-controls / .page-result-count / .project-search / .project-view-toggle`；`≤900px` 工具栏控件折行；`body.light` 追加 `.job-progress-bar` 背景与 indeterminate 渐变、`.job-failure-summary`、`.home-hero-create`。
  - projects：`.project-grid / .project-card / [data-card-initial]::before / .project-meta / .project-drafts / .project-resume / .project-rename-form / .project-more / .project-more-toggle / .project-more-menu / button.project-card / .project-list .project-card*`。
  - home：`.home-hero-create`（及内嵌新建表单覆盖）、`.home-entry-grid`（2 等列）、`.home-entry-card`。
  - materials/assets：`.asset-grid / .asset-card / .asset-visual / .asset-meta / .asset-availability / .asset-scope / .asset-purpose / .asset-action / .asset-detail / .asset-tech`。
  - delivery & jobs：`.delivery-table / .delivery-row`（flex 列）`.delivery-row h3 / .delivery-project / .delivery-meta / .delivery-detail / .delivery-tech`；job 行 `.job-row-head / .job-title / .job-state-badge`（tone 颜色）`.job-progress / .job-phase / .job-progress-bar / .job-failure-summary / .job-row-actions / .job-tech / .job-result-meta`；`.page-summary.jobs-stats`；移除旧 `.delivery-status.status-*` 与 `.job-state.status-*`。
  - settings：`.settings-grid` 间距、`.settings-card h2`、`.settings-field / .settings-field-label / .settings-field .field / .settings-field input.field`（覆盖 `.field` 原语 `min-height:96px`）。
  - 可访问性：`.left-pane-panel:focus-visible` 焦点环（配合结构面板 `tabindex="0"`）。
- 测试同步更新：`tests/format-components.test.mjs`（jobs 行结构/统计/技术详情、新增「人读标题与本地化失败摘要」用例、home 入口卡、projects 更多菜单与视图切换、delivery 清除筛选；`flattenNodes` 单节点语义修正）。

### 2.4 验证产物（`reports/evidence/ui-gap-2026-12-24/phase-c/`）

- 截图（23 张）：`home-1440x900`、`home-light-1440x900`、`projects-1440x900`、`projects-light-1440x900`、`projects-list-1440x900`、`jobs-1440x900`、`jobs-light-1440x900`、`jobs-1280x820`、`jobs-960x640`、`materials-1440x900`、`materials-light-1440x900`、`materials-960x640`、`delivery-1440x900`、`delivery-light-1440x900`、`settings-1440x900`、`settings-light-1440x900`、`overlay-checks-1440x900`、`overlay-checks-light-1440x900`、`overlay-candidate-1440x900`、`overlay-assistant-1440x900`、`overlay-assistant-light-1440x900`、`overlay-project-menu-1440x900`、`overlay-project-menu-light-1440x900`。
- 读数：`report.json`（每状态 `theme / page / heading / projectbar / pageHead / stats / toolbar / drawer / docOverflowX / rawIds / overflowNodes`）、`axe-report.json`、`keyboard-audit.json`。
- 脚本与夹具：`ui-harness-phase-c.html`（3 项目、4 任务、3 交付、4 素材、含 `listProjectJobs / cancelJob / searchAssetLibrary / getAsset / attachAsset / detachAsset / listProjectAssets / listProjectDeliveries` 桥接方法的静态夹具）、`capture-workbench-phase-c.mjs`（Edge headless CDP 端口 9344 → 23 张截图 + `report.json`）、`audit-phase-c.mjs`（端口 9345 → axe 23 状态 + 键盘 12 状态）。

## 3. 设计取舍

1. **共享页面头/工具栏而不是每页各写一套**：新增 `renderPageHeader` 与 `.page-head / .page-toolbar` 共享类，五个次级页面的「标题 + 副标题 + 当前项目 + 工具栏」在同一套栅格上，避免 1440/960 下各页头部高度与控件折行行为不一致；`jobs` 页面头高 85（含 `jobs.title` + 副标题 + 项目名），`projects/settings` 62，`projects/materials` 工具栏 38（单行），`jobs/delivery` 筛选栏 29。
2. **任务行保留机器语义，只把人读内容放到主信息区**：`progress[data-state][data-progress]`、`aria-valuetext`、`aria-valuemax`、`data-focus-key="jobs.detail.${job_id}"` 与取消按钮回调全部沿用，现有端到端测试（`app.test.mjs`）不改断言即可通过；任务 ID/计划 ID/原始 `terminal_reason` 收进 `details.checks-tech`「技术详情」，失败摘要只给本地化原因（经 `errorDisplay` 映射 `rendererTrackUnsupported` 等领域错误）。
3. **失败摘要只在 `failed` 状态显示**：`cancelled / succeeded / cancelling` 即使有 `terminal_reason` 也不渲染失败文案，避免把「用户取消」误标成失败；取消按钮只在 `queued / running / verifying / input_required / reconciling / retry_wait / failed` 显示（`cancelling` 已取消中不再给取消入口）。
4. **项目卡用一个主按钮 + 原生 `details` 收纳次级操作**：每张卡只保留「继续编辑」主按钮，改名/复制/归档·撤回/回收站收进 `•••` 的 `details.project-more`，减少 4 个同权重按钮并排造成的操作层级缺失；用原生 `<details>` 而非自管展开状态，键盘可达且无需额外状态同步（`summary` 有 `aria-label="更多操作"`）。回收站状态不显示「移入回收站」。
5. **项目封面只由首字符派生**：不新增合同外字段、不加载远程图片；`data-card-initial` 由项目名首字符生成，`::before` 渐变块加首字母作为视觉锚点。
6. **首页不再保留不真实的占位入口**：原「导入素材（暂未开放）」卡是无效占位，替换为两张可用入口（素材库 / 我的项目）；新建项目表单移入 hero（`.home-hero-create`），底部「查看全部项目」与入口卡重复，移除。
7. **素材卡片主信息区不放 `asset_id`**：文件名、类型与体积、可用性、作用域、所有者、用途与操作构成主信息；`asset_id + 版本短哈希` 收进 `details.checks-tech`，保持「可见文本不出现机器 ID」的展示原则。
8. **交付以目标标题为行标题**：`delivery-row` 第一行是 `goal.title || 未命名交付`，Revision 作为元信息行，状态用 tone Badge；`acceptance_id` 进技术详情；全部项目作用域下补充所属项目名；`rawIdShort` 不再直接上屏。
9. **设置页字段改标签化的同时修掉原语副作用**：`.field` 原语 `min-height: 96px` 是为 textarea 设计的，设置页 `input.field` 不在 `.pane` 作用域内曾因此高达约 100px（截图复核发现）；追加 `.settings-field input.field { min-height: 0; padding: 8px 10px; resize: none; }` 覆盖，与既有 `.pane input.field`、`.delivery-detail input.field` 覆盖保持一致。
10. **共享父容器不对 Badge 样式造成污染**：`.project-card span:not(.badge)` 显式恢复 11px，避免卡片内通用的 `span` 规则压坏 Badge 字号。
11. **项目菜单打开时暴露的既有可访问性问题在 C 阶段一并修复**：项目菜单打开时左栏被压缩（`.structure-panel` clientHeight 28 / scrollHeight 250），`overflow: auto` 且 brief 视图内无可聚焦内容，axe 报 `scrollable-region-focusable`（serious）；修复为 `structurePanel.setAttribute("tabindex", "0")` + `.left-pane-panel:focus-visible` 焦点环（与 B3 的 `.inspector-body` 同法），不改布局与交互行为，只让滚动区可键盘滚动、可被读屏定位。
12. **素材卡标题级别显式声明**：页面 `h1` 下方直接是素材卡 `h3`，axe 报 `heading-order`（moderate）；在 `h3.asset-name` 上声明 `aria-level="2"`（与 jobs 行 `h3.job-title` 同法），不改变视觉层级。
13. **键盘扫描口径修正（仅审计脚本）**：闭合的 `details:not([open])` 内的内容不计入可聚焦集合（否则 `•••` 菜单里 12 个按钮会被误算成 unreached）；修正后 project 状态 focusable 38 → 26，全部状态 unreached 归零，应用代码未因此改动。

## 4. 验证记录

### 4.1 Node 自动化测试

```
cd apps/workbench && node --test tests/*.test.mjs
# tests 274 / pass 274 / fail 0
```

新增/更新用例主要在 `tests/format-components.test.mjs`（jobs 人读标题/本地化失败摘要/技术详情折叠/统计卡、home 双入口卡、projects 更多菜单与视图切换、delivery 清除筛选），并保持 `tests/i18n.test.mjs`（中英键集合完全一致 + 静态 `copy("…")` 引用存在）、`tests/architecture-boundaries.test.mjs`（components/pages 不访问 Host、`element` 工厂只在 `dom.mjs`）、`tests/app.test.mjs` 全绿。`.settings-field`、`.left-pane-panel:focus-visible`、`aria-level` 与 `tabindex="0"` 改动后重跑测试 274/274 仍通过。

### 4.2 axe-core 审计（23 状态，0 violations）

环境：Edge headless CDP + `target/ui-harness-phase-c.html`，axe-core 4.10.2；结果见 `axe-report.json`。

| 状态 | violations | incomplete | passes |
| --- | --- | --- | --- |
| home dark / light @1440 | 0 / 0 | 1 / 1 | 36 / 36 |
| projects dark / light / list @1440 | 0 / 0 / 0 | 1 / 1 / 1 | 36 / 36 / 36 |
| jobs dark / light @1440 | 0 / 0 | 1 / 1 | 36 / 36 |
| jobs @1280×820 / @960×640 dark | 0 / 0 | 1 / 1 | 36 / 36 |
| materials dark / light @1440 | 0 / 0 | 1 / 1 | 36 / 36 |
| materials @960×640 dark | 0 | 1 | 37 |
| delivery dark / light @1440 | 0 / 0 | 1 / 1 | 36 / 36 |
| settings dark / light @1440 | 0 / 0 | 1 / 1 | 35 / 35 |
| workbench 检查抽屉 dark / light @1440 | 0 / 0 | 1 / 1 | 43 / 43 |
| workbench 候选面板 dark @1440 | 0 | 1 | 43 |
| workbench AI 助手 dark / light @1440 | 0 / 0 | 1 / 1 | 41 / 41 |
| workbench 项目菜单 dark / light @1440 | 0 / 0 | 1 / 1 | 42 / 42 |

incomplete 恒为 1 项 `color-contrast`（与 Phase A/B 同因：axe 无法对渐变/半透明背景上的文本与部分叠加文案计算对比度）；不是 violations；列入 Phase D 人工/工具复核项。审计过程中修复的两处违规：materials 三状态的 `heading-order`、项目菜单两状态的 `scrollable-region-focusable`（见 §3 取舍 11–12）。

### 4.3 键盘与无障碍树扫描（12 状态）

结果见 `keyboard-audit.json`。

| 状态 | focusable | Tab 到达 | unreached | outline 缺失 | 可交互匿名 |
| --- | --- | --- | --- | --- | --- |
| home @1440 dark | 17 | 17 | 0 | 0 | 0 |
| projects 卡片 @1440 dark | 26 | 26 | 0 | 0 | 0 |
| projects 列表 @1440 dark | 26 | 26 | 0 | 0 | 0 |
| jobs @1440 dark | 24 | 24 | 0 | 0 | 0 |
| jobs @960 dark | 24 | 24 | 0 | 0 | 0 |
| materials @1440 dark | 32 | 32 | 0 | 0 | 0 |
| delivery @1440 dark | 21 | 21 | 0 | 0 | 0 |
| settings @1440 dark | 15 | 15 | 0 | 0 | 0 |
| workbench 检查抽屉 @1440 dark | 42 | 42 | 0 | 0 | 0 |
| workbench 候选面板 @1440 dark | 39 | 39 | 0 | 0 | 0 |
| workbench AI 助手 @1440 dark | 40 | 40 | 0 | 0 | 0 |
| workbench 项目菜单 @1440 dark | 43 | 43 | 0 | 0 | 0 |

- 全部状态 `interactiveUnnamed: 0`、`outlineMissing: 0`、`focusVisibleMissing: 0`、`repeatedAt: null`。
- 浮层打开后的焦点落点（`overlayFocusOnOpen`）：检查抽屉打开时焦点在页头语言 `select`，候选面板在 `tool.checks` 触发按钮，AI 助手在 `tool.candidate`，项目菜单在 `assistant.open`——**打开浮层不移动焦点、无焦点陷阱**；Tab 扫描仍能遍历到浮层内全部可聚焦控件（unreached 0），但焦点不被限制在浮层内。该行为保持与 Phase A/B 一致，焦点陷阱与初始焦点迁移列入 Phase D。
- 结构面板加 `tabindex="0"` 后工作台各浮层状态 focusable 比 Phase B 对应状态多 1（如 checks 41 → 42），来自 `.structure-panel` 滚动区本身。

### 4.4 布局几何与目视复核

- 23 个截图状态全部 `docOverflowX: false`、`overflowNodes: []`；`report.json` 读数：projects 页头 62、工具栏 38（单行），jobs 页头 85、筛选栏 29、统计卡 80，materials 页头 85、工具栏 38（1440 与 960 均单行），delivery 页头 85、筛选栏 29、统计卡 66，settings 页头 62；浮层读数 checks/candidate 抽屉 390×808、assistant 抽屉 360×222、project-menu 1073×600。
- 深/浅色逐页复核：浅色下卡片、Badge、统计卡、工具栏、抽屉与项目菜单均使用 `body.light` token，无暗底残留；修复后复核了 `settings-light-1440x900.png`（两个单行输入框回到约 34px 高）与 `projects-light-1440x900.png`（卡片网格而非列表）。
- 任务中心：1440×900 / 1280×820 / 960×640 与浅色下，运行中任务（1/3 · 阶段 render）、失败任务（本地化失败原因 + 红边摘要块）、已完成任务（2/2 + 结果产物与媒体预览占位）、已取消任务（不显示取消按钮、不显示失败摘要）均符合 §1 描述；Badge 颜色与 tone 映射一致。
- 首页：hero 内嵌新建项目表单、两张入口卡（素材库 / 我的项目）、最近项目卡；无「暂未开放」占位，无底部重复按钮。
- 我的项目：卡片网格（3 张：进行中×2、已归档×1，含首字母封面、状态 Badge、目标/更新时间/草稿数、「继续编辑」主按钮与 `•••` 菜单）与列表视图均正常；`projects-light` 为网格。
- 素材库：4 张素材卡（image/audio/caption/data，其中 data 不可用显示 warn Badge），主信息区无 `asset_id`。
- 交付历史：3 条交付（已接受 / 待审阅 / 受阻），目标标题 + Revision + 状态 Badge + 技术详情折叠，统计卡 4 项计数与行状态一致。
- 浮层：检查抽屉（汇总计数 + 问题卡 + 技术详情折叠，含 `scene-empty-layers` 规则 ID 副标签）、候选面板（待采用修改 diff + 操作）、AI 助手（未配置模型提示 + 手动入口 + 快捷动作）、项目菜单（保存与版本四段）在深/浅色下均正常；`overlay-checks*` 的 `rawIds: ["scene-e"]` 已核实为规则 ID `scene-empty-layers` 的正则前缀命中，不是机器 ID 上屏。

## 5. 边界与未完成项（如实登记）

1. **证据仍为静态夹具 + Edge headless**：`ui-harness-phase-c.html` 使用静态桥接返回固定项目/任务/交付/素材，不等同于桌面 Tauri 会话；桌面端视觉基线与 `scripts/capture-ui-baseline.mjs` 未重拍。
2. **AI 助手在夹具中为未配置模型状态**：截图为「未启用本机 AI 端点」的提示 + 手动预演入口，未在真实本地模型推理下验证对话生成、建议采用与错误回退（真实模型推理属 T06，另列）。
3. **浮层无焦点陷阱/初始焦点迁移**：见 §4.3；列入 Phase D（焦点陷阱、Esc 关闭与返回焦点的一致性复核）。
4. **规则 ID 与技术 ID 的展示边界**：检查抽屉为便于对照规则目录保留小字规则 ID（如 `scene-empty-layers`），但该 ID 与原始 `issue` 目标里的机器 ID 不同——后者已人读化；`rawIds` 正则会误命中规则名前缀，属审计正则口径问题，已在 §4.4 说明，不修改正则以免掩盖真正泄漏。
5. **项目菜单打开时左栏被压缩为 28px 高**：这是 C1c 以前就存在的布局行为（菜单占用左栏位置），本轮只修可访问性（结构面板可聚焦），未改布局；如需菜单以抽屉/覆盖层方式呈现，属于 C1c 的进一步设计变更，需用户确认后再改。
6. **本轮未重跑 Rust 侧测试/构建**：改动仅限 `apps/workbench` 前端与证据/报告；工作区包含上一阶段未提交的 Rust 与前端改动，本轮改动未提交，等待显式提交指令。
7. **未纳入**：原型「场景套件 / 知识记忆 / 能力」三个页面按用户确认不纳入本轮。

## 6. 下一步

- 进入 **Phase D**（阶段 D 验证与收口）：动效 180ms、`prefers-reduced-motion` 全量、双主题逐页、10px 文本清理、Badge 对比度、画布渐变文本对比度人工复核、浮层焦点陷阱与初始焦点、视觉基线门禁、人工验收清单。
- Phase A/B/C 全部证据合并归档后，等待用户显式「提交」指令再做一次 commit + push（含全量 Node/axe/键盘/截图读数汇总）。
