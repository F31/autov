# Phase D 人工验收记录（2026-12-24）

批次：2026-12-24 · V0.9.6 工作台 UI/UE 优化 Phase D（动效、双主题、可访问性与门禁）
模板：`reports/ui-audits/template-view-acceptance.md`（判定标准见 `reports/ui-audits/README.md`）
实施报告：`reports/S1-2026-12-24-v096-workbench-phase-d.md`
证据目录：`reports/evidence/ui-gap-2026-12-24/phase-d/`（27 张截图 + `report.json` / `axe-report.json` / `keyboard-audit.json` / `motion-audit.json` / `contrast-audit.json` / `visual-diff-vs-phase-c.json` / `acceptance-primary-audit.json`）
复核：按静态夹具 `ui-harness-phase-c.html` + Edge headless 读数与截图目视复核（非 Tauri 桌面会话）

## 1. 总览

| 视图 | 状态覆盖 | axe violations | 键盘 unreached | 对比度 failures | 结论 |
| --- | --- | --- | --- | --- | --- |
| 首页 | dark/light @1440 | 0 / 0 | 0 | 0 / 0 | 通过（A2 见备注） |
| 我的项目（卡片/列表） | dark/light/list @1440 | 0 / 0 / 0 | 0 / 0 | 0 / 0 | 通过（卡片「继续编辑」已由 primary 改为 secondary，全页 primary=1，见 §2.2） |
| 任务中心 | dark/light @1440、@1280、@960 | 0 × 4 | 0 / 0 | 0 / 0 | 通过（A2：0 个 primary，见备注） |
| 素材库 | dark/light @1440、@960 | 0 / 0 / 0 | 0 | 0 / 0 | 通过（A2：0 个 primary，见备注） |
| 交付历史 | dark/light @1440 | 0 / 0 | 0 | 0 / 0 | 通过（A2：0 个 primary，见备注） |
| 设置 | dark/light @1440 | 0 / 0 | 0 | 0 / 0 | 通过 |
| 工作台 brief / storyboard / animation / timeline | dark（brief/timeline 另测 light）@1440 | 0 | 0 | 0 / 0（四视图各深/浅） | 通过（A2：shell 导出 + 视图主操作，见 §2.7） |
| 浮层 checks / candidate / assistant / menu | dark（assistant/menu 另测 light） | 0 | —（overlayFocus） | 0 / 0 | 通过（candidate 夹具为无待采用候选态） |

## 2. 逐视图验收

### 2.1 首页（home，dark + light）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| A1 | 无内部标识上屏 | [x] | `report.json.home-1440x900.rawIds: []`；`home-light` 同 |
| A2 | 唯一主操作 | [x] | `acceptance-primary-audit.json`：1 个 primary「创建目标」（hero 内嵌创建表单）；无可见图标按钮 |
| A3 | 职责不重叠 | [x] | hero 新建入口 + 两张入口卡（素材库/我的项目）+ 最近项目卡，无「暂未开放」占位（Phase C 变更，截图复核） |
| A4 | 空/加载/失败/降级四态 | [x] | 最近项目为空时保留 `.state-panel`/空态布局（夹具有数据，空态由组件测试与 Phase C 报告覆盖） |
| A5 | 三档布局、无溢出、无 <10px 正文 | [x] | `docOverflowX:false`、`overflowNodes:[]`（1440/浅色两态；1280/960 由全局断点与 Phase A/C 报告覆盖）；对比度审计 `smallText:0` |
| A6 | 深浅/中英同步 | [x] | `home-light` 截图浅色正常；`i18n.test.mjs` 键集合一致 |
| A7 | 键盘/焦点/axe | [x] | focusable 17 / reached 17 / unreached 0 / outlineMissing 0 / unnamed 0；axe 0 violations |
| A8 | 无假数据 | [x] | 仅显示真实入口与数据；无占位卡 |

### 2.2 我的项目（projects，卡片网格 / 列表 / 浅色网格）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| A1 | 无内部标识上屏 | [x] | `rawIds: []`（grid/light/list） |
| A2 | 唯一主操作 | [x] | 初测 4 个 primary（「创建项目」+ 每卡「继续编辑」）与 §9 不符；按 R4 原型将 `projects-page.mjs` 卡片按钮改为 `secondary project-continue` 后重跑：`acceptance-primary-audit.json.projects-grid-dark / projects-list-dark.primaryCount = 1`（标签「创建项目」）。原型依据：`reports/evidence/ui-gap-2026-12-24/proto-projects4-1440x900.png`（页头「＋ 新建项目」为主按钮、卡片「继续编辑」为描边次按钮） |
| A3 | 职责不重叠 | [x] | 页头/新建表单 + 工具栏（状态筛选/搜索/视图切换）+ 卡片网格；次级操作（改名/复制/归档·撤回/回收站）收进 `details.project-more` |
| A4 | 空/加载/失败/降级四态 | [x] | 筛选无结果/空库空态沿用 `.state-panel`（Phase C 组件测试）；新建/改名失败由 `actionState` 提示 |
| A5 | 三档布局、无溢出 | [x] | `docOverflowX:false`、`overflowNodes:[]`；页头 1290×62、工具栏 1290×38；对比度 `smallText:0` |
| A6 | 深浅/中英同步 | [x] | `projects-light-1440x900.png` 为卡片网格；diff 与 phase-c 仅差更新时间文字（见报告 §4.6） |
| A7 | 键盘/焦点/axe | [x] | grid/list 各 focusable 26 / reached 26 / unreached 0 / outlineMissing 0 / unnamed 0；axe 0 violations（grid/light/list） |
| A8 | 无假数据 | [x] | 封面由项目名首字符派生；草稿数来自真实字段 |

### 2.3 任务中心（jobs，dark/light @1440、@1280、@960）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| A1 | 无内部标识上屏 | [x] | `rawIds: []`；任务/计划 ID 与原始错误在 `details.checks-tech`（「技术详情」）折叠内 |
| A2 | 唯一主操作 | [ ] 备注 | `primaryCount = 0`：任务中心只有筛选、取消/详情（次级）与统计卡，无 primary 按钮。主线动作（刷新/批量操作）宿主未提供，不绘制假按钮；如需「刷新」主按钮需产品确认 |
| A3 | 职责不重叠 | [x] | 页头（标题/副标题/项目名）+ 筛选工具栏 + 三张统计卡 + 任务行 |
| A4 | 空/加载/失败/降级四态 | [x] | 行级四态：进行中（进度条+阶段+`job-progress-live`）/ 成功（结果产物）/ 失败（本地化失败摘要 + 技术详情）/ 已取消（无取消按钮、无失败摘要）；筛选无结果有空态 |
| A5 | 三档布局、无溢出 | [x] | 1440/1280/960 `docOverflowX:false`、`overflowNodes:[]`；页头 85、筛选栏 29、统计卡 80（960 统计卡宽 846 折行）；对比度 `smallText:0`（时间刻度/序号类豁免外无 10px） |
| A6 | 深浅/中英同步 | [x] | `jobs-light` 截图；`jobStateLabel`/`errorDisplay` 有 en 键 |
| A7 | 键盘/焦点/axe | [x] | 1440/960 focusable 24 / reached 24 / unreached 0 / outlineMissing 0 / unnamed 0；axe 0 violations ×4 状态 |
| A8 | 无假数据 | [x] | 取消/详情仅对真实状态显示；失败原因经 `errorDisplay` 映射并保留原文技术详情 |

### 2.4 素材库（materials，dark/light @1440、dark @960）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| A1 | 无内部标识上屏 | [x] | `rawIds: []`；`asset_id` 与版本短哈希仅在 `details.checks-tech.asset-tech` |
| A2 | 唯一主操作 | [ ] 备注 | `primaryCount = 0`：仅有筛选/搜索（次级）、用途 `select`、加入/解除用途按钮与详情折叠；原型「导入素材」能力未开放，按「不造假按钮」不设主按钮；如需主操作入口需产品确认 |
| A3 | 职责不重叠 | [x] | 页头 + 导入提示 + 工具栏 + 结果数 + 素材卡网格 |
| A4 | 空/加载/失败/降级四态 | [x] | 不可用素材显示 warn Badge（data 卡片）；无结果空态有清除筛选/搜索；空库沿用 `.state-panel` |
| A5 | 三档布局、无溢出 | [x] | 1440 与 960 `docOverflowX:false`、`overflowNodes:[]`；工具栏均单行 38 高；对比度 `smallText:0` |
| A6 | 深浅/中英同步 | [x] | `materials-light` 截图；`materials.importHint/techDetails` 中英同步 |
| A7 | 键盘/焦点/axe | [x] | focusable 32 / reached 32 / unreached 0 / outlineMissing 0 / unnamed 0；axe 0 violations ×3（materials 960 passes 37） |
| A8 | 无假数据 | [x] | 不可用状态明确标注；无缩略图时用类型占位而非假图 |

### 2.5 交付历史（delivery，dark + light）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| A1 | 无内部标识上屏 | [x] | `rawIds: []`；交付编号在 `details.checks-tech.delivery-tech` |
| A2 | 唯一主操作 | [ ] 备注 | `primaryCount = 0`：页面为筛选 + 统计卡 + 交付行（状态 Badge + 查看详情折叠），无 primary；交付为只读历史视图，无主线写操作 |
| A3 | 职责不重叠 | [x] | 页头（含作用域切换 全部项目/当前项目）+ 筛选栏 + 4 统计卡 + 交付行 |
| A4 | 空/加载/失败/降级四态 | [x] | 行状态 已接受/待审阅/受阻 三态 Badge；筛选无结果空态；加载/失败由 `actionState` |
| A5 | 三档布局、无溢出 | [x] | `docOverflowX:false`、`overflowNodes:[]`；页头 85、筛选栏 29、统计卡 66；对比度 `smallText:0` |
| A6 | 深浅/中英同步 | [x] | `delivery-light` 截图；`delivery.untitled/techDetails/acceptanceId` 中英同步；diff 与 phase-c 逐像素一致 |
| A7 | 键盘/焦点/axe | [x] | focusable 21 / reached 21 / unreached 0 / outlineMissing 0 / unnamed 0；axe 0 violations |
| A8 | 无假数据 | [x] | 统计计数来自筛选结果；无占位交付 |

### 2.6 设置（settings，dark + light）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| A1 | 无内部标识上屏 | [x] | `rawIds: []` |
| A2 | 唯一主操作 | [x] | `primaryCount = 1`「保存本地 AI 设置」 |
| A3 | 职责不重叠 | [x] | 页头 + 运行时/界面语言/本地恢复副本/AI 辅助四张卡 |
| A4 | 空/加载/失败/降级四态 | [x] | 开关即时生效 + 保存状态提示；未配置模型时给出说明 |
| A5 | 三档布局、无溢出 | [x] | `docOverflowX:false`、`overflowNodes:[]`；页头 62；`input.field` 单行高度约 34（Phase C 修复）；对比度 `smallText:0` |
| A6 | 深浅/中英同步 | [x] | `settings-light` 截图；diff 与 phase-c 逐像素一致 |
| A7 | 键盘/焦点/axe | [x] | focusable 15 / reached 15 / unreached 0 / outlineMissing 0 / unnamed 0；axe 0 violations（passes 35） |
| A8 | 无假数据 | [x] | 模型端点未配置时不伪造连接状态 |

### 2.7 工作台四视图（brief / storyboard / animation / timeline，深色 @1440；brief 与 timeline 另测浅色）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| A1 | 无内部标识上屏 | [x] | `brief/storyboard/animation/timeline` 深/浅截图 `rawIds: []`（`brief-light` 原先的 `asset-i` 已修复为「素材 N」）；场景/图层/轨道/片段人读化在 Phase B |
| A2 | 唯一主操作 | [x] 视图内 | 视图内容区各 1 个 primary：brief「保存视频目标」、storyboard「预演口播修改」、animation/timeline 在检查器内按选中对象显示（夹具未选中时为 0）。完整计数 `acceptance-primary-audit.json`：brief/storyboard 为 2（含项目栏常驻主按钮「导出视频」）、animation/timeline 为 1（仅导出视频）。「导出视频」是 Phase A 确定的项目栏唯一主按钮（shell 级），与视图内主操作分属不同层级，Phase A/B/C 沿用此口径 |
| A3 | 职责不重叠 | [x] | 左栏取用/结构、中栏主视图、右栏当前选区检查器；brief 主表单与右侧只读摘要不重复（Phase B3） |
| A4 | 空/加载/失败/降级四态 | [x] | 画布空场景/无镜头占位与加载/失败遮罩保留（Phase B2）；真实帧加载/失败回退近似并标「近似」（Phase B4）；brief 校验失败给字段错误与站内状态 Badge；`job-progress-live` 仅任务中心 |
| A5 | 三档布局、无溢出 | [x] | 27 张截图全部 `docOverflowX:false`、`overflowNodes:[]`；项目栏 1374×62；对比度审计四视图深/浅 `smallText:0`（时间刻度豁免项除外，审计已按规范豁免并计 0） |
| A6 | 深浅/中英同步 | [x] | 新增 `brief-light/storyboard-light/animation-light/timeline-light` 4 张浅色截图；浅色分镜缩略图徽标已修为浅字深底；`i18n.test.mjs` 中英键集合一致 |
| A7 | 键盘/焦点/axe | [x] | brief 37/37、storyboard 34/34、animation 40/40、timeline 36/36，unreached 0 / outlineMissing 0 / unnamed 0；axe 0 violations（brief 深/浅、storyboard、animation、timeline 深/浅） |
| A8 | 无假数据 | [x] | 未启用模型不伪造 AI 结果；未就绪预览帧标「近似」；画布无真实帧时用规范近似而非假截图 |

### 2.8 浮层（checks / candidate / assistant / menu，dark；assistant、menu 另测 light）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| A1 | 无内部标识上屏 | [x] | candidate/assistant/menu `rawIds: []`；checks 两态 `rawIds:["scene-e"]` 为夹具规则 ID `scene-empty-layers` 命中审计正则的已知误报（非机器 ID 上屏，见报告 §4.6） |
| A2 | 唯一主操作 | [x] 口径 | checks 1「检查当前版本」；assistant 1「打开选中文本预演」（未配置模型时的手动主入口）；menu 1「保存命名版本」；candidate 0（夹具为无待采用候选时的引导态，有待采用候选时「采用」为 primary，见 `candidate-panel.mjs:255`）。`overlayFocus` 抽屉内无第二个 primary |
| A3 | 职责不重叠 | [x] | 检查/候选/助手/菜单四类浮层互斥（同一时刻仅开一个），触发键 `tool.checks/tool.candidate/assistant.open/project.menu` 保持稳定 |
| A4 | 空/加载/失败/降级四态 | [x] | 检查空态「当前版本未发现问题」；候选无待采用引导态；助手未配置模型说明 + 手动入口；项目菜单命名版本空态与不可用提示 |
| A5 | 三档布局、无溢出 | [x] | 抽屉 390×808、助手 360×222、项目菜单 1073×600；浅色 checks/assistant/menu 截图正常；对比度 `smallText:0` |
| A6 | 深浅/中英同步 | [x] | checks/assistant/menu 浅色截图；文案经 `i18n.mjs` 中英键集合校验 |
| A7 | 键盘/焦点/axe | [x] | `overlayFocus`：checks/candidate 初始焦点 `tool.close`、陷阱 5/5 与 2/2 不逃逸、Shift+Tab 首项绕末项；assistant 初始 `assistant.close`、menu 初始 `project.menu.close`（非陷阱）；四类 Esc 与关闭按钮均返回触发按钮 8/8；axe 0 violations（checks 深/浅、candidate、assistant 深/浅、menu 深/浅） |
| A8 | 无假数据 | [x] | 助手未配置模型不产生假对话；检查/候选/菜单内容全部来自桥接真实返回 |

## 3. Phase D 专项（跨视图）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| B1 | 无 <10px 正文；10px 仅时间刻度/徽标数字 | [x] | `styles.css` 仅 `.timeline-ruler` / `.timeline-tick` / `.script-index-number` 3 处 10px；其余 22 处提到 11px；对比度审计 `smallText:0` |
| B2 | 文本/Badge 对比度达标、浅色逐页复核 | [x] | `contrast-audit.json` 27 状态 0 failures / 0 complexBelow；修正浅色分镜缩略图徽标（原 1.0–1.4）；视觉 diff 中 overlay-assistant-light 差异为 10px→11px 排版 |
| B3 | 图标按钮有 `aria-label` | [x] | `keyboard-audit.json` 12 状态 `interactiveUnnamed: 0`；`acceptance-primary-audit.json` 全部状态 `unnamedIconButtons: []` |
| B4 | 浮层焦点进入/陷阱/返回 | [x] | 见 §2.8 A7；`keyboard-audit.json.overlayFocus` 4 条全部符合 |
| B5 | 长任务进度 `aria-live` | [x] | `jobs-page.mjs` ACTIVE 行渲染 `.sr-only.job-progress-live`（`role=status`、`aria-live=polite`、`aria-atomic=true`），终态不渲染；`tests/format-components.test.mjs` 3 处断言 |
| B6 | 动效 120/180ms 与 reduced-motion | [x] | `motion-audit.json`：normal 抽屉 `overlay-enter/0.18s`、按钮 `0.12s`；重渲染/切主题不重播；reduced 全部 `1e-05s` |

## 4. 遗留与口径说明

1. **A2「唯一主操作」的口径说明**（已逐项列证据）：
   - `我的项目`（**已修正**）：初测全页 4 个 primary（「创建项目」+ 3 张卡「继续编辑」），与 §9 不符；对照 R4 原型把卡片按钮改为 `secondary`，现全页 primary=1（「创建项目」），卡片/列表视图与浅色主题同步生效，重跑 `acceptance-primary-audit.json` 两状态 `primaryCount` 均为 1。
   - `任务中心 / 素材库 / 交付历史`：0 个 primary——这些视图当前没有真实的主线写操作入口（刷新/批量操作/导入素材宿主未提供），按「不绘制未接入控件」保留 0，不造按钮；若要补主操作需产品确认。
   - `工作台`：项目栏「导出视频」是 Phase A 确定的 shell 级唯一主按钮；视图内容区各有 1 个自己的主操作（brief「保存视频目标」、storyboard「预演口播修改」，animation/timeline 在检查器内按选中对象显示），二者不在同一层级，已在 §2.7 说明。
2. **桌面端基线未重拍**：`scripts/capture-ui-baseline.mjs` 已扩展 6 个 variant 与 `candidate-open` 状态并通过 `node --check`，但本会话无 Tauri WebView2 环境；`reports/ui-baselines/` 未新增批次，待有桌面环境时补拍。
3. **candidate 浮层在夹具中为无待采用候选的引导态**：因此 primary 计数为 0、陷阱可聚焦项 2 个；「采用」主按钮只在有待采用候选时渲染（`candidate-panel.mjs:254-264`），本轮未在夹具中构造该状态截图。
4. **静态夹具 + Edge headless**：所有读数基于 `target/ui-harness-phase-c.html` 静态桥接与 Edge headless，不等同 Tauri 桌面会话；AI 助手为未配置模型状态。
5. **对比度审计局限**：不解析位图背景文字、不采样 hover/active/disabled 与动画中间帧；结论限定于 27 个稳定态。
6. **未纳入**：原型「场景套件 / 知识记忆 / 能力」三页按用户确认不纳入；改动未提交，等待显式提交指令。
