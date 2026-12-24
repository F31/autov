# V0.9.6 工作台 UI/UE 优化 · Phase D 实施报告（动效、双主题、可访问性与门禁）

日期：2026-12-24
范围：`apps/workbench` 前端（无依赖 ESM）— `styles.css`、`src/focus.mjs`、`src/app.mjs`、`src/components/tool-drawer.mjs`、`src/components/workbench-left-pane.mjs`、`src/pages/jobs-page.mjs`、`src/i18n.mjs`、`tests/app.test.mjs`、`tests/format-components.test.mjs`、`scripts/capture-ui-baseline.mjs`，以及证据/审计脚本与报告
依据：用户确认「按 Phase A → B → C → D 顺序开始执行」「原型里的『场景套件 / 知识记忆 / 能力』页面本次默认不纳入」；方案来源 [工作台 UI/UE 差距分析与优化方案](S1-2026-12-24-v096-workbench-ui-ue-gap-plan.md) §7 设计规范基线、§8 Phase D、§9 验收清单。

> 本报告覆盖 **D1 动效与 prefers-reduced-motion、D2 10px 文本清理与字号阶梯、D3 Badge/文本对比度审计与修正、D4 浮层焦点陷阱与初始焦点、D5 长任务进度 aria-live、D6 验证/人工验收清单模板/报告**。桌面端 Tauri 视觉基线（`reports/ui-baselines/`）未重拍，已在 §5 如实登记。

## 1. 结论

- **D1 动效与 prefers-reduced-motion（完成）**：设计 token 新增 `--ease-panel: 180ms ease`（交互态沿用 `--ease: 120ms ease`）；新增三个 keyframes —— `overlay-enter`（抽屉/助手从右滑入 12px + 淡入）、`popover-enter`（菜单/确认模态从 -4px 落位 + 淡入）、`toast-enter`（反馈 toast 从 8px 上浮 + 淡入）。进入动画绑定在 `.is-entering` 类上，**该类只在浮层首次打开的那次 render 注入**（`overlayFocusState.key !== pageOverlay.key`）：抽屉内重新渲染、切换主题、刷新检查结果均不重播（motion 审计实测 `hasEntering:false`）；开关过渡统一为 `var(--ease)`。`@media (prefers-reduced-motion: reduce)` 既有全量降级规则经实测生效：动画 `1e-05s`、过渡 `1e-05s`。
- **D2 10px 文本清理与字号阶梯（完成）**：22 处正文/标签类 10px 提升至 11px（左栏说明、场景/图层树、时间轴标签与片段、检查器 kicker/摘要/字段标签、diff 提示、分镜卡徽标、简报字段、窄屏状态栏等），仅按方案 §7.1「Micro 10 仅限时间刻度、徽标数字」保留 3 处：`.timeline-ruler`、`.timeline-tick`、`.script-index-number`。全文件无 <10px 字号；重新截图后 27 个状态全部 `docOverflowX:false`、`overflowNodes:[]`，页面头/工具栏高度与 Phase C 持平（projects 62/38、jobs 85/29、materials 85/38、delivery 85/29、settings 62）。
- **D3 对比度审计与修正（完成）**：新增基于浏览器计算样式的 WCAG 对比度审计（`target/contrast-audit.mjs`，沿祖先链合成背景 + 渐变 stop，文字 alpha 合成到背景，按字号/字重判 4.5:1 或 3:1）。覆盖 27 个状态（深浅双主题 × 页面/工作台视图/浮层），最终 **0 failures、0 complexBelow、0 small**。审计中发现并修复 2 处真实问题：① 浅色主题下分镜卡缩略图上的序号/时长/「近似」徽标仍沿用浅底色板的深色文字，而缩略图底是恒定深色渐变（对比度 1.0–1.4）→ 追加 `body.light .shot-index/.shot-duration/.shot-approx` 浅色文字/深底覆盖；② 左栏简报素材列表显示 `asset_id`（`素材 asset-i`）→ 改为优先 `original_name`、缺省回退「素材 N」，可见文本不再出现机器 ID。
- **D4 浮层焦点陷阱与初始焦点（完成）**：`src/focus.mjs` 扩展可聚焦项枚举（过滤 disabled、`tabindex=-1`、闭合 `details` 内、不可见/无布局盒）、`isWithin`、`focusOverlayInitial`、`cycleFocus`；`app.mjs` 引入 `overlayFocusState` 与 `pageOverlay` 统一计算浮层开闭。检查/候选/导出三个 `.tool-drawer` 为模态式抽屉：打开时初始焦点落在关闭按钮 `tool.close`，Tab/Shift+Tab 在抽屉内环绕（审计：检查 5/5 项访问不逃逸、首项 Shift+Tab 绕到末项；候选 2/2 项互绕）；AI 助手（非置顶）初始焦点 `assistant.close`，项目菜单初始焦点 `project.menu.close`，两者不陷阱（保持 Tab 可自由进出，非模态定位）。四类浮层按 Esc 与点关闭按钮后焦点均返回触发按钮（`tool.checks` / `tool.candidate` / `assistant.open` / `project.menu`，审计 8/8 `restoredTrigger:true`）。
- **D5 长任务进度 aria-live（完成）**：`jobs-page.mjs` 对进行中状态（`ACTIVE_STATES`：queued/running/verifying/input_required/reconciling/retry_wait/cancelling）的任务行新增 `.sr-only.job-progress-live`，`role="status"`、`aria-live="polite"`、`aria-atomic="true"`，播报文本为「状态下 · 进度[ · 阶段:xxx]」；终态（succeeded/failed/cancelled）不渲染该节点，避免重复播报；既有 `progress[data-state][data-progress]`/`aria-valuetext` 语义保持不变。
- **D6 验证与门禁（完成）**：Node 测试 **275/275 通过**（新增 1 项焦点/陷阱/返回用例 + 3 处组件断言）；axe-core 4.10.2 **29 状态 0 violations**（incomplete 恒 1 项 `color-contrast`，属 axe 无法解析渐变/半透明背景的局限，已由 D3 对比度审计覆盖）；键盘扫描 **12 状态**全部 Tab 可达（unreached 0、outlineMissing 0、匿名可交互 0）+ overlayFocus 4 条（见上）；motion 审计 normal/re-render/theme-toggle/reduced 全部符合预期；截图 **27 张**（新增浅色工作台 brief/storyboard/animation/timeline 4 张与 `candidate-open` 相关状态；全部无横向溢出，`rawIds` 仅 `overlay-checks*` 命中夹具规则 ID 前缀 `scene-e` 的已知误报）；phase-c→phase-d 视觉 diff **23 张对比：13 identical / 10 changed / 4 added**，所有 changed 已逐处归因（夹具时钟字符串、10px→11px 排版变化、项目卡按钮改 `secondary` 的样式变化），无样式回归。人工验收清单模板已固化到 `reports/ui-audits/`（`README.md` 判定标准 + `template-view-acceptance.md` 模板 + `2026-12-24-phase-d-acceptance/summary.md` 本轮逐视图验收记录）。**验收收口修正**：主操作审计（15 状态）显示无名称图标按钮为 0；对照方案 §9「每视图唯一主操作」初测发现「我的项目」有 4 个 primary（创建项目 + 每卡继续编辑），已按 R4 原型（页面级「新建项目」为唯一主按钮、卡片「继续编辑」为描边次按钮）把卡片按钮由 `primary` 改为 `secondary`，重跑后全页 primary=1（§4.7）。任务中心/素材库/交付历史 0 个 primary（无真实主线写入口，不造假按钮）与工作台「项目栏导出 + 视图内主操作」双层级为既定口径，已登记在 §4.7 与验收记录中。

## 2. 变更清单

### 2.1 D1 动效与 prefers-reduced-motion

- `apps/workbench/styles.css`
  - `:root`：新增 `--ease-panel: 180ms ease;`（紧跟 `--ease: 120ms ease;`）。
  - `/* 7 overlays */` 段顶部新增 `@keyframes overlay-enter`（`opacity 0→1`、`translateX(12px)→0`）、`popover-enter`（`translateY(-4px)→0`）、`toast-enter`（`translate(-50%,8px)→0`）。
  - `.tool-drawer.is-entering, .assistant-drawer.is-entering { animation: overlay-enter var(--ease-panel); }`、`.menu-panel.is-entering { animation: popover-enter var(--ease-panel); }`、`.feedback-toast { animation: toast-enter var(--ease-panel); }`；`.modal` 行内追加 `animation: popover-enter var(--ease-panel);`。
  - 开关过渡：`.setting-switch` 背景过渡与 `::after` 的 transform/background 过渡统一为 `var(--ease)`（取代原 `.15s`）。
  - 注释说明 `.is-entering` 仅在打开浮层的那一次 render 添加，避免浮层保持打开期间的任何重渲染重复播放动画。
- `apps/workbench/src/app.mjs`
  - `overlayFocusState = { key: null, node: null, trapNode: null }` 与 `markOverlayEntering(node)`（优先 `classList.add("is-entering")`，无 `classList` 的假 DOM 走 `className` 字符串拼接分支）。
  - `render()` 记录 `menuOverlayNode / assistantNode / toolDrawerNode`，结尾统一计算 `pageOverlay`（menu / `tool:${toolPanel}` / 非置顶 assistant），`overlayEntering = pageOverlay && pageOverlay.key !== overlayFocusState.key` 时调用 `markOverlayEntering`。

### 2.2 D2 10px 文本清理

- `apps/workbench/styles.css`：22 处 `font-size: 10px` → `11px`（保留 `.timeline-ruler`、`.timeline-tick`、`.script-index-number` 3 处 10px）。改动选择器：`.left-context-note`、`.left-context-block h4`、`.scene-list-item span`、`.scene-tree-row span:not(.scene-issue-badge)`、`.layer-tree-kind`、`.scene span`、`.timeline-head > span:nth-of-type(2)`、`.timeline-collapse`、`.timeline .timeline-row > .timeline-row-label`、`.timeline .track-clips > .track-clip`、`.timeline .track-clips > .timeline-empty`、`.inspector-kicker`、`.inspector-body .inspector-summary > p`、`.inspector-body .inspector-clip-field > span`、`.transform-fields label`、`.diff-panel p`、`.scene-shot-layer.image`、`.brief-aspect`、`.brief-field-hint`、`.brief-option-copy span`、`@media (max-width:700px)` 内 `.statusbar`。
- 字号现状（全文件统计）：10px×3、11px×128、12px×40、13px×20、14px×5、15px×5、16px×8、17px×4、19/20/21/23/26/27px 各 1、29px×2、34px×2；无 9px/8px 及更小字号。

### 2.3 D3 对比度修正与审计工具

- `apps/workbench/styles.css`（`body.light` 段，紧随 `body.light .scene-shot-thumb .shot-empty`）：
  ```css
  /* shot pills sit on the always-dark thumbnail gradient; keep light text in light theme */
  body.light .shot-index { color: #c9d3ff; }
  body.light .shot-duration { color: #edf0f6; }
  body.light .shot-approx { color: #e6ecf7; background: #0d1320cc; }
  ```
- `apps/workbench/src/components/workbench-left-pane.mjs`：左栏简报素材列表标签改为「优先 `entry?.asset?.original_name || entry?.original_name`，否则 `copy("leftPane.briefMaterialFallback", { index: index + 1 })`」；可见文本不再出现 `asset_id`（Phase D 截图 `brief-light` 的 `rawIds:["asset-i"]` 由此消除）。
- `apps/workbench/src/i18n.mjs`：`leftPane.briefMaterial`（zh「素材 {id}」/ en「Media {id}」）重命名为 `leftPane.briefMaterialFallback`（zh「素材 {index}」/ en「Media {index}」），中英键集合保持完全一致。
- `target/contrast-audit.mjs`（新，已归档 `phase-d/`）：Edge headless CDP，逐状态读取所有含直接文本节点元素的 `getComputedStyle`，沿祖先链合成背景（忽略 alpha<0.5 的装饰性点阵/径向渐变 stop；遇不透明背景停止上溯；背景链含非透明渐变时仅以渐变混合色为候选），文字 alpha 合成到背景，按 WCAG 相对亮度公式计算；大文本（≥24px 或 ≥18.66px 且字重 ≥700）阈值 3:1，其余 4.5:1；`<11px` 文本登记在 `smallText`（豁免 `.timeline-tick/.timeline-ruler/.script-index-number`）。

### 2.4 D4 浮层焦点管理

- `apps/workbench/src/focus.mjs`（24 行 → 107 行）：新增 `FOCUSABLE_SELECTOR`、`styleAllowsFocus(element)`（disabled、`tabindex="-1"`、闭合 `details` 内、`display:none`/`visibility:hidden`、`getClientRects().length===0` 过滤）、`focusableIn(container)`（真实 DOM 用选择器查询；假 DOM 回退按 `data-focus-key` 深序遍历）、`isWithin(container, node)`（沿 `parent ?? parentElement` 上溯）、`focusOverlayInitial(container, preferredKey)`（优先 `data-focus-key`，否则首个可聚焦项）、`cycleFocus(container, { backwards, active })`（按索引取模环绕）；保留 `markFocusable`、`getFocusKey`、`restoreFocus`。
- `apps/workbench/src/components/tool-drawer.mjs`：`createToolDrawer({ document, copy, titleKey, onClose, markFocusable = () => {} })`，关闭按钮 `markFocusable(close, "tool.close")`。
- `apps/workbench/src/app.mjs`
  - 导入 `cycleFocus, focusOverlayInitial, isWithin`（与既有 `getFocusKey, markFocusable, restoreFocus`）。
  - `render()` 结尾：`restoreFocus(root, activeFocusKey)` 之后，若 `pageOverlay` 存在且（首次进入 或 当前焦点不在浮层内）则 `focusOverlayInitial(node, initialKey)`；`overlayFocusState.trapNode` 仅对 tool drawer 设置。
  - 全局 `keydown`：在 `pendingSceneRemovalId` 分支之后、undo/redo 之前插入 `Tab` 陷阱——当 `event.key === "Tab" && overlayFocusState.trapNode` 时 `cycleFocus(trapNode, { backwards: event.shiftKey === true, active: document.activeElement })`，处理成功则 `preventDefault()` 并返回。
  - `menuOverlayNode / assistantNode / toolDrawerNode` 声明在 `render()` 作用域顶部（`const editorbody` 之前），供结尾 `pageOverlay` 使用。

### 2.5 D5 长任务进度 aria-live

- `apps/workbench/src/pages/jobs-page.mjs`：`row.append(progressWrap)` 之后，若 `ACTIVE_STATES.includes(job.state)` 则追加：
  ```js
  const liveParts = [jobStateLabel(job.state, copy), progressText];
  if (progress.phase) liveParts.push(copy("jobs.phase", { phase: progress.phase }));
  const live = element(document, "p", liveParts.join(" · "));
  live.className = "sr-only job-progress-live";
  live.setAttribute("role", "status");
  live.setAttribute("aria-live", "polite");
  live.setAttribute("aria-atomic", "true");
  row.append(live);
  ```
- `apps/workbench/styles.css`：`.sr-only` 工具类（`position:absolute; width:1px; height:1px; margin:-1px; padding:0; overflow:hidden; clip:rect(0,0,0,0); white-space:nowrap; border:0`）。
- 终态行（succeeded/failed/cancelled）不渲染 `job-progress-live`（组件测试覆盖）。

### 2.6 测试、审计与截图状态扩展

- `apps/workbench/tests/app.test.mjs`
  - `assistant can be pinned…`：首开断言 `className === "assistant-drawer is-entering"`。
  - 新增 `overlays take focus on open, trap Tab in tool drawers, and restore trigger focus on close`：候选抽屉首开 `tool-drawer is-entering` + `activeElement` 为 `tool.close`；Shift+Tab 从首项绕到末项、Tab 绕回首项且 `preventDefault` 被调用；`setLocale("zh-CN")` 重渲染后 className 回到 `tool-drawer`（不重播动画）且焦点仍在 `tool.close`；Escape 后焦点回 `tool.candidate`；助手触发器 → 焦点 `assistant.close`，关闭按钮 → 焦点回 `assistant.open`；项目菜单 → 焦点 `project.menu.close`，Escape → 焦点回 `project.menu`。
- `apps/workbench/tests/format-components.test.mjs`：jobs 筛选用例断言 `job-progress-live` 存在且 `role=status`/`aria-live=polite`/`aria-atomic=true`、文本「状态 · 进度」；indeterminate 用例新增 live 节点文本断言；人读化用例断言 failed/cancel 行无 `job-progress-live`；左栏用例断言 `leftPane.briefMaterialFallback` 且 `briefNodes` 不含 `asset-a`。
- `scripts/capture-ui-baseline.mjs`（桌面基线脚本，静态语法检查 `node --check` 通过，未在 Tauri 环境实跑）：`variantStates` 增加 `light-projects / light-materials / light-jobs / light-delivery / light-settings / projects-list`，`overlayStates` 增加 `candidate-open`，`closeOverlays` 改为点击 `.assistant-close`；`activateVariant` 增加对应分支（浅色切主题 + 激活状态，列表/候选需额外点击）。
- `target/capture-workbench-phase-d.mjs`（由 phase-c 脚本复制修改）：输出目录改为 `phase-d/`，profile `target/ui-harness-phase-d-profile`，端口 9344；在 overlay 状态前插入 `brief-light / storyboard-light / animation-light / timeline-light @1440x900` 4 个状态，共 27 张截图。
- `target/audit-phase-d.mjs`（在 phase-c 审计脚本基础上扩展）：端口 9345、profile `target/ui-audit-phase-d-profile`；axe 29 状态（新增工作台 brief/storyboard/animation/timeline 深色与菜单/候选等）；键盘 12 状态 + overlayFocus 4 条（初始焦点、陷阱、Escape、关闭按钮）；motion 审计（normal / 打开期间重渲染 / 切换主题 / reduced）。
- `target/diff-png.py`（新）：纯标准库 PNG 解码（zlib/struct，filter 0–4、8bit、interlace=0）逐像素比较 RGB 差 >8，输出 `autov.ui.visual-diff.v1` 风格 JSON（`identical` / `diffPixels` / `diffRatio` / `bbox`）。

### 2.7 验证产物（`reports/evidence/ui-gap-2026-12-24/phase-d/`）

- 截图 27 张：`home-1440x900`、`home-light-1440x900`、`projects-1440x900`、`projects-light-1440x900`、`projects-list-1440x900`、`jobs-1440x900`、`jobs-light-1440x900`、`jobs-1280x820`、`jobs-960x640`、`materials-1440x900`、`materials-light-1440x900`、`materials-960x640`、`delivery-1440x900`、`delivery-light-1440x900`、`settings-1440x900`、`settings-light-1440x900`、`brief-light-1440x900`、`storyboard-light-1440x900`、`animation-light-1440x900`、`timeline-light-1440x900`、`overlay-checks-1440x900`、`overlay-checks-light-1440x900`、`overlay-candidate-1440x900`、`overlay-assistant-1440x900`、`overlay-assistant-light-1440x900`、`overlay-project-menu-1440x900`、`overlay-project-menu-light-1440x900`。
- 读数：`report.json`、`axe-report.json`、`keyboard-audit.json`、`motion-audit.json`、`contrast-audit.json`、`visual-diff-vs-phase-c.json`、`acceptance-primary-audit.json`、`audit-phase-d.log`。
- 脚本与夹具：`capture-workbench-phase-d.mjs`、`audit-phase-d.mjs`、`contrast-audit.mjs`、`acceptance-primary-audit.mjs`、`diff-png.py`、`ui-harness-phase-c.html`（沿用 Phase C 静态夹具：3 项目 / 4 任务 / 3 交付 / 4 素材）。
- 人工验收清单：`reports/ui-audits/README.md`（目录约定 + 「三件套」判定标准）、`reports/ui-audits/template-view-acceptance.md`（通用模板）、`reports/ui-audits/2026-12-24-phase-d-acceptance/summary.md`（本轮逐视图填写）。

### 2.8 验收收口修正（我的项目主操作层级）

- `apps/workbench/src/pages/projects-page.mjs`：项目卡/列表行的「继续编辑」按钮 `className` 由 `primary project-continue` 改为 `secondary project-continue`；页面级主按钮保留顶部新建表单的「创建项目」（`primary`），全页 `primary` 计数 4 → 1，与 R4 原型（页面唯一主按钮「＋ 新建项目」+ 卡片描边「继续编辑」）及方案 §9「每视图唯一主操作」一致。信息结构、`projects.continue` 文案、`onOpen` 行为与 `data-focus-key` 均未变。
- 复核（修正后全部重跑）：Node **275/275**；`acceptance-primary-audit.json` projects 卡片/列表 `primaryCount = 1`（标签「创建项目」）；axe 29 状态 0 violations；键盘 12 状态 unreached/outlineMissing/unnamed 全 0；overlayFocus 4/4；motion 全绿；对比度 27 状态 0 failures（`projects-dark` / `projects-light` 各 58 个文本元素 0 failures、0 small）；27 张截图重拍无溢出、`rawIds: []`；视觉 diff 三张 projects 截图差异来自按钮样式（§4.6 已归因）。
- 人工验收记录同步更新：`reports/ui-audits/2026-12-24-phase-d-acceptance/summary.md` §1/§2.2/§4。

## 3. 设计取舍

1. **进入动画只在首次打开注入，而不是每次渲染都挂类**：若每次 render 都带 `.is-entering`，抽屉打开期间任何状态更新（检查刷新、语言切换、主题切换、键盘焦点变化）都会重播 180ms 滑入，看起来像闪烁；因此由 `overlayFocusState.key`（`menu` / `tool:${panel}` / `assistant`）与本次 `pageOverlay.key` 比较决定是否注入。实测：打开期间 `setLocale` 重渲染与主题切换后 `hasEntering:false`、`animationName:none`。
2. **抽屉是模态焦点陷阱，AI 助手与项目菜单不是**：tool drawer 位于右侧覆盖工作台主体（`role="dialog"` 语义），打开后应把键盘操作限制在抽屉内；AI 助手可置顶、是伴随式面板，项目菜单位于左栏，两者若做 Tab 陷阱会把键盘用户困在局部区域、破坏「Tab 可自由遍历整页」的既有保证，因此只做初始焦点 + Esc/关闭返回触发按钮，不做陷阱。
3. **初始焦点落在关闭按钮而不是首个输入/内容项**：四类浮层的首项都是关闭按钮，且关闭按钮在每类浮层都有稳定 `data-focus-key`（`tool.close` / `assistant.close` / `project.menu.close`）；焦点落在关闭按钮上，读屏会先念出浮层标题与关闭，且 Esc 一键关闭后由 `restoreFocus` 归还触发按钮，形成「打开 → 关闭 → 回到触发点」的闭环。
4. **浮层打开时若焦点已在浮层内则不抢焦点**：`!isWithin(node, document.activeElement)` 条件避免鼠标点击抽屉内输入框触发重渲染时焦点被拉回关闭按钮；仅在首次进入或焦点仍在浮层外时迁移。
5. **`focusableIn` 过滤不可见/禁用元素，而不是只数 `data-focus-key`**：真实 DOM 用 `querySelectorAll("a[href],button,input,select,textarea,summary,[tabindex]")` 并过滤 disabled、`tabindex=-1`、闭合 `details` 内、`display:none`/`visibility:hidden`、无布局盒；假 DOM（Node 测试）回退遍历 `data-focus-key` 子节点。这样陷阱环绕与真实浏览器 Tab 顺序一致，也不会把闭合 `details` 内的控件算进循环。
6. **不引入焦点陷阱库或 DOM diff 框架**：`cycleFocus` 只做索引取模 + `focus()`，约 15 行；保持无依赖 ESM 约束。
7. **屏幕阅读器播报用独立的 `sr-only` 节点而不是给进度条加 `aria-live`**：给 `progress` 本身加 `aria-live` 会让每次进度更新打断读屏，且不同读屏对 `progress` 的 live 支持不一致；独立 `role="status"` 文本节点把「状态 · 进度 · 阶段」拼成一句话，终态不渲染以避免重复播报。保留 `progress` 的原生 `aria-valuetext` 语义供按需查询。
8. **`--ease-panel` 与 `--ease` 分开而不是一处调大**：方案 §7.1 规定交互态 120ms、抽屉/弹出 180ms；两档分离后按钮 hover/过渡仍 120ms（motion 审计 `transitionDuration: 0.12s`），浮层 180ms。
9. **保留 3 处 10px 而不是全部提到 11px**：时间标尺刻度（0.0s…14.0s）、标尺行标签与脚本卡序号徽标属于方案 §7.1 明确豁免的「时间刻度、徽标数字」；其余正文/标签类 10px 全部提到 11px，避免出现两档相邻字号混用。
10. **浅色分镜徽标用覆盖色而不是改基础 token**：`shot-index/shot-duration/shot-approx` 叠在恒定的深色缩略图渐变（`linear-gradient` 深蓝）上，浅色主题需要浅字——只加 `body.light` 覆盖，不动深色基线与浅色全局 token，最小改动面。
11. **对比度审计以「计算样式 + 祖先背景合成」为准，并显式排除装饰性点阵**：舞台背景 `radial-gradient(rgba(39,60,101,0.125) 1px, transparent 1px)` 的 alpha 仅 0.125，是装饰点阵而非底色；若把它当候选背景会出现浅色画布白字 1.13 的误报（实测像素为深色渐变，白字对比达标）。审计过滤 `alpha<0.5` 渐变 stop 并遇不透明背景停止上溯；局限是仍不解析 `background-image: url(...)` 图片背景上的文字。
12. **人工验收清单既做模板也做本轮证据**：方案 §8 Phase D 要求把「无原始 ID 上屏 / 每视图唯一主操作 / 空状态三件套」固化为可复用的 `reports/ui-audits/` 模板——新增 `reports/ui-audits/README.md` 说明目录约定与模板用法，新增 `reports/ui-audits/template-view-acceptance.md` 为空白模板，新增 `reports/ui-audits/2026-12-24-phase-d-acceptance/summary.md` 为按模板填写的本轮各视图验收记录（含证据路径与读数）。
13. **`leftPane.briefMaterialFallback` 用「素材 N」回退而不是继续暴露 `asset_id`**：夹具/桥接数据里 `entry` 可能只有 `reference.asset_id` 而无 `original_name`，此时显示序号（人读、有区分度）优于显示 `asset-i` 机器 ID；中英同步改名，不保留旧键（无其它引用）。
14. **桌面基线脚本扩展而不重拍**：当前会话没有 Tauri 桌面运行环境（WebView2 9333 端口），强行用静态夹具冒充桌面基线会污染 `reports/ui-baselines/`；因此只把新截图状态（6 个 variant + `candidate-open`）加入 `scripts/capture-ui-baseline.mjs` 并通过 `node --check`，桌面实跑与基线入库登记为未完成。
15. **项目卡「继续编辑」降为 `secondary`，页面级只留一个 `primary`**：初版按方案 §7.2「`继续编辑` 主按钮 + `•••` 菜单」把每张卡都做成 `primary`，结果 3 张卡 + 顶部「创建项目」同屏 4 个淡紫实心按钮，主次层级消失、也与 R4 原型（唯一主按钮在页头「＋ 新建项目」、卡片按钮为描边次按钮）不一致。方案 §7.2 的「主按钮」指卡片内的主操作（相对 `•••` 次级操作），不是全页唯一 `primary`；两者冲突时以 §9「每视图唯一主操作」与原型为准，把卡片按钮改为 `secondary` 并保持卡片内操作层级（继续编辑 > ••• 菜单）。

## 4. 验证记录

### 4.1 Node 自动化测试

```
cd apps/workbench && node --test tests/*.test.mjs
# tests 275 / pass 275 / fail 0 / cancelled 0 / skipped 0
```

新增/更新集中在 `tests/app.test.mjs`（浮层进入类只在首开注入、抽屉初始焦点与 Tab 陷阱、重渲染不重播且保持焦点、Escape/关闭按钮返回触发焦点、助手与菜单初始焦点）与 `tests/format-components.test.mjs`（`job-progress-live` 仅在 ACTIVE 状态渲染及其语义/文本、终态不渲染、左栏素材标签人读回退）；`tests/i18n.test.mjs`（中英键集合一致 + 静态 `copy("…")` 引用存在）与 `tests/architecture-boundaries.test.mjs`（components/pages 不访问 Host、`element` 工厂只在 `dom.mjs`）保持通过。

### 4.2 axe-core 审计（29 状态，0 violations）

环境：Edge headless CDP + `target/ui-harness-phase-c.html`，axe-core 4.10.2；结果见 `axe-report.json`。

| 状态 | violations | incomplete | passes |
| --- | --- | --- | --- |
| home 1440 dark / light | 0 / 0 | 1 / 1 | 36 / 36 |
| projects 1440 dark / light / list dark | 0 / 0 / 0 | 1 / 1 / 1 | 36 / 36 / 36 |
| jobs 1440 dark / light、1280 dark、960 dark | 0 / 0 / 0 / 0 | 1 × 4 | 36 × 4 |
| materials 1440 dark / light、960 dark | 0 / 0 / 0 | 1 × 3 | 36 / 36 / 37 |
| delivery 1440 dark / light | 0 / 0 | 1 / 1 | 36 / 36 |
| settings 1440 dark / light | 0 / 0 | 1 / 1 | 35 / 35 |
| workbench brief 1440 dark / light | 0 / 0 | 1 / 1 | 41 / 41 |
| workbench storyboard 1440 dark | 0 | 1 | 37 |
| workbench animation 1440 dark | 0 | 1 | 41 |
| workbench timeline 1440 dark / light | 0 / 0 | 1 / 1 | 41 / 41 |
| workbench checks 1440 dark / light | 0 / 0 | 1 / 1 | 43 / 43 |
| workbench candidate 1440 dark | 0 | 1 | 39 |
| workbench assistant 1440 dark / light | 0 / 0 | 1 / 1 | 37 / 37 |
| workbench menu 1440 dark / light | 0 / 0 | 1 / 1 | 42 / 42 |

incomplete 恒为 1 项 `color-contrast`（axe 无法对渐变/半透明背景上的文本计算对比度），不是 violations；该部分由 §4.4 的对比度审计覆盖。

### 4.3 键盘扫描与浮层焦点（12 状态 + 4 浮层）

结果见 `keyboard-audit.json`。

| 状态 | focusable | Tab 到达 | unreached | outline 缺失 | 可交互匿名 |
| --- | --- | --- | --- | --- | --- |
| home 1440 dark | 17 | 17 | 0 | 0 | 0 |
| projects 卡片 1440 dark | 26 | 26 | 0 | 0 | 0 |
| projects 列表 1440 dark | 26 | 26 | 0 | 0 | 0 |
| jobs 1440 dark | 24 | 24 | 0 | 0 | 0 |
| jobs 960 dark | 24 | 24 | 0 | 0 | 0 |
| materials 1440 dark | 32 | 32 | 0 | 0 | 0 |
| delivery 1440 dark | 21 | 21 | 0 | 0 | 0 |
| settings 1440 dark | 15 | 15 | 0 | 0 | 0 |
| workbench brief 1440 dark | 37 | 37 | 0 | 0 | 0 |
| workbench storyboard 1440 dark | 34 | 34 | 0 | 0 | 0 |
| workbench animation 1440 dark | 40 | 40 | 0 | 0 | 0 |
| workbench timeline 1440 dark | 36 | 36 | 0 | 0 | 0 |

全部状态 `outlineMissing: []`、`focusVisibleMissing: []`、`interactiveUnnamed: 0`。（`repeatedAt` 为扫描过程中焦点回绕到已访问项的序号，非缺陷。）

浮层焦点（`overlayFocus`）：

| 浮层 | 初始焦点 | 在浮层内 | 陷阱 | 陷阱摘要 | Esc 返回触发 | 关闭按钮返回触发 |
| --- | --- | --- | --- | --- | --- | --- |
| checks（检查抽屉） | `tool.close` | true | 是 | 可聚焦 5/5 项全部访问、未逃逸；Tab 序列 `checks.refresh → check.locate.issue-1 → check.recheck.issue-1 → #4 → tool.close → checks.refresh → …`；首项 Shift+Tab 绕到末项（`wrapsToLast:true`） | `tool.checks` | `tool.checks` |
| candidate（候选抽屉） | `tool.close` | true | 是 | 可聚焦 2/2 项全部访问、未逃逸；`#1 ↔ tool.close` 互绕；首项 Shift+Tab 绕到末项 | `tool.candidate` | `tool.candidate` |
| assistant（AI 助手，非置顶） | `assistant.close` | true | 否 | — | `assistant.open` | `assistant.open` |
| menu（项目菜单） | `project.menu.close` | true | 否 | — | `project.menu` | `project.menu` |

### 4.4 对比度审计（27 状态，0 failures）

结果见 `contrast-audit.json`（schema `autov.ui.contrast-audit.v1`）。

| 状态 | 检查文本元素 | failures | complexBelow | smallText |
| --- | --- | --- | --- | --- |
| home dark / light | 39 / 39 | 0 / 0 | 0 / 0 | 0 / 0 |
| projects dark / light | 58 / 58 | 0 / 0 | 0 / 0 | 0 / 0 |
| jobs dark / light | 65 / 65 | 0 / 0 | 0 / 0 | 0 / 0 |
| materials dark / light | 56 / 56 | 0 / 0 | 0 / 0 | 0 / 0 |
| delivery dark / light | 48 / 48 | 0 / 0 | 0 / 0 | 0 / 0 |
| settings dark / light | 31 / 31 | 0 / 0 | 0 / 0 | 0 / 0 |
| workbench brief dark / light | 91 / 91 | 0 / 0 | 0 / 0 | 0 / 0 |
| workbench storyboard dark / light | 65 / 65 | 0 / 0 | 0 / 0 | 0 / 0 |
| workbench animation dark / light | 56 / 56 | 0 / 0 | 0 / 0 | 0 / 0 |
| workbench timeline dark / light | 68 / 68 | 0 / 0 | 0 / 0 | 0 / 0 |
| workbench checks dark / light | 87 / 87 | 0 / 0 | 0 / 0 | 0 / 0 |
| workbench candidate dark | 74 | 0 | 0 | 0 |
| workbench assistant dark / light | 76 / 76 | 0 / 0 | 0 / 0 | 0 / 0 |
| workbench menu dark / light | 89 / 89 | 0 / 0 | 0 / 0 | 0 / 0 |

- 审计过程中修正的两处真实缺陷见 §1 D3（浅色分镜徽标 1.0–1.4 → 通过；左栏简报 `asset_id` 上屏 → 人读回退）。修复后 `brief-light` 截图 `rawIds` 归零。
- 审计口径局限：不解析 `background-image: url(...)` 位图背景上的文字，不计算 0.5 以下 alpha 的装饰性点阵；对动画中间帧不采样（采样在稳定态）。

### 4.5 动效审计（motion-audit.json）

| 场景 | 读数 |
| --- | --- |
| tokens | `--ease: 120ms ease`、`--ease-panel: 180ms ease` |
| normal（打开检查抽屉） | `.tool-drawer.is-entering`，`animationName: overlay-enter`，`animationDuration: 0.18s`；按钮 `transitionDuration: 0.12s, 0.12s, 0.12s` |
| 打开期间重渲染（切换语言/状态） | `hasEntering: false`、`animationName: none`、`animationDuration: 0s` |
| 打开期间切换主题 | `hasEntering: false`、`animationName: none` |
| prefers-reduced-motion: reduce | `reduced: true`；抽屉 `overlay-enter / 1e-05s`、`transitionDuration: 1e-05s`；按钮 `transitionDuration: 1e-05s` |

### 4.6 截图几何、目视复核与视觉 diff

- 27 张截图全部 `docOverflowX: false`、`overflowNodes: []`。读数（`report.json`）：projects 页头 62 / 工具栏 38；jobs 页头 85 / 筛选栏 29 / 统计卡 80（1280 与 960 页头 85）；materials 页头 85 / 工具栏 38（960 亦单行）；delivery 页头 85 / 筛选栏 29 / 统计卡 66；settings 页头 62；工作台项目栏 62；检查/候选抽屉 390×808、助手抽屉 360×222、项目菜单 1073×600。
- `rawIds`：仅 `overlay-checks-1440x900` 与 `overlay-checks-light-1440x900` 为 `["scene-e"]`，仍是夹具规则 ID `scene-empty-layers` 被 `/scene-[A-Za-z0-9]/` 前缀命中的已知误报；其余 25 个状态 `rawIds: []`（`brief-light` 的 `asset-i` 已随 D3 修复消失）。
- 视觉 diff（`visual-diff-vs-phase-c.json`，phase-c 23 张 vs phase-d，阈值 RGB 差 >8）：**13 identical、10 changed、4 added**（新增 `brief-light / storyboard-light / animation-light / timeline-light @1440x900`）。

| 变化文件 | diffPixels | 占比 | bbox | 归因（经裁剪图目视复核） |
| --- | --- | --- | --- | --- |
| home-1440x900 / home-light | 389 / 389 | 0.0300% | [227,779,774,830] | 夹具最近项目卡「更新时间」字符串随 `Date.now()` 变化（跨批次时钟差），非样式变化 |
| projects-1440x900 / projects-light | 6794 / 6756 | 0.5242% / 0.5213% | [121,557,776,641] | **卡片「继续编辑」由 `primary` 改为 `secondary`**（验收收口修正，见 §4.7）导致的按钮填充/边框/文字色变化，覆盖 y 557–641 的三张卡按钮区域；另叠加更新时间字符串变化 |
| projects-list-1440x900 | 6871 | 0.5302% | [302,383,1344,591] | 同上：列表行「继续编辑」按钮改为 `secondary`（bbox 横跨三行右端按钮列） |
| overlay-assistant-light | 1671 | 0.1289% | [103,253,842,364] | 助手抽屉未配置提示区文字 10px→11px 排版位移 |
| overlay-checks-1440x900 / light | 6927 / 6935 | 0.5345% / 0.5351% | [258,653,1031,799] | 检查抽屉内问题卡 `issue-rule-id` 副标签等 10px→11px 与行高变化（差异集中在 y 653–799） |
| overlay-project-menu-1440x900 | 71 | 0.0055% | [199,283,210,290] | 项目菜单标题旁 11px 文字排版 |
| overlay-project-menu-light-1440x900 | 623 | 0.0481% | [199,283,1403,436] | 项目菜单标题/版本文字 10px→11px 引起的行高与宽度变化 |

其余 13 张完全逐像素一致（含全部 jobs、materials、delivery、settings、settings-light、overlay-candidate、overlay-assistant dark 等）。深/浅色 27 状态逐张目视复核：浅色下无暗底残留、页面头/工具栏/卡片/Badge/抽屉/菜单均使用 `body.light` token；浅色分镜缩略图徽标现为浅字深底，可读。

### 4.7 人工验收与主操作审计（`acceptance-primary-audit.json`）

本轮新增 `target/acceptance-primary-audit.mjs`，在 15 个代表状态（7 个页面 + 4 个工作台视图 + 4 个浮层；浮层状态计数范围限定到浮层根节点，页面状态为整个文档）统计可见 `.primary` 按钮、无文本图标按钮的名称与可见空态面板。结果：

| 状态 | primary 数 | primary 标签 | 可见图标按钮 | 无名称图标按钮 |
| --- | --- | --- | --- | --- |
| home | 1 | 创建目标 | 0 | 0 |
| projects 卡片 / 列表 | 1 / 1 | 创建项目（卡片「继续编辑」已改为 `secondary`） | 0 | 0 |
| jobs | 0 | — | 0 | 0 |
| materials | 0 | — | 0 | 0 |
| delivery | 0 | — | 0 | 0 |
| settings | 1 | 保存本地 AI 设置 | 0 | 0 |
| brief | 2 | 导出视频（项目栏）+ 保存视频目标 | 1 | 0 |
| storyboard | 2 | 导出视频（项目栏）+ 预演口播修改 | 1 | 0 |
| animation | 1 | 导出视频（项目栏） | 2 | 0 |
| timeline | 1 | 导出视频（项目栏） | 2 | 0 |
| checks 抽屉 | 1 | 检查当前版本 | 0 | 0 |
| candidate 抽屉 | 0 | —（夹具为无待采用候选的引导态；有待采用候选时「采用」为 primary） | 0 | 0 |
| assistant 抽屉 | 1 | 打开选中文本预演（未配置模型时的手动主入口） | 0 | 0 |
| menu 面板 | 1 | 保存命名版本 | 0 | 0 |

对照方案 §9「每视图唯一主操作」，登记结果与口径说明（详见 `reports/ui-audits/2026-12-24-phase-d-acceptance/summary.md` §4）：

1. **我的项目（已修正）**：初测全页 4 个 primary = 页面顶部创建表单「创建项目」1 个 + 每张项目卡「继续编辑」各 1 个（3 张），与「全页唯一主操作」不符。对照 R4 原型（页面右上「＋ 新建项目」为唯一主按钮，卡片「继续编辑」为描边次按钮），将 `projects-page.mjs` 卡片按钮类由 `primary project-continue` 改为 `secondary project-continue`；重跑后 primary=1（「创建项目」），卡片/列表视图一致，原型对齐且不改动信息结构。对应取舍见 §3 第 15 条。
2. **任务中心 / 素材库 / 交付历史**：primary 数为 0——这些视图当前没有真实的主线写操作入口（刷新、导入素材、批量操作等宿主能力未开放），按「不绘制未接入控件 / 不造假按钮」保留 0，需产品确认后再补主操作，不擅自添加。
3. **工作台**：项目栏「导出视频」是 Phase A 确定的 shell 级唯一主按钮；视图内容区各有 1 个自己的主操作（brief「保存视频目标」、storyboard「预演口播修改」，animation/timeline 在检查器内按选中对象显示），二者分属不同层级，计数为 2 属预期。
4. **无名称图标按钮**：全部状态 `unnamedIconButtons: []`，与键盘扫描 `interactiveUnnamed: 0` 一致。

## 5. 边界与未完成项（如实登记）

1. **桌面端视觉基线未重拍 / `reports/ui-baselines/` 未新增批次**：方案 §8 Phase D 要求「更新 `reports/ui-baselines/` 对应批次基线」。本会话无 Tauri 桌面运行环境（`scripts/capture-ui-baseline.mjs` 依赖 WebView2 9333 端口），仅将 6 个浅色/列表 variant 与 `candidate-open` 浮层状态加入脚本并通过 `node --check`；桌面实跑、截图入库与桌面级 diff 仍待有桌面环境时执行。本轮视觉证据均为静态夹具 + Edge headless。**2026-12-24 复查（尝试补拍未成功）**：`dist/.../autov-desktop.exe`（09:35 构建）早于 Phase A–D 前端改动，不能代表当前前端；尝试以 `cargo build --locked --release --manifest-path apps/desktop/src-tauri/Cargo.toml --target x86_64-pc-windows-msvc -p autov-desktop` 增量重建时，`skia-bindings` 构建脚本被重新触发并尝试下载预编译包失败（`curl error code: 35`，TLS/代理不可用），回退源码构建又因本机找不到 LLVM 而 panic（`Unable to locate LLVM installation`，检查了 `C:\Program Files\LLVM`、`C:\LLVM`、scoop llvm）；改用 `target/skia-cache/0.159.0/` 本地缓存后命令被本会话安全策略拦截，按规则未再重试。结论：桌面基线补拍仍需工具链（LLVM 或可用的 Skia 预编译包/本地缓存 URL）正常的环境，本轮未产生任何桌面基线与桌面级读数。
2. **证据仍为静态夹具**：`ui-harness-phase-c.html` 使用静态桥接返回固定项目/任务/交付/素材，不等同桌面 Tauri 会话；时间字符串派生自当前时钟导致跨批次截图存在时间文本差异（视觉 diff 已归因）。
3. **AI 助手在夹具中为未配置模型状态**：本轮只验证抽屉初始焦点/关闭返回与浅色排版，未在真实本地模型推理下验证对话生成与流式更新时的 aria-live 行为（真实模型推理属 T06，另列）。
4. **对比度审计方法局限**：计算样式合成不解析位图背景（`background-image: url(...)`）上的文字，不覆盖 hover/active/disabled 瞬时态与动画中间帧；本轮结论限定于截图的 27 个稳定态。
5. **reduced-motion 全量降级只按规则与计算样式验证**：`@media (prefers-reduced-motion: reduce)` 对 `*, *::before, *::after` 统一压到 0.01ms（实测 `1e-05s`），未在真实读屏辅助技术下做人工听测。
6. **抽屉焦点陷阱仅覆盖三个 tool drawer**：AI 助手（可置顶）与项目菜单按 §3 取舍 2 设计为非陷阱浮层；若后续产品要求它们也做模态陷阱，需同步调整可访问性设计与测试。
7. **本轮未重跑 Rust 侧测试/构建**：改动仅限 `apps/workbench` 前端、脚本、证据与报告；工作区包含 Phase A/B/C 及更早未提交的 Rust 与前端改动，本轮改动未提交，等待显式提交指令。
8. **未纳入**：原型「场景套件 / 知识记忆 / 能力」三个页面按用户确认不纳入本轮。

## 6. 下一步

- 在具备 LLVM 或可用 Skia 预编译包（本地缓存 URL）的桌面构建环境下，先重建 `autov-desktop`（含当前 `apps/workbench` 前端），再执行 `scripts/capture-ui-baseline.mjs`（已含新增 6 个 variant 与 `candidate-open`）重拍桌面基线，将批次写入 `reports/ui-baselines/` 并用 `target/diff-png.py` 与 phase-d 证据比对、补录报告读数（本轮尝试结果见 §5 第 1 条）。
- Phase A–D 证据与人工验收清单已归档，等待用户显式「提交」指令后做一次 commit + push（提交信息列出 Node 275/275、axe 29 状态 0 violations、键盘 12 状态 + overlayFocus 4/4、motion 审计、对比度 27 状态 0 failures、截图 27 张与视觉 diff 读数）。
- T04 剩余项（同名异内容第二次 CONFIRM）与 T06（真实本地模型推理）按原计划另行推进，不混入本轮 UI 优化。
