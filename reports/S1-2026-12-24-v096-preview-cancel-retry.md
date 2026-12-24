# 预览帧语义纠偏 + 取消/重试（2026-12-24）

按审查建议顺序处理 #2/#3。

## 1. 真实帧标签纠偏（当前未实现 playhead 映射）

现状：`scenePreviewFrameTarget` 只取所选镜头的 primary placement 起始帧；当前动画视图的 `playheadMs` 是场景时长拼接，并不对应 primary placement，不能直接当帧索引（T03 / 未 placement scene 会越界或错场景）。在完整 playhead→scene→local frame 映射设计前，至少不误导用户：

- `stage.previewStatus.frame`：`真实渲染帧` → **`真实渲染帧 · 镜头起始`**
- `stage.previewStatus.frameLoading`：`正在生成真实帧…` → `正在生成镜头起始帧…`
- `stage.frameAlt`：`所选镜头的真实渲染帧` → **`所选镜头的起始真实帧`**
- `scriptWorkspace.frame` / `frameLoading` 同步标明“镜头起始”
- 未改任何帧计算逻辑，不声称 current-playhead preview 已支持
- 后续真正 playhead 帧需要：timeline resolved placements → 当前全局时间 → 所在 scene/local frame → Host frame index；在处理前仍需保留当前“镜头起始帧”标签

## 2. Job 取消 + 重试

### controller

- `cancelEntry(entry)`：best-effort 调 `bridge.cancelJob({ jobId })`，`cancelRequested` 防重复，未提供 cancelJob 时不抛错
- 调用点：
  - `previewFrame` 返回后 entry 已过期（reset/project switch）→ cancelJob
  - `getJobResult` 返回后 entry 已过期 → cancelJob
  - 超时 `poll+1>=maxPolls` 或 `now-startedAt>=timeoutMs` → cancelJob + timeout（不静默继续）
  - 轮询异常（phase=job）→ cancelJob
  - `reset()` → 对 loading entries 发 cancelJob 再清空；若 start 响应在 reset 后才回来，started 返回后仍会 cancel
- `retry()` 现即使新 entry 为 loading 也 render 一次（用户点击后能看到“正在生成…”而不是继续显示旧 fallback）

### UI

- `renderStageCanvas` 增加 `onRetryPreviewFrame`
- 只有在 `timeout` 或 failed（非 unsupported/fonts 中性回退）时显示 `button.preview-retry`：`重试真实帧` / `Retry real frame`
- `app.mjs` 传入：用当前 `previewFrameEntry` 的 revision/frame/fps 调 `previewFrameController.retry`
- 中性 `unsupported/fonts` 不回退为错误按钮；正常 frame/loading 不显示

### 测试

- timeout：断言 cancelJob(job-1) 被调用
- reset 后迟到 `previewFrame` 响应：断言 cancelJob(job-1)
- project switch 后迟到结果：断言 cancelJob(job-1)
- stage timeout：retry 按钮存在并触发 onRetry

Node：**276 passed / 0 failed**

## 3. 构建 / 真机

- desktop rebuild **4m57s**（无 Rust/host 变更；沿用 protocol21 host + fonts context 4 个系统字体）
- zip **26,225,428 bytes**，SHA-256 `0e682da17c00e59b02f7b94c69063ba265108c51414c6cc29857674176a41743`
- 新包启动 T:\ws：resume 在“新文本”场景，直接出现 `img.stage-frame`：
  - naturalWidth 1280 / naturalHeight 720
  - src `http://autov-media.localhost/4cc8571014251c98dd4b9c6c5702d5566742490e8e2ebf52ac7e8cf27938018d`
  - Badge **真实渲染帧 · 镜头起始**
  - alt **所选镜头的起始真实帧**
  - 无 retry 按钮（ready 状态）
- head/aggregate 仍 rev-c2ec…25 / 25（预览不改项目事实）
- 未在真机触发 timeout/retry 按钮（单元测试覆盖取消、过期丢弃、重试状态机）

## 4. 仍未完成

- 真正跟随 playhead 的帧映射（需要 resolved timeline placements 语义设计/实现）
- 官方 Tauri 视觉基线仍未重拍；新真实帧 + 文案会改变多张基线
- a11y/axe 未重跑（本轮仅标签/可选 retry 按钮/controller）
- GC 后预览缓存失效

## 后续（2026-12-24 16:xx）：timeline playhead 帧映射

[真实 playhead 预览帧映射](S1-2026-12-24-v096-preview-playhead-frame.md) 已实现：timeline 用 Host resolved placement 定位当前 scene/frame（7.5s→225、7.8s→234、暂停8.55s→256），scrub 140ms debounce；播放中 approx，暂停恢复精确帧。
