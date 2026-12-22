# 工作台前端分层与前后端逻辑闭环

更新：2026-12-19

## 分层

1. **Contracts / Host**
   - `contracts/autov-contracts` 定义请求、响应与领域对象。
   - `apps/autov-app` 是唯一 Host 用例入口；前端从不直接读写领域数据。
2. **Bridge / Adapter**
    - `apps/workbench/src/tauri-bridge.mjs` 只把 UI 意图映射为带 `method` 的 HostRequest，并校验响应变体；新增 save_resume_position/get_resume_position 映射，EditorSelection 稳定 ID 与 Host snake 结构互转，playheadMs 与 RationalTime(1000) 互转，response 变体 resume_position；所有 method 必须与 HostRequest serde snake_case 标签一致（含 project_create；由 tauri-bridge.test 与 api.rs 枚举对账）。
   - `apps/workbench/src/host-adapter.mjs` 规整项目卡片投影；draft_summary 保留原始计数；resume_position 归一化为 {revisionId,view,selection,playheadMs,updatedAtMs}（Host snake selection → 前端稳定 ID，播放头 RationalTime → ms）。
   - 业务错误不吞掉为假成功；Host 结构化错误继续保留到 UI 文案映射。
3. **Session state**
    - `editor-context.mjs` 只保存临时窗口状态：view / selection / playhead / generation。generation 只用于迟到预览/选区敏感回执的隔离；工作台另用项目作用域 `isCurrentProjectResponse` 授受资产/检查/交付/任务/命名版本/项目列表的加载回执与候选 adopt/dismiss 写回执（选区、视图、播放头变化不会使其失效，仅项目切换失效）；draft/revision 由各自 controller epoch+projectId 校验。
   - `playback-controller.mjs`：播放状态切片（isPlaying/timer/refs）；playhead 与 render 由工作台注入，reset/destroy 清理定时器，不访问 Host；tick 更新 timecode/scrub，并同步 timeline playbackRefs.playheads 的位置（不触发 render，保持输入焦点）。
   - `asset-detail-controller.mjs`：素材详情状态切片（id/data/state）；通过注入的 bridge.getAsset 加载，切换/关闭后忽略迟到响应，reset 清理。
   - `delivery-review-controller.mjs`：交付人工复核状态切片（notes/state/acceptanceId）；review 调 recordAcceptanceReview，成功后按 scope 注入 loader 重新读取。
   - `jobs-controller.mjs`：任务中心状态切片（jobs/state/filter/cancel/detail）；load/cancel/toggleDetail 通过注入 bridge 与 context 调用 Host，reset 清理。
   - `assets-controller.mjs`：素材库状态切片（library/query/availability/scope/purposes/projectAssets/action）；搜索、引用列表、attach/detach 通过注入 bridge/context/requestNonce 调用 Host。
   - `deliveries-controller.mjs`：交付历史状态切片（current/all reports、scope/filter、详情展开 id）；loadCurrent/loadAll/toggleScope/clearFilters/toggleDetails/reset 经注入依赖读取 Host。
   - `project-menu-controller.mjs`：项目名菜单状态切片（menuOpen/versions/versionLabel/versionActionState/backupJson/backupState）；命名版本、恢复版本、创建/恢复备份与菜单切换通过注入 bridge/reload 回调完成；restoreVersion 使用注入 copy 生成本地化副本名（menu.versionCopyName）并经 bridge.restoreNamedVersion name 传给 Host，区分原项目与恢复副本。
   - `project-operations-controller.mjs`：项目操作状态切片（query/stateFilter/draftsOnly、新项目输入、rename 状态、actionState）；create/rename/fork/set_state 经注入 bridge 调用 Host，onCreated/reloadProjects 由工作台提供。
    - `candidate-controller.mjs`：候选编辑状态切片（commands/preview/previewKind/state、text/replacement、textSelectionStart/textSelectionEnd、duration、opacity、transform、animationProperty/animationSeconds/animationValue）；syncDefaults + 全部 preview_*（previewAddAnimation 通过既有 AddAnimation 命令生成单段关键帧动画、previewRemoveAnimation 通过 RemoveAnimation 预览、previewAddScene 在 sequential 主场景轨追加 set_primary_placement 把新场景放入主轨并保留 constraints、previewMoveScene 前/后移）+ adopt/dismiss + 选区替换 + setTextSelection/replaceTextRange；Host 写、reload、afterAdopt 全部注入；preview 仍使用严格 generation 隔离，adopt/dismiss 写回执使用注入的 isProjectCurrent（项目作用域），选区/视图变化不会丢弃已提交写入的响应。 新增 clip timing 草稿（clipStart/clipDuration，按 trackId:itemId 在 syncClipTiming 时复位）与 previewTrackItemTiming（SetTrackItemTiming → previewKind track-timing）。 另存 clipSourceStart/clipSourceEnd 与 previewTrackItemSourceRange（SetTrackItemSourceRange → previewKind track-source-range，空两端清除 range）。 另存 clipTrackMuted/clipTrackLocked 与 previewTrackFlags（SetTrackFlags → previewKind track-flags）。 新增 previewAddTrack(kind)（requestNonce 稳定 track-id、z_order 取现有最大+1、空 items）与 previewRemoveTrack(trackId)（previewKind add-track/remove-track）。
    - `drafts-controller.mjs`：草稿编辑/保存/恢复状态切片（drafts/text/saveState/saveErrorKey/recoveredNotice/draftStale）；默认 350ms 防抖输入自动保存、切镜头/导航/切项目/离页 flush，in-flight 版本化回执隔离，保存成功后保留当前输入并清理恢复副本；回执按 controller epoch（reset 时递增）+ projectId 判定而非 EditorContext.generation，选区/视图变化不会丢弃保存回执；已保存且无新输入时 flush 不发重复请求；切项目保存失败不切换并明确提示；draft_conflict/idempotency_conflict→conflict 文案、io/database/full→storage 文案、project_busy→busy 文案，均保留可复制输入；Host save/list、恢复副本、requestNonce 与 render 注入；save 异常后尽力 listEditingDrafts 对账：若 Host 已存在相同 payload.text/base_revision_id 的 project_root script 草稿，则按回执丢失恢复为 saved（清理恢复副本、按版本继续保存），否则维持 failed 分类。
   - `interaction-feedback.mjs`：共享瞬态交互提示 state（localized message key），不访问 Host。
   - `checks-controller.mjs`：检查状态切片（checks/checkDetail）；load 与 revalidate 调 Host，revalidate 后通过注入 applySelection 映射选区，错误写 feedback。
   - `export-controller.mjs`：导出状态切片（prepared/bound）；prepare/confirm 调 Host，export_head_changed 后注入 reloadProjects/reloadChecks，错误文案由 errorMessageKey 注入；该错误先 await reloadProjects/reloadChecks 再设置 feedback，避免 checks reload 的 feedback.clear 清掉“版本已变化，请重新选择导出版本”的可操作提示。
   - `workspace-ui-controller.mjs`：工作台 UI 开关切片（activePage/assistantOpen/assistantPinned/newLayerText/toolPanel/closedLeftViews）；页面切换、助手开关与固定（关闭/项目切换时清除 pinned）、toolPanel 单开互斥（checks/export/candidate）、按视图的 left pane 开合（脚本分镜默认收起，其它视图默认展开）与 resetForProjectSwitch，渲染由工作台注入。
    - `revision-controller.mjs`：当前 Revision state 切片；loadRevision 读取 Composition 后按 controller epoch + 当前 projectId/revisionId 校验回执（不依赖会随选区变化的 generation），加载成功后回调 onRevisionLoaded 做稳定选区校验，reset 递增 epoch 并清空。
   - `workspace-projects-controller.mjs`：工作区项目投影切片（projects/status）；load 首次读取并处理 hostMissing/loadFailed，reloadProjects 按当前上下文刷新并更新 revision 元数据，generation 与 context 写入由工作台注入。
   - `workspace-session.mjs`：本地位置缓存/回退；按 workspace+actor 存 lastProjectId 与 per-project {view, selection 稳定 ID, playheadMs}，只做 sanitize 的 UI 上下文恢复，不存草稿/领域事实；启动自动恢复优先选 Host 项目卡 resume_position.updatedAtMs 最新的项目，没有 Host resume 才用本地 lastProjectId；切项目优先从 Host get_resume_position 读取（revisionId 与当前匹配时覆盖本地），Host 不可用/无桥接方法回退本地；视图/选区/播放头变化经 250ms 防抖调用 save_resume_position，切项目/离页立即 flush。
   - `selection-recovery.mjs`：纯 selection 兼容性检查；object/clip 目标在最新 Composition 中不存在时回到所属 scene 或 none，不复用序号，返回 editor.targetMissing 提示键；scene 缺失回退首个可用 scene。
   - `app.mjs` 保存短期 UI 状态（例如当前打开详情、筛选条件、候选预览），不保存第二份领域事实。
4. **Pure helpers**
   - `dom.mjs`：共享 DOM element 工厂，供 app、components、pages 统一复用；已删除各模块中 27 份重复本地实现。
   - `format.mjs`：RationalTime 秒数、Transform 摘要（无 DOM/Host 依赖）。
   - `inspector-defaults.mjs`：纯候选默认值同步（opacity/transform/duration/text），选定对象变化时初始化，但相同对象保留已编辑候选值；不访问 DOM/Host。
    - `preview-requests.mjs`：纯 Host preview_change 请求构造与输入校验（text/duration/scene/layer/opacity/transform/animation/primary placement）；把 UI 意图映射为真实 Command，不调用 Host、不改状态；scoped 命令（文本/时长/图层/动画）targets 绑定真实 `{kind:"scene",scene_id}`，add_scene/自由命令/set_primary_placement 保持 project_root；requestAddScene 可带 sequential placement，将 add_scene 与 set_primary_placement 合并在同一预览批次；Host 由既有 preview_change 持久化 ProposalRecord（base、commands、digest、changed_objects、affected_scene_ids、warnings、disposition）。 新增 requestSetTrackItemTiming：start/duration 秒转 1/1000 timebase，project_root target，校验非负 start/正 duration。 requestSetTrackItemSourceRange：两端秒值转 1000 分母半开区间，双空传 null，一端空/end≤start/负值拒绝。 requestSetTrackFlags：boolean muted/locked，project_root target。 requestAddTrack（仅 audio/caption 空轨道、boolean flags、整数 z_order）与 requestRemoveTrack（project_root）。
   - `recovery.mjs`：按 actor/project 隔离的短期本机恢复副本。
   - `locate.mjs`：稳定 CheckTarget 到选区与目标 ID 的纯映射。
   - `errors.mjs`：Host 错误到本地化下一步文案。
5. **Reusable UI components**
   - `components/filter-bar.mjs`：只生成 DOM 与转发点击；筛选状态归调用方所有。项目/任务/交付/素材筛选共用该组件。
   - `components/new-project-form.mjs`：受控新建项目表单，只渲染 name/state 并转发 onNameChange/onCreate。
   - `components/asset-card.mjs`：素材卡片，只渲染真实 asset/引用状态/GetAsset 详情并转发 attach/detach、purpose、详情回调。
   - `components/delivery-detail.mjs`：验收报告详情与人工复核控件；逐项展示 required_outputs/losses/warnings/evidence_refs 与 ReviewRecord 决策、actor、时间、备注；reviewState/notes 与写入回调由工作台注入，view 不直接调用 Host。
   - `media-url.mjs` / `components/media-preview.mjs`：仅以 64 位小写 content hash 经 Tauri convertFileSrc 生成 `autov-media` URL；白名单 MIME 的图片/视频预览组件，无 bridge/不支持类型时不产生假占位。
   - `components/tool-drawer.mjs`：临时工具抽屉（检查/导出/候选）唯一挂载入口；带 dialog 语义、标题与关闭按钮；Escape 优先关闭并回焦 tool.checks/tool.export/tool.candidate 触发按钮，关闭不取消 candidate 预览，不占用右侧选区 Inspector。
   - `local-ai-provider.mjs` / `ai-settings-controller.mjs`：默认关闭的本地 OpenAI 兼容 Provider 合同与设置；仅回环 HTTP、显式保存后启用，未启用不外发；真实模型质量未验收。
   - `assistant-controller.mjs`：显式本地生成状态（idle/generating/ready/applied/failed/empty/stale）与建议结果；仅配置后用户点击才调用 Provider；生成时绑定 stable {sceneId,layerId,revisionId,selectionStart,selectionEnd} 与源文本快照，采用前校验目标/选区/源文本/Revision，否则 stale 不套用到新目标；checkStale 在每次 render 前仅对 state=ready 的待采用建议校验（目标/源文本/Revision 变化即 stale，隐藏旧结果并显示提示；applied 后的候选由 candidate preview 管理，不再因采用改写源文本而被误判 stale）；采用通过 applyText(value,target) 只替换绑定选区或整段文本并 onApplied 触发现有 previewTextRewrite → Host preview_change，不直接写 Revision；目标缺失/错误映射/迟到隔离；支持 rewrite/colloquial/concise/expand 四种动作提示词，均走同一目标绑定与候选链路。 支持自定义指令 instruction/setInstruction/generate("custom")：与快捷动作共用目标/源文本快照与迟到隔离，空/超长指令本地拒绝。
   - `components/project-menu.mjs`：项目名菜单；渲染命名版本、交付摘要、备份 JSON 与关闭按钮，所有 Host 写入/状态仍由工作台回调。
   - `components/script-workspace.mjs`：脚本分镜主内容面（script index + detail 双栏）；索引显示镜头序号、真实 scene.id、时长/图层/口播摘要/局部问题角标；详情只展示当前选中镜头的口播脚本行（按稳定 scene/layer id 选中，aria-pressed）、图层类别数、动画数、进入动画编辑（仅当前镜头）与顺序前移/后移（仅当前镜头，边界禁用）；所有选择/调序经注入回调，不直接写 Revision。原 `storyboard.mjs` 列表实现删除。
   - `components/brief-workspace.mjs`：创作方案主内容面（可编辑 VideoGoalSpec）；标题/描述/fps/画幅/目标时长/受众/风格/旁白/字幕经受控输入回调写入 projectOps.goalDraft；`保存视频目标` 调用 Host `UpdateProjectGoal`（metadata_version CAS，不改 Revision/Composition）；显示 dirty/saving/saved/invalid/failed 状态；“下一步”含查看脚本分镜；全部输入有稳定 focus key。
   - `check-issue-index.mjs`：纯 helper；按稳定 target 的 scene_id 只归属 scene/layer issues，忽略 draft_issues 与其他 scope，返回 {count, worstSeverity}。
   - `components/timeline.mjs`：时间轴真实只读投影，消费 Host `ResolvedTimeline`（不再读取 composition 自行解析 placement/gap）；按 span 五等分刻度、按 duration 等比例 clip、playhead 及 playbackRefs；保留 scene clip 选择、真实 track clip onSelectClip(trackId,clipId) 与未绑定 audio/caption 提示；resolved 未就绪时不渲染该组件（app 显示 loading/error+重试）。
   - `timeline-model.mjs`：`buildTimelineRowsFromResolved` 只把 Host 返回的 placements/gaps/tracks/clips 格式化成显示 row/clip；不再本地计算 placement、gap 或权威 start/duration。
   - `timeline-controller.mjs`：按 projectId:revisionId 缓存 ResolvedTimeline 请求；ensure 只发一次、迟到响应按 epoch/context 隔离、errorKey 本地化、reload 重试、reset 清项目；保证同一 project+revision 重复 render 复用。
   - `components/stage-canvas.mjs`：预览工具条与 canvas；真实 Text/Rect/Image 属性生成 DOM 样式；Image 图层通过注入 mediaUrl(content_hash) 在图层按钮内渲染真实 `img`（src 为受控 autov-media URL、alt 为真实 asset id），无 adapter/不支持类型回退文案占位；图层选择通过 onSelectLayer 回调，不持有状态。
   - `components/transport.mjs`：播放/上一/下一/scrub/timecode 控件；组件只更新本地 timecode 文本并转发播放/寻址回调，真实计时器与 playhead 状态归工作台。
   - `components/brief-inspector.mjs`：Brief 只读面板，由真实 Project goal 投影视频目标参数。
   - `components/timeline-inspector.mjs`：时间轴只读面板，由真实 Composition primary track/placement/tracks 生成；每个 track item 显示稳定 id、scene/asset 来源、start 与 duration 秒；selection.kind=clip 时显示所选片段 track/clip/来源。 选中 clip 时提供受控起始/时长秒输入与“预览时间调整”按钮，previewKind=track-timing 时显示 from→to diff；timing 未提供时保持只读。 另提供素材入点/出点输入、预览素材范围按钮与 range diff。 另提供轨道静音/锁定 checkbox、预览轨道属性按钮与 flags diff。 缺失 audio/caption 时提供添加旁白轨/字幕轨按钮；真实 tracks 逐条提供“删除轨道 {id}”按钮（locked 禁用）。
   - `components/animation-inspector.mjs`：动画 Inspector；分组 section：对象摘要（id/类型/不透明度/变换摘要）、不透明度、变换参数、图层动画、危险操作；真实 layer opacity/transform 与候选值渲染输入/差异；列表展示该 scene 下 target_id 匹配当前 layer 的真实 animations/keyframes，无动画显示缺口；添加属性/结束秒/结束值输入与“预览添加动画”（layer-animation），每个动画有精确 animation id 的“预览移除此动画”（remove-animation）；所有 preview/remove 意图通过回调交回工作台，不直接修改动画事实。
   - `components/scene-duration-inspector.mjs`：受控场景时长编辑器与候选差异。
   - `components/text-inspector.mjs`：受控文本编辑、选区替换入口、改写候选差异；监听 select/keyup/mouseup 上报 selection range；preview/selection 回调交回工作台。
   - `components/candidate-panel.mjs`：高级命令 JSON 收进原生 `<details class="candidate-advanced">`（summary 为“高级：命令 JSON”，默认折叠），内部含候选命令 JSON 文本域与“预览改动”按钮；preview/采用/取消与候选状态由工作台回调和 Host 合同执行。 影响摘要显示真实 changed_objects/affected_scene_ids/warnings 数量（缺失按0）。
   - `components/checks-inspector.mjs`：视频检查面板；消费真实 CheckSnapshot 的 counts/issues/evidence 与 scopes coverage/complete/rule_set_version/input_digest/stale_reason/draft_counts；状态文案按 Host 语义区分 passed / stale / blocking（counts.blocking>0）/ incomplete（complete=false）/ 非阻断问题，不再把未覆盖误报为阻断问题；refresh/locate/revalidate 通过回调交回工作台。
   - `components/export-panel.mjs`：导出预检/继续入口；消费 PreparedExport 的 revision_number/scene_count/duration_ms/empty/draft_count 与 ExportBinding 的 revision_number/ignored_draft_ids，prepare/continue 通过回调交回 Host，reviewDrafts 聚焦既有草稿字段。
   - `components/assistant-drawer.mjs`：助手边界抽屉；新增固定按钮（assistant.pin/unpin，aria-pressed，focus key assistant.pin）与 pinned 类；固定时由 app 放入 editorbody 第四列（宽屏压缩画布、窄屏回退），未固定时保留右下角临时 overlay；manual/close 仍通过回调返回既有 Inspector/触发按钮，不伪造模型结果。 已配置时提供 composer 文本域与“按指令改写”按钮（disabled on generating，focus key assistant.instruction）。
   - `components/workbench-left-pane.mjs`：工作台左栏草稿/恢复提示/场景列表/场景与图层创建入口；所有草稿状态、恢复写入与 preview_change 意图由工作台回调注入；保存失败且 saveErrorKey=drafts.errorConflict 时渲染“刷新草稿”按钮（onRefreshDrafts→draftsController.load），保留当前输入并刷新 Host 草稿序号后可重新保存。
   - `components/workbench-project-bar.mjs`：R4-UI-03 重构后不再渲染重复的项目 `<select>`；顶部为返回我的项目（project.back）+ 唯一项目名 ▾ 菜单入口（project.menu，aria-expanded）+ 项目名下方的 Revision/保存状态分组（projectcrumb-meta）+ 四视图 tabs + left.toggle（aria-expanded/aria-controls，显示左栏/收起左栏）+ 收进 `.projectbar-actions` 的检查/候选/导出/助手入口；工具按钮保留稳定 focus key（tool.checks/tool.candidate/tool.export/assistant.open），所有导航/动作意图由工作台回调注入。
   - `components/app-shell.mjs`：共享品牌 header/语言选择与 rail 导航；active page 与 locale 注入，导航意图通过回调交回工作台；rail 按钮带 `data-icon` token，CSS mask 使用原型 monoline SVG 图标且不改变可访问名称。
   - `components/status-bar.mjs`：全局底部状态栏（role=contentinfo），显示工作区/用户、当前项目名、Revision、位置标签；页面与工作台分支都挂载（R4-UI-09）。
   - `components/feedback-toast.mjs`：全局反馈 toast（role=status、aria-live=polite、aria-atomic），展示交互 feedback 文案并带“关闭提示”按钮（onDismiss→feedback.clear+render）；从中央内容 inline 位置独立，不阻断页面首屏。
   - `pages/settings-page.mjs`：只生成设置页 DOM；workspace/actor/storage/locale 与更新回调由工作台注入，view 不读取全局状态或 Host；本地 AI 默认关闭，configured 时只显示 aiReady 不再同时显示 aiNotConnected；aiScope 注明回环端点需允许 http://tauri.localhost 的 CORS 预检与 POST。
   - `pages/home-page.mjs`：首页最近项目 view；按 Host updatedAtMs 动态排序，对 session lastProjectId 显示“上次编辑”标记，卡片点击通过 onOpenProject 回调回到工作台，不持有领域状态。
   - `pages/projects-page.mjs`：我的项目 view；只接收项目摘要、筛选值和操作回调，展示真实 draftSummary 草稿计数与 resumePosition.view “上次位置”文案；搜索/筛选/新建/改名/复制/归档/备份等写入仍由工作台调用 Host。
   - `pages/delivery-page.mjs`：交付历史 view；只接收真实 AcceptanceReport、范围/状态筛选与详情渲染回调，人工验收写入仍由工作台调用 Host。
   - `pages/jobs-page.mjs`：任务中心 view；只接收真实 ProjectJob/JobResult 状态与取消/详情回调，取消与结果读取仍由工作台调用 Host。
   - `pages/materials-page.mjs`：素材库 view；只接收真实 AssetLibraryEntry、project references、筛选值与回调，搜索/引用/详情写入仍由工作台调用 Host。
   - 详情、stage、Inspector 等由工作台组合；共享逻辑优先放入 pure helper 或 component，而不是复制状态。

## 前后端闭环示例：候选编辑

1. 用户在真实 canvas / 时间轴 / Inspector 选择 scene、layer 或文本片段。
2. UI 调用 `preview_change`，发送真实 scene_id/layer_id、base Revision 与命令。
3. Host 返回 ProposalPreview；UI 只保存预览引用并展示差异，**不升格为 Revision**。
4. 用户点击采用：调用 `adopt_proposal`，携带 expected base/input drafts/idempotency key。
5. 成功后重新读取项目卡片、Revision、草稿与 checks；短期的本地输入保留到 Host 确认后才清理。
6. 取消候选只清候选状态，不删除草稿、不改写已采用 Revision。

当前闭环覆盖：
- `set_layer_text`（含选区替换）
- `set_layer_opacity`
- `set_layer_transform`
- `set_scene_duration`
- `add_scene` / `remove_scene`
- `add_layer`（Text / Rect / 已 attached Image asset）

## 约束

- 示例 HTML 的示范项目、镜头或任务数据不得进入实现；页面只消费 Host 返回的动态数据。
- 未接入的 AI 推理在 UI 明确标注边界，不伪造模型结果。
- Rust 领域写入只经 Host 用例；前端不新增领域表、不改 SQLite，不绕过权限。
- 正式任务完成仍需要真实桌面交互、读屏/焦点测试与验收记录；自动化通过不等于 Base 完成。

## 自动化边界守卫

- `tests/architecture-boundaries.test.mjs` 读取源码断言：components/pages 不出现 `bridge.`、Tauri `invoke(` 或 `__TAURI` 直接访问；DOM `element` 工厂只在共享 `dom.mjs` 定义。该测试与行为测试一起运行，防止后续重构重新把 Host 访问或重复 helper 写回 view。
