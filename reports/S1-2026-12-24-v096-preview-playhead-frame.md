# 真实 playhead 预览帧映射（timeline views）

日期：2026-12-24

## 实现

- `preview-requests.mjs` 新增 `playheadPreviewFrameTarget({resolvedTimeline, playheadMs, fps})`
  - 只使用 Host `ResolvedTimelineView.primary_scene_track.placements` 的权威 start/end（半开区间）
  - 返回 `{sceneId, frameIndex, fps}`；`frameIndex = floor(seconds * fps.num/fps.den)` 并 clamp 到该 placement 帧范围
  - gap / 缺失 placements / 非法 playhead 返回 null
- `app.mjs`：
  - timeline 视图且 `timelineController.resolved.revision_id === current revision_id` 时使用 playhead target；resolved 过期/未加载回退原有镜头起始
  - `previewScene` = playhead 所在 scene；`stageScene` 在 timeline 下使用该 scene（近似/真实画布与当前时间一致）
  - 其他 view（storyboard/animation）仍用所选镜头起始帧（保持既有“镜头起始”标签）
  - `onScrub` 之后 140ms debounce 调用 render，避免每次 slider input 都起 preview Job；拖完/停顿后更新真实帧
  - `playback.isPlaying` 时返回 null（中性 approx），不在 250ms tick 上起 preview Job；`stop()` 原有 render 在暂停后取精确当前帧
- `stage-canvas.mjs` / `i18n.mjs`：
  - 新增 `previewFrameAtPlayhead` 模式与键：`stage.previewStatus.framePlayhead`（真实渲染帧 · 当前时间）、`stage.previewStatus.frameLoadingPlayhead`、`stage.frameAltPlayhead`
  - 默认仍是镜头起始标签

## 验证（Tauri + demo）

- Node **277 passed / 0 failed**（新增 playhead pure function 测试，stage playhead 标签/alt 测试）
- 构建：desktop 5m10s；zip **26,226,663 bytes** SHA-256 `3117e4c30dca4384ce1afe8f8301be97f359f4023635671ca45d962c85992c3e`
- resume 7.8s timeline：
  - stage `data-status=stage.previewStatus.framePlayhead` / badge“真实渲染帧 · 当前时间”
  - `img.stage-frame` 1280×720，alt“当前播放位置的真实渲染帧”
  - Host plan `plan-ba36…` frame_range first_frame **234**（7.8s×30）
  - 早先 7.5s → plan `plan-25a5…` frame **225**（非 shot-start 150），证明不是同 PNG hash 误判
- slider 7.5→7.8 后：input 后约 300ms 已是 `frameLoadingPlayhead`，随后 `framePlayhead`；Host 最新 plan frame **234**，证明 onScrub 的 140ms debounce 生效
- Play/Pause（30fps）：
  - 7.8s Play → 900ms 后 slider 8.6、`data-status=stage.previewStatus.approx`、无 stage-frame（播放中不逐 tick 请求）
  - Pause → loadingPlayhead → framePlayhead，img ready
  - 新 preview plan `plan-7b66…` frame **256**（实际 8.55s×30；UI 四舍五入显示 8.6）
  - 播放期间没有每 250ms 产生 preview plan（DB preview plans 3 个：225/234/256）
- project head/aggregate 保持 **rev-c2ec…25 / 25**（preview 不写项目事实）

## 限制 / 未完成

- timeline 连续播放仍显示近似预览（无逐 tick 真实帧，性能边界）；暂停/拖动后恢复精确当前帧
- placement 中 0 layer scene 原被空场景守卫跳过；后续已修复（见下文）
- animation/storyboard 没实现 playhead 映射，只保留诚实“镜头起始”标签
- 视觉 gate 仍 blocked（1d06132 gate3：9 regressions），axe 仍 0 violations / 174 incomplete（见 a11y 报告）
- GC 后预览缓存失效、字体注册表仍未做

## 2026-12-24 后续：0-layer scene playhead 真实帧

- timeline playhead 模式不再用 layers===0 跳过：空场景仍有合法背景帧；非-playhead 模式保持旧守卫。
- 真机 2.5s（镜头2，0层）→ frameLoadingPlayhead → framePlayhead，img 1280×720，空态文案消失。
- Host preview plan frame_range first_frame **75**（2.5×30）。
- desktop build 4m59s；zip **26,241,711 bytes** SHA-256 22e546523eb63482820f102d2e0bd5318f09a00179b997f4101ee709e75b99d；Node 278 passed。
