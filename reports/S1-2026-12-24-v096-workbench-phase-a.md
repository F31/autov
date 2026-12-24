# V0.9.6 工作台 UI/UE 优化 · Phase A 实施报告（展示视图模型 + 设计系统收口 + 壳层/项目栏）

日期：2026-12-24
范围：`apps/workbench` 前端（无依赖 ESM）— `src/presentation.mjs`、`src/components/app-shell.mjs`、`src/components/workbench-project-bar.mjs`、`src/i18n.mjs`、`styles.css` 与对应 Node 测试
依据：用户确认「按 Phase A → B → C → D 顺序开始执行」；「原型里的场景套件 / 知识记忆 / 能力 页面本次默认不纳入，后续再推进」；方案来源 [工作台 UI/UE 差距分析与优化方案](S1-2026-12-24-v096-workbench-ui-ue-gap-plan.md) §7、§8 Phase A。

## 1. 结论

Phase A（阻塞项）三个子项全部完成并通过验证：

- **A1 展示视图模型**：新增纯函数模块 `src/presentation.mjs` + `tests/presentation.test.mjs`（7 项测试），为后续所有视图提供「人读标题 / 时长 / 轨道与片段标签 / 任务标题与状态 / 时间码 / 错误本地化」的统一出口；模块不访问 Host / DOM，满足 `architecture-boundaries.test.mjs`。
- **A2 设计系统收口**：`styles.css` 从 1996 行重组为 1757 行（9 个分段），补齐 `.badge` tones、`.btn` 变体（`primary/secondary/quiet/danger/icon` 与旧类 `.outline/.quiet/.iconbtn/.danger` 别名）、`.panel-head`、`.section-label`、`.state-panel` 调优，light 主题补齐 `--surface-*`/`--line-strong`/`--primary/-ink`。
- **A3 壳层与项目栏**：顶栏右侧分组（环境状态点 / 主题与模式切换 / 语言选择），导航设置项固定底部、11px 标签 + 18px 图标；项目栏三段布局（左：返回 + 项目名 + `版本 vN` + 保存状态 Badge；中：胶囊式视图切换；右：撤销/重做图标、AI 助手、候选、视频检查计数（带状态点）、`导出视频` 唯一主按钮）。全部既有 `data-focus-key` 保留。

验证读数：Node 测试 **256/256 通过**；axe-core 4.10.2 在 12 个状态上 **0 violations**（每个状态 1 条 incomplete 均为 axe 判定局限，见 §4.2）；键盘扫描 6 个状态 **全部可聚焦元素 Tab 可达、无 missing outline、无可交互控件缺名称**；1440×900 / 1280×820 / 960×640 三档 **无横向溢出**。

未完成 / 边界：**未重新生成桌面端视觉基线**（`reports/ui-baselines/` 需在可运行 Tauri 桌面构建 + 9333 调试端口的环境执行 `scripts/capture-ui-baseline.mjs`，本机当前无可用桌面构建，见 §5）；三栏页面内容区（脚本分镜/舞台/时间轴/创作方案/浮层）仍属 Phase B/C，本轮未改。

## 2. 变更清单

### 2.1 A1 展示视图模型

- 新增 `apps/workbench/src/presentation.mjs`：
  - `sceneDisplayTitle(scene, index, copy)`：取首个非空 text 图层文本（16 字符截断 + `…`），否则 `镜头 {index}`；不泄露 `scene-…`。
  - `sceneSummary(scene, copy)`：`{layers} 个图层 · {duration}`。
  - `formatDuration(seconds, copy)`；`formatTimecode(ms)`（`mm:ss.d`）。
  - `trackDisplayLabel(track, copy)`：接受 track 对象或 kind 字符串，映射 画面轨/旁白轨/字幕轨/叠加轨/轨道。
  - `clipDisplayLabel(clip, index, copy)`：gap → `间隔`；人读 label 原样；其余 `片段 {index}`（不因 `clip-1` 类 ID 而误判）。
  - `jobDisplayTitle(job, projectName, copy)`、`jobStateLabel(state, copy)`（白名单状态 → `jobs.state.*`，其余 `未知状态`）。
  - `rawIdShort(id)`、`looksLikeRawId(value)`（仅技术详情区使用）。
  - `errorDisplay(error, copy)`：返回 `{ key, message, code, detail }`；先复用 `errors.mjs` 的 `errorMessageKey`，再按 `KNOWN_CODE_KEYS`（validation / not_found / permission_denied）、渲染器轨道不支持、revision 冲突映射到本地化文案，保留原始 message 作为 `detail` 折叠展示。
- 新增 `apps/workbench/tests/presentation.test.mjs`（7 项）。
- `apps/workbench/src/i18n.mjs`（中英同步）：
  - `"editor.revision"` 中文 `"Revision {number}" → "版本 v{number}"`（en 保持 `Revision {number}`）。
  - 新增 `editor.savedLocal`、`presentation.*`（shotTitle / sceneSummary / duration / durationUnknown / track.* / clip / gapClip / jobKind / jobTitle / unknownState）、`errors.notFound / permissionDenied / validation / rendererTrackUnsupported`。
  - `"export.label"` 中文 `"导出" → "导出视频"`（en 保持 `Export`）。
- `apps/workbench/tests/i18n.test.mjs`：更新 `editor.revision` 双语断言。

### 2.2 A2 设计系统收口（`apps/workbench/styles.css`）

- 结构调整为 9 段：`1 tokens / 2 base / 3 shell / 4 primitives / 5 pages / 6 workbench / 7 overlays / 8 themes / 9 motion & responsive`。
- 新增/补齐：
  - `.badge`（高 20、6px 圆点 `::before`、11px 字）与 `.badge-ok/warn/danger/info/neutral`（文字色 + 8–12% 透明底 + 30% 边框）；`.status-badge`、`.revision-badge`、`.save-badge` 复用 `.badge`。
  - `.btn-primary/.btn-secondary/.btn-quiet/.btn-danger` 与 `.outline/.quiet/.danger/.iconbtn` 别名；`.secondary` 透明底 + 边。
  - `.panel-head`、`.section-label`、`.state-panel` 升级、`.menu` 基础规则。
  - 壳层：`.header-controls`、`.header-toggle`、`.header-prefs`、`.rail-item`（11px 标签、18px mask 图标、min-height 54）、`.rail-item-settings { margin-top: auto }`。
  - 项目栏：`.projectcrumb` / `.menu-trigger.project-name` / `.projectcrumb-meta`、`.view-tabs` 胶囊（选中 `#acb1f6` 底 + `#191c32` 字）、`.top-action`（32 高透明底）、`.export-action`（`--primary` 底 / `--primary-ink` 字）、`.check-action.has-issues/.is-stale::after` 琥珀点、`.icon-action` 32×32、`.left-toggle`、`.history-action`。
  - 图标 mask 规则保留（rail 7 项、项目栏 5 项、左栏折叠 2 项），并把 data URI 内层引号统一编码为 `%22`（原单引号提前终止 CSS 字符串导致图标失效，截图复核已恢复）。
  - light 主题补 `--surface-1/2/3`、`--line-strong`、`--primary/-hover/-ink`，`body.light .projectbar .top-action.export-action` 使用 `#415fc9`。
  - 紧凑断点 `901–1360px`：项目栏非导出动作收敛为 32×32 纯图标（保留 `aria-label`/`title`），导出按钮保留文字；`≤900px` rail 隐藏、项目栏换行。
- 旧类名兼容：`.project-select`、`.tracks*` 等未被引用的旧选择器不再保留；`revision-badge`、`save-badge`、`status-badge` 以 `.badge` 组合类样式提供。

### 2.3 A3 壳层与项目栏

- `apps/workbench/src/components/app-shell.mjs`（重写）：
  - header：`mark` + `brand-copy` + `.header-controls`（`.status-badge.badge.badge-ok` → `.header-prefs`[主题按钮 `.header-toggle.theme-toggle` + 模式按钮 `.header-toggle.expert-toggle`，保留 `aria-pressed`] → `.locale-select`）。
  - rail：类名改为 `rail-item rail-item-${key}`；`data-icon`、`aria-current`、点击回调与焦点键（`locale`、`theme.toggle`、`expert.toggle`）保持不变；设置项底部由 CSS `margin-top: auto` 实现（未调整 DOM 顺序，避免影响既有导航顺序断言）。
- `apps/workbench/src/components/workbench-project-bar.mjs`（重写）：
  - 顺序：`project-back.icon-action` →（左栏折叠时）`left-toggle.icon-action`（纯图标 + `aria-label`/`title`/`aria-expanded`/`aria-controls`）→ `.projectcrumb`（`.menu-trigger.project-name` + `.projectcrumb-meta`[`.revision-badge.badge` + `.save-badge.badge`]）→ `.view-tabs` → `.projectbar-actions`。
  - 新增内部 `saveStatusBadge(...)`：`saving`→`drafts.saving`/info；`saved`→`drafts.savedUnadopted`/warn；`failed`→`drafts.saveFailed`/danger；有 `draftText`→`drafts.unsaved`/warn；否则有 revision→`editor.savedLocal`/ok；无 revision 且无草稿不渲染；带 `role="status"`。
  - `revision-badge`：有版本 `.badge.badge-neutral`（`版本 vN`），无版本 `.badge.badge-warn`（`editor.noRevision`）。
  - 动作：`undo/redo`（`.icon-action.history-action`）、AI 助手（`.quiet-action.assistant-action`）、候选（`.quiet-action`）、视频检查（`.secondary-action.check-action` + `.is-stale/.has-issues/.is-clear`）、导出（`.primary.export-action`，唯一主按钮）。
  - 返回签名仍为 `{ projectbar, revisionText }`。
- 测试更新：
  - `apps/workbench/tests/format-components.test.mjs`：app shell 的 select 改为在 `flattenNodes(header)` 中查找并校验 `.header-controls`/`.mark`；`revision-badge`/`save-badge` 的 className 断言改为按空格拆分包含 `.badge` 与对应 tone。

### 2.4 验证产物（`reports/evidence/ui-gap-2026-12-24/phase-a/`）

- 截图：`workbench-brief/storyboard/animation/timeline/checks/brief-light @1440×900`、`brief/storyboard @1280×820`、`brief/timeline @960×640`、`home-1440x900`、`projects-1440x900`。
- 读数：`report.json`（几何/溢出）、`axe-report.json`、`keyboard-audit.json`。
- 复现脚本与夹具：`ui-harness.html`（静态 `window.__AUTOV_HOST__` 夹具：1 个项目 / revision 25 / 3 场景 / 1 条 audio 轨 / 1 条 warning 检查项）、`capture-workbench-phase-a.mjs`、`audit-phase-a.mjs`（Edge headless CDP + `target/axe.min.js`）。

## 3. 设计取舍

1. **设置入口底部定位**：用 CSS `margin-top: auto` 而非把 `settings` 在 DOM 中挪到末尾，保留既有 `rail.children` 顺序与 ArrowDown/顺序断言；视觉上与前 6 项拉开。
2. **保存状态语义**：`saved`（草稿已存本机但未采用）标 `warn` 而非 `ok`，提示仍需「采用」；仅当无未采用草稿且有已存 revision 时显示 `已存本机`（`ok`），避免把"有草稿未采用"误报为已保存。
3. **紧凑断点收敛**：1360px 以下仅保留导出按钮文字，其余顶栏动作收成图标 + tooltip / `aria-label`，保证 960 宽下不换行、不溢出；1440 宽保持完整文字。
4. **`export.label` 复用**：导出按钮与导出抽屉标题共用该键，中文改为「导出视频」后抽屉标题同步为「导出视频」，语义更明确；已确认无测试断言旧文案「导出」。
5. **`presentation.mjs` 不重复造错因表**：`errorDisplay` 复用 `errors.mjs` 的 `errorMessageKey`，仅补充领域码/渲染器轨道限制/并发冲突的映射，避免两处维护同一映射。
6. **`leftToggle` 去文字**：原「显示左栏」文字按钮改为图标按钮并保留 `data-focus-key="left.toggle"` / `aria-expanded` / `aria-controls`，符合报告 §7.2 图标按钮规格；截图验证在 1440/960 均不挤压视图切换与动作区。

## 4. 验证记录

### 4.1 Node 自动化测试

```
cd apps/workbench && node --test tests/*.test.mjs
# tests 256 / pass 256 / fail 0 / duration ~14.6s
```

（原 249 项 + 新增 `presentation.test.mjs` 7 项；含 `i18n.test.mjs` 的中英键集合一致性与静态引用检查、`architecture-boundaries.test.mjs`。）

### 4.2 axe-core 审计（12 状态，0 violations）

环境：Edge headless CDP + `target/ui-harness.html`（与手工/截图同一夹具），axe-core **4.10.2**；结果见证据 `axe-report.json`。

| 状态 | violations | incomplete | passes |
| --- | --- | --- | --- |
| home / projects @1440 dark | 0 / 0 | 1 / 1 | 35 / 36 |
| workbench brief / storyboard / animation / timeline @1440 dark | 0 | 1 | 40 / 35 / 40 / 40 |
| workbench checks（检查抽屉打开）@1440 dark | 0 | 1 | 41 |
| workbench brief @1440 light | 0 | 1 | 40 |
| workbench brief / storyboard @1280 dark | 0 / 0 | 1 / 1 | 40 / 36 |
| workbench brief / timeline @960 dark | 0 / 0 | 1 / 1 | 40 / 40 |

incomplete 恒为 1 项 `color-contrast`，节点为 `.mark`（单字「映」，axe 无法判定短文本）、`.project-back > span[aria-hidden]`（「←」非文本字符）、`.brief-description`（被相邻元素部分遮挡无法取底色）——均为 axe 判定局限，不是实际违规。

### 4.3 键盘与无障碍树扫描（6 状态）

环境同上；结果见证据 `keyboard-audit.json`。口径沿用 `scripts/audit-keyboard-a11y.mjs`（focusable 列表 + Tab 扫描 + `:focus-visible`/outline/box-shadow 检查 + `Accessibility.getFullAXTree`）。

| 状态 | focusable | Tab 到达 | unreached | outline 缺失 | 可交互匿名 |
| --- | --- | --- | --- | --- | --- |
| workbench brief @1440 dark | 35 | 35 | 0 | 0 | 0 |
| workbench storyboard @1440 dark | 26 | 26 | 0 | 0 | 0 |
| workbench animation @1440 dark | 38 | 38 | 0 | 0 | 0 |
| workbench timeline @1440 dark | 35 | 35 | 0 | 0 | 0 |
| workbench brief @1440 light | 35 | 35 | 0 | 0 | 0 |
| workbench brief @960 dark | 35 | 35 | 0 | 0 | 0 |

### 4.4 布局几何读数（`report.json`）

| 视口 | 项目栏高 | 左→右子项右边界（back / left-toggle / crumb / tabs / actions） | 文档横向溢出 |
| --- | --- | --- | --- |
| 1440×900 brief | 62 | 114 / — / 659 / 964 / 1424 | false |
| 1440×900 storyboard（含 left-toggle） | 62 | 114 / 156 / 659 / 964 / 1424 | false |
| 1280×820 brief | 62 | 114 / — / 718 / 984 / 1264 | false |
| 960×640 brief | 62 | 114 / — / 398 / 664 / 944 | false |
| 960×640 timeline | 62 | 114 / — / 398 / 664 / 944 | false |

- 1440 宽：动作区 450px（完整文字）；1280 宽：270px（图标化，仅导出保留文字）；960 宽：270px，右边界 944 ≤ 960。
- `.projectbar * / .brand * / .rail *` 无 `scrollWidth > clientWidth` 的可见溢出节点（`overflowNodes: []`）。
- 截图目视复核：rail 图标恢复（首页/项目/工作台/素材/任务/交付 线性图标 + 底部设置）；项目栏显示「HBM 与 GPU 协同原理 ▾ · 版本 v25 · 已存本机」；light 主题顶栏/项目栏/面板对比正常；检查抽屉可打开；960 宽导出主按钮仍保留「导出视频」文字。

## 5. 边界与未完成项（如实登记）

1. **桌面端视觉基线未重拍**：`reports/ui-baselines/2026-12-23-r4-desktop-matrix` 等由 `scripts/capture-ui-baseline.mjs` 对运行中的 Tauri 桌面端（9333 端口）拍摄；本机无可用新版桌面构建（`autov-desktop.exe` 为 12-18 旧构建，`apps/desktop/src-tauri` 为独立 workspace 且无构建缓存），本轮改用静态夹具 + Edge headless 截图作为 Phase A 证据。**基线更新与 diff 读数需在桌面构建可用后按批补跑**（Phase D 门禁项）。
2. **三栏内容区仍是旧实现**：截图可见脚本分镜卡片仍以 `scene-1797…` 作标题并保留「镜头详情」重复面板、舞台画布内仍显示「轨道属性/版本 v25/2 个图层」、创作方案表单仍是裸输入框、检查抽屉/项目菜单仍是旧样式——分别为 Phase B1/B2/B3 与 Phase C 范围，本轮未动。
3. **首页/项目/素材/任务/交付/设置等次级页面**：仅随壳层更新了顶栏/导航；页面本体按报告 §8 在 Phase C 统一改造。
4. **本轮验证未重跑 Rust 侧测试与构建**：改动只涉及 `apps/workbench` 前端 ESM/CSS/测试与证据文件；Rust 工作区仍带上一轮未提交改动（`autov-app` / `autov-core` / `contracts` / preview frame 相关），与 Phase A 无关，未纳入本轮。
5. **工作区仍有上一阶段未提交改动**（preview frame 合同、Rust 文件等）；本轮 Phase A 改动尚未提交，等待显式提交指令。

## 6. 下一步（Phase B）

- **B1 脚本分镜 + 镜头编辑（最高优先级）**：基于 `presentation.mjs` 将 `script-workspace.mjs` 重写为「分镜工作台」——视图内标题 + 统计胶囊 + 卡片网格（`sceneDisplayTitle`/`sceneSummary`，移除「镜头详情」重复面板，末尾「＋ 添加镜头」虚线卡，缩略图先做「近似」标注并预留真实帧状态位）；`storyboard` 视图右侧检查器改为「镜头编辑」（kicker「镜头 02」+ 标题 + 状态徽标 + 时长 + 口播 textarea 复用草稿/选区逻辑 + 现有候选/AI 能力接入或明确禁用 + 「预演口播修改」主按钮 + 「视觉方案」小预览卡）。验收：可见标题/正文无 `scene-…`；屏幕阅读器保留稳定 ID 定位语义；既有草稿/候选/检查定位测试通过。
- **B2** 舞台/播放条/时间轴/动画编辑：用 `trackDisplayLabel`/`clipDisplayLabel`/`formatTimecode` 替换内部 ID 与旧标签；`stage-canvas.mjs` 去掉画布内统计文字，改为「预览画布」（真实图层渲染 + 空场景友好占位 + 工具条状态胶囊 + 画布规格 + 视图切换）。
- **B3** 创作方案：分组卡片（基本信息 / 画面规格 / 声音与字幕）+ 帮助文本 + 保存状态 Badge（`role=status`）；右栏只读摘要/缺失提示。
- **B4** 真实帧消费准备：`preview-requests.mjs` 基于已落地 `PreviewFrame` 合同增加按 revision+frame+fps 的请求与缓存，超时/失败回退近似；UI 区分「真实帧 / 近似预览」。
