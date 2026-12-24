# 预览帧策略解析收口（view policy）

日期：2026-12-24 后续

## 背景

`app.mjs` 在 timeline playhead 适配后出现了按 view 的 `if (context.view === ...)`、`playheadTarget ? ... : sceneStart`、空场景条件等分支，继续加 view 会堆叠难维护。

## 重构

- 新纯模块 `apps/workbench/src/preview-frame-target.mjs`
  - `PREVIEW_FRAME_MODES = { SHOT_START, PLAYHEAD }`
  - 策略表 `VIEW_STRATEGIES = { animation: shotStart, storyboard: shotStart, timeline: timelinePlayhead }`
  - `resolvePreviewFrameTarget(input)` 返回 `{scene, sceneId, frameIndex, fps, mode}` 或 null
  - timeline：resolved Timeline 的 revision 匹配时用 `playheadPreviewFrameTarget`；不匹配或 gap 回退 `shotStart`（诚实镜头起始，不发明当前帧）
  - animation/storyboard：明确注册为 selected-shot start
  - brief/未知 view：null
  - 0-layer scene：仅 PLAYHEAD 模式允许背景帧；shot-start 模式保持空场景状态
- `app.mjs`：移除本地 `playheadTarget/playheadScene/previewFrameAtPlayhead/previewScene` 条件链，改为消费 `resolvePreviewFrameTarget`；根据 `previewTarget.mode` 设 `previewFrameAtPlayhead`，用 `previewTarget.scene` 做 stageScene
- 新增 `tests/preview-frame-target.test.mjs`：3 组策略/回退/空场景测试

## 验证

- Node：**281 passed**（新增 3 个策略模块测试）
- 真机（demo）重构后：
  - timeline 2.5s（0-layer 镜头2）→ `framePlayhead`，帧 75，img 1280×720
  - switch animation + 新文本 → `stage.previewStatus.frame`、文案“真实渲染帧 · 镜头起始”、alt“所选镜头的起始真实帧”、img 1280×720、plan frame150
  - 行为与重构前一致；timeline 当前时间与 animation 镜头起始语义互不串
- desktop build **4m46s**；zip **26,242,797 bytes** SHA-256 `f5c30cf78f86e7fefbe812912d3eaaa78327131db40c9574f434269d4131dcb2`
- fmt/diff check 通过

## 边界

- animation/storyboard 仍不跟随 playhead：它们是 shot-start 策略；目前无各自权威 timeline mapping（不在本轮新造语义）
- 视觉 gate 仍 blocked（1d06132 gate3：9 regressions）
- axe 0 violations / 174 incomplete；完整人工键盘读屏未验收
- GC execute 仍缺受信本地审批 channel；现以删除 blob 模拟
