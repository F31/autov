# V0.9.6 工作台 UI/UE 优化 · Phase B 实施报告（B1 分镜工作台 + B2 舞台/播放条/时间轴/动画编辑 + B3 创作方案 + B4 真实帧消费准备）

日期：2026-12-24
范围：`apps/workbench` 前端（无依赖 ESM）— `src/components/script-workspace.mjs`、`shot-inspector.mjs`、`stage-canvas.mjs`、`transport.mjs`、`timeline.mjs`、`timeline-inspector.mjs`、`animation-inspector.mjs`、`workbench-left-pane.mjs`、`brief-workspace.mjs`、`brief-inspector.mjs`、`src/presentation.mjs`、`src/playback-controller.mjs`、`src/preview-requests.mjs`、`src/preview-frame-controller.mjs`、`src/tauri-bridge.mjs`、`src/app.mjs`、`src/i18n.mjs`、`styles.css` 与对应 Node 测试
依据：用户确认「按 Phase A → B → C → D 顺序开始执行」；方案来源 [工作台 UI/UE 差距分析与优化方案](S1-2026-12-24-v096-workbench-ui-ue-gap-plan.md) §8 Phase B（B1、B2、B3、B4）。

> 本报告覆盖 **B1、B2、B3、B4**（均已完成并通过验证）。

## 1. 结论

- **B1 脚本分镜 + 镜头编辑（完成）**：`script-workspace.mjs` 重写为「分镜工作台」——视图内标题 + 统计胶囊（镜头数 / 总时长 / 画幅比）+ 分镜卡片网格（近似缩略图 + 01 序号 + 时长 + 「近似预览」角标 + 人读标题 + 问题徽标 + 口播摘要 + 图层/时长元信息）+ 末尾虚线「添加镜头」卡；移除重复的「镜头详情」面板；新增 `shot-inspector.mjs` 作为 `storyboard` 视图右侧「镜头编辑」（kicker「镜头 01」+ 人读标题 + 时间范围 + 问题徽标；口播 textarea / 口播文本图层列表 / 替换选区 / 预演口播修改主按钮 / diff；镜头时长；镜头顺序；视觉方案小预览卡 + 「打开动画编辑」）。可见标题与正文不再出现 `scene-…` / `layer-…` / `clip-…`。
- **B2 舞台/播放条/时间轴/动画编辑（完成）**：
  - `stage-canvas.mjs`：删除画布内标题/版本/图层统计，改为「预览画布」——工具条为「画布预览 + `1920×1080 · 16:9` 规格胶囊 + 状态 Badge（真实渲染受限/加载中/失败/无镜头/近似）」；画布内按渲染器语义（左上角原点，`providers/autov-providers/src/scene2d/mod.rs:13`）真实绘制文本/矩形/图像图层，并通过容器查询单位 `--u: calc(100cqw / 设计宽度)` 缩放，任意画布尺寸都能看到完整 16:9 设计版面；空场景/无镜头有明确占位；保留加载/失败遮罩与「轨道不受 2D renderer 支持」警告，并把警告放入正常流（`stage-viewport` 包裹画布），修复 960×640 下警告压住画布的问题。
  - `transport.mjs` + `playback-controller.mjs`：紧凑播放条——`mm:ss.d / mm:ss.d` 时间码、`1920×1080 · 工作版本` 规格胶囊、场景前后与播放/暂停（播放键为唯一主按钮）、滑杆；保留 `aria-label`、`data-focus-key`、`role` 语义与键盘行为。
  - `timeline.mjs`：视觉轨片段用镜头人读标题（无标题回退「镜头 N」），轨道片段用 `clipDisplayLabel`（场景来源显示镜头标题、素材显示 `片段 N`、间隔显示「间隔」）；轨道行标签保持「画面/旁白轨/字幕轨」。
  - `workbench-left-pane.mjs`：场景树用 `sceneDisplayTitle` + `layerDisplayLabel`（文本显示短文本、其他显示「形状层 2」样式），`aria-label` 与 `data-focus-key` 保留机器 ID 定位语义。
  - `animation-inspector.mjs` / `timeline-inspector.mjs`：对象标题「图层：…」、动画属性本地化 + 序号、片段/轨道/来源/顺序放置全部人读；右栏检查器标题目标按选区类型人读化（镜头标题 / 图层名 / 轨道 · 片段）。
- **B3 创作方案（完成）**：`brief-workspace.mjs` 视觉重排为分组「视频设置」卡片——**基本信息**（目标标题 / 目标描述 / 受众 / 风格）、**画面规格**（帧率 / 目标时长 / 画布宽 / 画布高 + 由宽高派生的「当前画幅 16:9」胶囊）、**声音与字幕**（旁白 / 字幕选项卡）；每张卡片有组标题、说明与字段帮助文本；字段、`aria-label`、`data-focus-key` 沿用既有 `VideoGoalSpec` 映射。底部固定操作栏：保存状态 Badge（`role=status`）+ 次操作「查看脚本分镜」+ 唯一主按钮「保存视频目标」。`brief-inspector.mjs` 重写为**只读摘要**（目标 / 画面 / 受众与风格 / 声音与字幕四组 + 缺失项计数 Badge + 未设置标注），不镜像表单、不显示未保存草稿。
- **B4 真实帧消费准备（完成）**：在纯函数层新增 `requestPreviewFrame`（镜像 `PreviewFrameRequest` 校验：actor/项目/Revision 非空、`frameIndex` 非负整数、`fps` 正有理数、至少一个字体资源且 `sha256` 为 64 位小写十六进制、`request_key` 满足 Host 幂等键字符集）、`previewFrameCacheKey`（`revision:frame@num/den`）、`previewFpsFromGoal`（目标未声明时默认预览采样 30/1）与 `scenePreviewFrameTarget`（仅从可推导的主时间轴放置求镜头起始帧：顺序放置的固定时长 + 显式间隔，或自由放置的显式起点；前置镜头时长不定时返回 `null`）。新增 `createPreviewFrameController`：`ensure` 按缓存键去重 → `previewFrame` → 轮询 `getJobResult` 至 `ArtifactKind::PreviewFrame` 产物 → `mediaUrl(content_hash)`，超时（默认 30s / 240 次轮询）、Host 错误、任务失败、缺失产物、不可用媒体 URL、无 `preview_frame` 能力或无字体资源均记录明确 `reason` 并回退近似预览，支持 `retry`/`reset`，对项目切换或重置后的过期响应直接丢弃。`tauri-bridge.mjs` 新增 `previewFrame`（`method:"preview_frame"` → 期望 `preview_frame_started`，校验 `plan_id`/`job.job_id`）。UI 区分「真实帧 / 近似预览」：舞台状态 Badge 新增 `真实渲染帧`（ok，`data-preview-source="frame"`）、`正在生成真实帧…`、`真实帧不可用 · 近似预览`（warn），就绪时画布用 `<img class="stage-frame">` 替换近似 DOM 图层；无能力/无字体保持中性「已采用版本 · 近似预览」；分镜卡仅对选中镜头切换为真实帧缩略图与「真实帧」角标，其余卡片保持「近似预览」。`createWorkbench` 新增可选注入 `previewFonts`（数组或函数）；当前桌面引导未注入字体资源时不会发出 `preview_frame` 请求，保持近似预览。
- 验证读数：Node 测试 **272/272 通过**（新增 `preview-frame-controller.test.mjs` 6 项，`preview-requests.test.mjs` +3，`tauri-bridge.test.mjs` +1，`format-components.test.mjs` +2，`app.test.mjs` +1 端到端真实帧/无字体回退）；B4 后重跑 axe-core 4.10.2 **18 个状态 0 violations**、键盘扫描 **9 个状态**全部可聚焦元素 Tab 可达、无 outline 缺失、无可交互控件缺名称；18 个截图状态（1440×900 / 1280×820 / 960×640 / 深色+浅色）**无横向溢出**、`overflowNodes: []`。

## 2. 变更清单

### 2.1 B1 脚本分镜 + 镜头编辑

- `apps/workbench/src/presentation.mjs` 追加：`shotNumber(index)`（`"01"`）、`sceneRangeMs(scenes, sceneId)`（顺序累计 fixed 时长 → `{startMs,endMs|null}`，非 fixed 时 `endMs=null`）、`aspectRatioLabel(canvasSpec)`（最大公约数 → `"16:9"`，非法返回 `null`）、`layerDisplayLabel(layer, index, copy)`（非空 text 取前 12 字符 + `…`；否则 `文本层 2 / 形状层 2 / 图像层 2 / 图层 2`）。
- `apps/workbench/src/components/script-workspace.mjs`（重写）：
  - 导出 `renderShotPreview(document, copy, scene, canvasSpec)`：16:9 近似缩略图（文本层 `left: min(x%,16)%`、72% 宽、字号 `clamp(10,17)`、两行截断；矩形/图像按画布比例定位），被分镜卡片与 `shot-inspector` 视觉方案卡复用。
  - `renderScriptWorkspace(...)`：`.creative-head.script-head`（标题 `分镜工作台` + 提示 + `.script-stats` 统计胶囊 + `添加镜头` 次按钮）→ `.script-grid` 分镜卡（`data-scene-id`、`aria-pressed`、`data-focus-key="script.index.${scene.id}"`）→ `添加镜头` 虚线卡（`data-focus-key="script.addScene"`，调用 `previewAddScene`）。
  - 每张卡片：`.scene-shot-frame`（`renderShotPreview` + `.shot-index` + `.shot-duration` + `.shot-approx`）、`.scene-shot-body`（标题 + 可选 `.scene-issue-badge.badge.badge-warn|danger`、口播摘要、`图层数 · 时长` 元信息 +「编辑」提示）。卡片可见文本不含 `scene.id`。
- `apps/workbench/src/components/shot-inspector.mjs`（新增）：`appendShotInspector(parent, {...})` 四段——口播脚本（textarea + 口播文本图层列表 + 替换选区 textarea/按钮 + 预演口播修改主按钮 + diff）、镜头时长（fixed 时 number 输入 + 预演时长 + diff）、镜头顺序（`placementMode === "sequential"` 且 >1 镜头时前移/后移，边界禁用）、视觉方案（缩略图 + 摘要 + 动画数量 + 「打开动画编辑」→ `onOpenAnimation`）。
- `apps/workbench/src/app.mjs`：
  - 新增 `selectShotTextLayer` / `openShotAnimation` / `moveShot`；`storyboard` 视图把中心区换为 `renderScriptWorkspace`，右侧换为 `appendShotInspector`；`candidate.syncDefaults` 在 storyboard 视图把首个口播文本层作为活动文本层。
  - 检查器标题：storyboard 走「镜头 `01`」kicker + `sceneDisplayTitle` + 时间范围 + 问题 Badge；其余视图目标文案按场景/对象/片段人读化。
  - 移除未使用导入 `text-inspector.mjs`。
- `apps/workbench/src/i18n.mjs`（中英同步）：新增 `scriptWorkspace.*`（title/hint/statShots/addShot/approx/editHint/layerCounts/narrationLabel/narrationHint/narrationPlaceholder/narrationLayers/durationLabel/orderLabel/moveEarlierShort/moveLaterShort/visualPlan/openVisual/noSceneTitle/noSceneHint/sequence）、`presentation.layerKind.*`/`layerLabel`、`inspector.objectLabel`/`sourceAsset`/`untitledAsset`/`animationUnknownProperty`；`scriptWorkspace.title` →「分镜工作台」；`inspector.previewText` →「预演口播修改」。

### 2.2 B2 舞台、播放条、时间轴、动画编辑

- `apps/workbench/src/components/stage-canvas.mjs`（重写）：
  - 工具条：`画布预览` + `.preview-meta`（规格胶囊 `宽×高 · 宽高比` + `role="status"` 状态 Badge，`data-status` 保留 `stage.previewStatus.*` 取值）。
  - 画布：`<div class="stage-viewport">` 包裹 `.canvas`；`.canvas` 内联 `aspect-ratio` 与 `--u: calc(100cqw / 设计宽度)`（`container-type: inline-size`）。图层按 `left/top/width/height/border-radius/font-size/max-width: calc(N * var(--u))` 定位，`transform: rotate() scale()` 且 `transform-origin: 0 0`，与 `scene2d` 渲染器 `translate(x,y) → rotate → scale` 一致；颜色/透明度沿用真实值；仅渲染前 6 个图层（沿用既有上限）。
  - 空态：无镜头 → `stage.noScenes`；有镜头无图层 → 「这个镜头还没有画面元素」+ 引导；加载/失败遮罩与轨道不支持警告保留，警告改为流内元素不再覆盖画布。
- `apps/workbench/src/components/transport.mjs`（重写）：时间码 `formatTimecode(playhead) / formatTimecode(total)`、规格胶囊、图标按钮（上一镜头/播放·暂停/下一镜头）、滑杆（`aria-label`、`data-focus-key="stage.scrub"` 保留）；返回 `{ transport, playbackRefs: { totalMs, timecode, scrub, playButton } }`。
- `apps/workbench/src/playback-controller.mjs`：tick 时时间码改用 `formatTimecode`。
- `apps/workbench/src/components/timeline.mjs`：视觉轨与轨道片段用人读标签（`sceneTitleFor` + `clipDisplayLabel`）；移除 `timeline.sceneClip` 模板里重复的「镜头」前缀（避免「镜头 镜头 3」）。
- `apps/workbench/src/components/workbench-left-pane.mjs`：场景行用 `sceneDisplayTitle`，图层行用单一 `layerDisplayLabel` 名称（去掉重复的 kind 列）；`aria-label` 仍含机器 ID。
- `apps/workbench/src/components/animation-inspector.mjs`：对象标题改 `inspector.objectLabel`（`图层：…`）、动画条目用序号 + 本地化属性名（未知属性回退「其他属性」）、预览按钮 `primary`。
- `apps/workbench/src/components/timeline-inspector.mjs`：已选片段 / 主场景轨 / 顺序放置场景列表 / 轨道条目 / 轨道片段详情 / 删除轨道按钮全部人读化；绑定素材空名回退 `inspector.untitledAsset`（原始 ID 仍回退 `片段 N`）。
- `apps/workbench/src/i18n.mjs`：`stage.note` 文案改为「画布为只读预览；选择图层后在右侧编辑。」；新增 `stage.emptyTitle/emptyHint`、`inspector.animationProperty.*`；`inspector.trackItem` 去掉 kind 列；`inspector.removeTrack` 模板改为 `删除 {id}` / `Remove {id}`；`inspector.primaryTrack` 去掉机器 ID 占位。
- `apps/workbench/styles.css`：`.script-*`/`.scene-shot-*`/`.scene-add-card`/`.inspector-shot-meta`/`.shot-*` 分镜卡与镜头编辑样式；`.preview-title/.preview-meta/.preview-status` 工具条；`.stage-viewport` 与画布图层绝对定位（`transform-origin: 0 0`、`white-space: pre`、`text-align: left`）；`.stage-empty`；`.transport-*` 紧凑播放条与 `.transport-button/.transport-play`；`button.preview-layer.text[aria-pressed="true"]` 描边。

### 2.3 B3 创作方案（视频设置）

- `apps/workbench/src/components/brief-workspace.mjs`（重写）：
  - 结构：`section.creative-surface.brief-workspace`（flex 列）= `.creative-head`（标题「创作方案」+ 新提示）+ `.brief-scroll`（三张 `.brief-card`）+ 固定 `.brief-footer`。
  - 卡片：`基本信息`（目标标题、目标描述为整行；受众、风格两列）；`画面规格`（帧率、目标时长、画布宽、画布高两列；当宽高均为正数时在组标题旁显示 `stat-pill.brief-aspect`「当前画幅 16:9」）；`声音与字幕`（旁白、字幕两张 `.brief-option` 选项卡，含帮助文本）。每字段带 `.brief-field-label` + 控件 + `.brief-field-hint`。
  - 保存状态 Badge（`role="status"`、`aria-live="polite"`、`data-save-state`）：`idle` 且有目标 → ok「视频目标已保存」；`idle` 且无目标 → neutral「未设置」；`dirty` → warn「已修改，尚未保存」；`saving` → info「保存中…」；`saved` → ok；`invalid` → danger；`failed` → danger（文案沿用 `errorKey`，缺省 `briefWorkspace.saveFailed`）。
  - 操作：`secondary`「查看脚本分镜」（`goal.storyboard`）+ 唯一主按钮 `primary`「保存视频目标」（`goal.save`，`saving` 或不可编辑时禁用、文案「保存中…」）。
  - 所有字段事件（`input`/`change`）仍经 `onFieldInput(field, value)`，字段名、`aria-label`、`data-focus-key` 与旧实现一致。
- `apps/workbench/src/components/brief-inspector.mjs`（重写）：只读摘要（数据只取 `goal`，不取草稿）——顶部提示 + 缺失项 `badge.badge-warn`「尚缺 N 项」；四组（`目标`：目标标题 / 目标描述；`画面`：画幅 / 帧率 / 目标时长；`受众与风格`：受众 / 风格；`声音与字幕`：旁白 / 字幕）以 `.brief-summary-row` 呈现（标签 + 值，未设置用斜体「未设置」；描述行纵向排布）；无目标时显示 `noGoalTitle` + `noGoalHint`。
- `apps/workbench/src/app.mjs`：`brief` 视图检查器不再渲染无意义的「未选择对象」目标行；`inspector-body` 在 brief 视图设置 `tabindex="0"` + `role="region"` + `aria-label`（`briefInspector.regionLabel`），使 960 宽下可滚动的摘要区可通过键盘滚动并能被读屏定位。
- `apps/workbench/src/i18n.mjs`（中英同步）：移除已被摘要取代的 `inspector.goalTitle/goalDescription/goalFps/goalDimensions/noGoal`；更新 `briefWorkspace.hint`；新增 `briefWorkspace.groupBasic/groupFormat/groupAudio` 及各自 hint、`titleHint/descriptionHint/audienceHint/styleHint/fpsHint/widthHint/heightHint/durationHint/aspectNote/narrationHint/subtitleHint`、`briefInspector.*`（hint/regionLabel/noGoalTitle/noGoalHint/missingBadge/group*/duration/narration/subtitle/unset/needed/notNeeded/seconds/fpsValue）。
- `apps/workbench/styles.css`：旧 `.brief-*` 规则替换为 `.brief-workspace/.brief-scroll/.brief-card/.brief-card-head/.brief-card-title/.brief-aspect/.brief-fields/.brief-field*/.brief-description/.brief-options/.brief-option*/.brief-footer*/.brief-save-badge`；新增摘要样式 `.inspector-summary-head/.brief-summary*`（含纵向描述行）与 `.inspector-body:focus-visible` 焦点环；700px 以下选项卡单列。
- 测试更新：`tests/format-components.test.mjs` 的 brief inspector 断言改为新键并补充摘要值（`1920 × 1080`）、缺失徽标与空目标检查；`tests/app.test.mjs` 的 brief 断言由旧 `Goal title: …` 改为摘要内容（`演示目标`、`1920 × 1080`）。
- 测试更新（B1/B2，随上一轮提交）：断言改为新的人读文案/画布单位坐标/新 DOM 结构；补充 `shotNumber`/`sceneRangeMs`/`aspectRatioLabel`/`layerDisplayLabel` 与镜头编辑回调测试。

### 2.4 B4 真实帧消费准备

- `apps/workbench/src/preview-requests.mjs`：新增 `DEFAULT_PREVIEW_FPS`、`requestPreviewFrame`（返回 camelCase 载荷供桥接层映射）、`previewFrameCacheKey`、`previewFpsFromGoal`、`scenePreviewFrameTarget`；内部 `normalizePreviewFps` / `normalizePreviewFonts` / `placementStartSeconds`。镜头起始帧用有理时间计算后向上取整（`ceil(startSeconds * num / den)`），顺序放置累计固定时长并叠加 `gap` 约束，自由放置读 `explicit_placements[].start`；任何无法精确推导（含前置镜头 duration 非 `fixed`、镜头不在放置中、`mode` 未知）都返回 `null`。
- `apps/workbench/src/preview-frame-controller.mjs`（新增）：状态条目 `{key, revisionId, frameIndex, fps, state, reason, url, contentHash, artifactId, mediaType, planId, jobId, detail, updatedAt}`；`state` 为 `loading | ready | failed | timeout`，`reason` 为 `unsupported | fonts | invalid | request | job | artifact | media | timeout`。`ensure` 命中缓存直接返回（成功与失败均缓存，避免渲染循环重复请求），最多缓存 16 帧并按插入序淘汰非加载条目；`run` 首行 `await Promise.resolve()` 保证不在 `render()` 调用栈内同步 `settle`；`settle` 校验 `epoch`、当前 `projectId` 与条目身份，防过期回写；`retry` 仅清除 `failed/timeout` 条目后重新请求；`reset` 递增 `epoch` 并清空缓存。轮询可注入 `now`/`sleep`/`pollIntervalMs`/`timeoutMs`/`maxPolls`，测试零真实等待。
- `apps/workbench/src/tauri-bridge.mjs`：新增 `previewFrame({actorId, projectId, revisionId, frameIndex, fps, fonts = [], requestKey})` → `{method:"preview_frame", project_id, revision_id, frame_index, fps, fonts, actor_id, request_key}`，期望响应 `preview_frame_started`，并校验 `plan_id` 字符串与 `job.job_id` 存在，否则抛 `HostContractError`。
- `apps/workbench/src/components/stage-canvas.mjs`：新增 `previewFrame` 入参。状态优先级：Revision 加载中/失败 → 无场景 → 轨道不支持 → 真实帧就绪（`ok`，`data-preview-source="frame"`）→ 加载中（neutral，`stage.previewStatus.frameLoading`）→ 超时或尝试失败（warn，`stage.previewStatus.frameFallback`）→ 近似（neutral，`stage.previewStatus.approx`）；`unsupported`/`fonts` 原因不报失败，维持普通近似 Badge。就绪时画布 `data-frame-source="frame"` 并渲染 `<img class="stage-frame" src=url alt=stage.frameAlt>`，不再渲染近似 DOM 图层；未就绪时结构与此前一致。
- `apps/workbench/src/components/script-workspace.mjs`：新增 `selectedFrame` 入参，仅传给选中镜头卡片；卡片缩略图在 `ready` 时显示 `<img class="scene-shot-image">` 与 `.shot-approx.is-frame`「真实帧」（`data-frame-state="ready"`），`loading` 时保留近似图层并显示「真实帧生成中」（`data-frame-state="loading"`），其余为原「近似预览」。
- `apps/workbench/src/app.mjs`：`createWorkbench` 新增 `previewFonts = []` 选项并注入 `createPreviewFrameController`（`getFonts` 支持数组或函数）；`render` 中仅当视图非 `brief`、Revision 就绪、选中镜头有图层且起始帧可推导时调用 `ensure`，把该条目传给 `renderScriptWorkspace.selectedFrame` 与 `renderStageCanvas.previewFrame`；切换项目时 `previewFrameController.reset()`。
- `apps/workbench/src/i18n.mjs`（中英同步）：`stage.previewStatus.approx` 改为「已采用版本 · 近似预览 / Adopted version · approximate preview」；新增 `stage.previewStatus.frame/frameLoading/frameFallback`、`stage.frameAlt`、`scriptWorkspace.frame/frameLoading`。
- `apps/workbench/styles.css`：新增 `.stage-frame`、`.scene-shot-image`（`object-fit: fill` 铺满容器、`pointer-events: none`）与 `.shot-approx.is-frame`（mint 文本/边框）。
- 测试：`tests/preview-frame-controller.test.mjs`（新增：无能力/无字体、成功轮询+缓存、任务失败/缺产物/坏媒体 URL、请求与任务异常、超时、重试与过期响应丢弃）；`tests/preview-requests.test.mjs`（请求校验、缓存键与 fps 回退、顺序/自由/不定时长/非整帧边界的目标推导）；`tests/tauri-bridge.test.mjs`（`preview_frame` 请求体、响应校验、错误变体拒绝）；`tests/format-components.test.mjs`（舞台真实帧/加载/回退/无能力语义、分镜仅选中卡切换真实帧）；`tests/app.test.mjs`（注入字体时动画视图消费真实帧并按 5s→150 帧请求第二镜头；未注入字体时不调用 `preview_frame` 且保持近似）。

### 2.5 验证产物（`reports/evidence/ui-gap-2026-12-24/phase-b/`）

- 截图（18 张）：`workbench-{brief,brief-lower,brief-dirty,storyboard,animation,timeline,animation-selected,timeline-selected} @1440×900`、`workbench-checks @1440×900`、`workbench-brief-light @1440×900`、`workbench-{brief,storyboard,animation,timeline} @1280×820`、`workbench-{brief,timeline} @960×640`、`home-1440x900`、`projects-1440x900`。
- 读数：`report.json`、`axe-report.json`、`keyboard-audit.json`；脚本 `capture-workbench-phase-a.mjs`（已扩展 `selectLayer`/`selectClip`/`scrollBrief`/`toggleNarration` 与对应截图）、`audit-phase-a.mjs`（已扩展选中态、brief dirty、浅色 animation、1280 动画/时间轴等 18 个 axe 状态与 9 个键盘状态）、夹具 `ui-harness.html`。

## 3. 设计取舍

1. **镜头标题仍由 UI 派生**：合同 `Scene` 没有标题字段（方案 §10 风险 1），`sceneDisplayTitle` 取首个非空文本层（16 字符截断），无文本才回退「镜头 N」；分镜卡、左栏场景树、时间轴片段、检查器踢题共用该函数，保证同一镜头各处名称一致。
2. **画布坐标按渲染器语义缩放**：原实现把 `transform.x/y` 直接当 CSS 像素平移，1920×1080 场景的图层（如 x=260/y=430）在 760px 画布上会落到视区外，画布实际显示为空白。改为左上角原点 + `--u: calc(100cqw / 设计宽度)` 容器查询单位后，1440/1280/960 三档都能看到完整设计版面，且不依赖 JS 读取尺寸。
3. **警告条进入正常流**：`stage-warning` 原为绝对定位贴底，960×640 时会盖住画布下半部；用 `.stage-viewport` 承担 `container-type: size` 与居中，画布高度由剩余空间计算，警告条在其下方，不再重叠。
4. **左栏图层行去掉 kind 列**：kind 列 + `layerDisplayLabel` 会出现「形状 形状层 2」重复；改为单一名列（文本显示口播/文案摘要，其他显示「形状层 2」），`aria-label` 仍保留「类型 + 机器 ID」供读屏定位。
5. **运镜/属性名本地化**：动画属性走 `AnimationProperty` 枚举映射（X/Y/不透明度/横向缩放/纵向缩放/旋转角度），未知属性回退「其他属性」而不是显示原始枚举字符串。
6. **片段/轨道模板去冗余**：`removeTrack`、`primaryTrack`、`timeline.sceneClip` 原先在模板里重复写「轨道/镜头」前缀，人读化后会出现「删除轨道 旁白轨」「镜头 镜头 3」，改为模板只承载人读名本身；同时把测试断言从机器 ID 改为新的人读文案。
7. **表单与只读摘要分离**：右侧「视频设置」只投影**已保存**到 Core Host 的 `goal`，不镜像草稿输入；左侧是唯一编辑入口。缺失字段以计数 Badge 提示（`尚缺 N 项`）与斜体「未设置」，既能看出缺口，也不会出现两处编辑状态。
8. **固定底栏承载保存状态与主操作**：`.brief-workspace` 改为「头部 + 滚动卡片 + 固定 footer」，保存状态 Badge 与「保存视频目标」始终可见、无需滚动寻找；下一步「查看脚本分镜」由主按钮降为次按钮，符合「每视图唯一主操作」。
9. **画幅胶囊由真实字段派生**：不新增合同外字段；仅当画布宽高均为正数时用 `aspectRatioLabel` 显示「当前画幅 16:9」，空值不显示，避免编造默认值。
10. **可访问性修正**：分组标题从 `h4` 改为 `h3`（修正 axe `heading-order`）；brief 摘要滚动区加 `tabindex="0"` + `role="region"` + `aria-label` 并配 `.inspector-body:focus-visible` 焦点环（修正 960 下的 `scrollable-region-focusable`），键盘扫描因此多 1 个可达焦点（35 → 36）。
11. **预览帧请求完全镜像已落地合同，不新增协议**：`requestPreviewFrame` 复用 `contracts/autov-contracts/src/api.rs` 的 `PreviewFrameRequest`（`#[serde(deny_unknown_fields)]`）字段与 `validate_idempotency_key` 字符集规则，桥接层发 `{"method":"preview_frame",...}` 并期望 `preview_frame_started`，读取产物 `ArtifactKind::PreviewFrame`（`snake_case` 序列化为 `"preview_frame"`）；前端没有新增 Host 方法、没有修改 Rust 契约。
12. **镜头帧索引用「起始帧」而非任意播放头**：`frame_index` 是主时间轴全局帧（`compiler.rs` 校验 `frame_index < output_frames.frame_count`），因此按 `primary_scene_track.placement` 推导选中镜头起点：顺序放置累计固定时长并叠加 `gap` 约束，自由放置取显式起点；前置镜头时长非 `fixed` 时无法精确推导，直接不发请求而保留近似预览，避免请求错帧或让 Host 拒绝。
13. **缓存键与回退语义**：缓存键 `revision:frame@num/den` 绑定采用版本、帧号与 fps，避免跨版本/跨采样率复用旧帧；失败与超时同样缓存，避免每次 `render()` 反复发起失效请求形成循环；`epoch` + `projectId` + 条目身份三重校验丢弃项目切换或重置后的迟到结果；缓存上限 16 条，防止长时间编辑累积内存。
14. **状态诚实**：只有真正拿到 `preview_frame` 产物且 `mediaUrl(content_hash)` 返回可用 URL 才显示「真实渲染帧」；无桥接能力（静态夹具）或未注入字体资源（当前桌面引导尚未提供字体清单）时不伪装失败，保持普通「已采用版本 · 近似预览」；真正请求后失败/超时才显示 warn「真实帧不可用 · 近似预览」，并保留近似画布可继续编辑。
15. **真实帧与图层选择的取舍**：真实帧是渲染器输出的整帧位图，与可点击的 DOM 近似图层不能叠加展示（会双重绘制且坐标微差）；因此就绪时画布只显示真实帧 `<img>`，图层选择仍由左侧场景树与分镜卡承担；近似模式下保留原图层按钮与 `aria-pressed` 语义。

## 4. 验证记录

### 4.1 Node 自动化测试

```
cd apps/workbench && node --test tests/*.test.mjs
# tests 272 / pass 272 / fail 0
```

B4 完成后重跑（2026-12-24）：上述全量测试 272/272 通过；axe、键盘与截图脚本在静态夹具（无 `preview_frame` 能力）下重跑，结果与下表一致（18 状态 0 violations、9 状态键盘全可达、18 张截图无溢出）。B4 真实帧路径由 Node 单测与 `app.test.mjs` 端到端集成测试覆盖，未在静态夹具截图中伪造真实帧。

### 4.2 axe-core 审计（18 状态，0 violations）

环境：Edge headless CDP + `target/ui-harness.html`，axe-core 4.10.2；结果见 `axe-report.json`。

| 状态 | violations | incomplete | passes |
| --- | --- | --- | --- |
| home / projects @1440 dark | 0 / 0 | 1 / 1 | 35 / 36 |
| workbench brief / brief-dirty / storyboard @1440 dark | 0 | 1 | 41 / 41 / 37 |
| workbench animation / animation（选中图层）@1440 dark | 0 / 0 | 1 / 1 | 40 / 41 |
| workbench timeline / timeline（选中片段）@1440 dark | 0 / 0 | 1 / 1 | 40 / 41 |
| workbench checks（检查抽屉打开）@1440 dark | 0 | 1 | 42 |
| workbench brief / animation @1440 light | 0 / 0 | 1 / 1 | 41 / 40 |
| workbench brief / storyboard / animation / timeline @1280 dark | 0 | 1 | 41 / 37 / 40 / 41 |
| workbench brief / timeline @960 dark | 0 / 0 | 1 / 1 | 41 / 41 |

incomplete 恒为 1 项 `color-contrast`（axe 无法对 `.mark` 单字、箭头符号、渐变/半透明背景上的画布文本、警告条、分镜缩略图文本计算对比度）；不是 violations；新增渐变背景上的文本对比度列入 Phase D 人工/工具复核项。

### 4.3 键盘与无障碍树扫描（9 状态）

结果见 `keyboard-audit.json`。

| 状态 | focusable | Tab 到达 | unreached | outline 缺失 | 可交互匿名 |
| --- | --- | --- | --- | --- | --- |
| workbench brief @1440 dark | 36 | 36 | 0 | 0 | 0 |
| workbench brief（dirty）@1440 dark | 36 | 36 | 0 | 0 | 0 |
| workbench storyboard @1440 dark | 34 | 34 | 0 | 0 | 0 |
| workbench animation @1440 dark | 38 | 38 | 0 | 0 | 0 |
| workbench timeline @1440 dark | 45 | 45 | 0 | 0 | 0 |
| workbench timeline（选中片段）@1440 dark | 45 | 45 | 0 | 0 | 0 |
| workbench brief @1440 light | 36 | 36 | 0 | 0 | 0 |
| workbench animation @1440 light | 38 | 38 | 0 | 0 | 0 |
| workbench brief @960 dark | 36 | 36 | 0 | 0 | 0 |

### 4.4 布局几何与目视复核

- 18 个截图状态全部 `docOverflowX: false`，`overflowNodes: []`，文档滚动宽 = 视口宽（1440/1280/960）。
- 1440×900 创作方案：标题「创作方案」+ 新提示；卡片「基本信息」显示标题/描述/受众/风格及逐字段帮助文本；滚动到下部可见「画面规格」（帧率/目标时长/画布宽/画布高）与「声音与字幕」（旁白/字幕选项卡）；固定底栏左侧保存状态 Badge「视频目标已保存」，右侧次按钮「查看脚本分镜」与主按钮「保存视频目标」。右栏「视频设置」为只读摘要：提示 + 「尚缺 5 项」warn Badge + 四组摘要（目标标题/描述、画幅/帧率/目标时长、受众/风格、旁白/字幕），不再出现「未选择对象」。
- 浏览器内点选「需要旁白」后：底栏 Badge 变为 warn「已修改，尚未保存」；右栏摘要仍显示已保存值，未混入草稿；顶部项目栏保存状态同步变化。
- 960×640 创作方案：卡片单列、底栏三件（Badge + 两按钮）仍在一行内、右栏摘要可滚动；无重叠、无横向溢出。
- 1440×900 动画编辑/时间轴/分镜/检查抽屉与选中态截图均按 §1 所述呈现（画布显示真实设计版面、人读标签、紧凑播放条、选中描边与右栏编辑分组）。B4 重拍后动画/时间轴状态 Badge 仍因夹具含 1 条音频轨道而显示「真实渲染受限 · 1 条轨道」，分镜卡仍显示「近似预览」角标（夹具桥接无 `preview_frame` 能力，控制器按 `unsupported` 回退普通近似，不出现 warn 失败徽标）；在无轨道限制的状态下 Badge 文案为中性「已采用版本 · 近似预览」。

## 5. 边界与未完成项（如实登记）

1. **真实帧的桌面端字体与媒体协议接线仍需宿主配合**：`PreviewFrameRequest` 要求至少一个 `FontResource`（`plan.rs` 校验 `spec.fonts.is_empty()` 拒绝），当前 Host 未提供字体清单查询，桌面引导 `bootstrap()` 也未注入 `previewFonts`，因此真实桌面会话默认走 `reason:"fonts"` 近似回退；待宿主会话提供字体资源（以及与 `workbench_context` 同路的下发）后，通过 `createWorkbench({ previewFonts })` 即可启用真实帧。真实帧图片的显示依赖 Tauri `convertFileSrc(hash, "autov-media")` 协议，静态夹具与 Node 环境不具备该协议，故真实帧视觉未在浏览器截图中验证，仅由 Node 集成测试以假转换器断言 `<img src>`、帧号与状态徽标。
2. **舞台预览在回退时仍是编辑期近似**：不计算关键帧动画（时间轴拖动只更新播放头与时间码），矩形/文本/图像按静态图层绘制；真实帧就绪时整帧位图替换近似图层，但没有逐帧轮询/播放头驱动刷新（仅按选中镜头起始帧缓存），播放中的连续真实帧刷新不在 B4 范围内。
3. **画布渐变上的文本对比度未人工测量**：axe 将其列为 incomplete，列入 Phase D 对比度复核。
4. **桌面端视觉基线未重拍**：仍需可运行的 Tauri 桌面构建（9333 调试端口）+ `scripts/capture-ui-baseline.mjs`，本轮证据仍为静态夹具 + Edge headless。
5. **本轮未重跑 Rust 侧测试/构建**：改动仅限 `apps/workbench` 前端与证据/报告；工作区仍有上一阶段未提交改动，本轮改动未提交，等待显式提交指令。

## 6. 下一步

- 进入 **Phase C**（检查抽屉 / 候选面板 / AI 助手 / 项目菜单 / 任务中心 / 项目/首页/素材库/交付/设置改版）。
- 随后 **Phase D**（动效 180ms、`prefers-reduced-motion` 全量、双主题逐页、10px 文本、Badge 对比度、画布渐变文本对比度人工复核、焦点陷阱、视觉基线门禁、人工验收清单）。
- 真实帧的桌面启用前置：宿主提供字体资源清单并接入 `previewFonts`，在 Tauri 环境中复核 `autov-media` 协议下的真实帧渲染。
