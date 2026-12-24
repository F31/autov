# 预览帧 GC 失效恢复（2026-12-24）

## 背景

PreviewFrame 是 presentation-only 派生 Artifact，不在 GC retention roots（`candidate_artifacts`）。controller 之前缓存 ready URL，GC 删除 blob 后仍显示已解码的页面内旧图/或 broken img，且不会自动恢复。

## 实现

- `preview-frame-controller.mjs`
  - `reportMediaError(query)`：ready 的 `<img>` error 时清该缓存、re-request。若未收到 load 又 error，则变成 `failed/reason=media`（显示现有近似 fallback/重试按钮），不无限自动重试。
  - `reportMediaLoad(query)`：img `load` 后才清除“可重试一次”标记。
  - `invalidateReady()`：清除所有 ready preview entries（保留 loading），并触发 render；供外部 content GC 后回焦重新取当前帧。
- `app.mjs`
  - `focus` 事件（用户从终端跑完 GC 切回 app）→ `previewFrameController.invalidateReady()`
  - 注入 `reportPreviewFrameError` / `reportPreviewFrameLoaded` 到 stage 与 storyboard。
- `stage-canvas.mjs` / `script-workspace.mjs`
  - 真实帧 img 挂 `error`/`load` 回调（stage + 选中的 storyboard 卡）。
- `media_protocol.rs`
  - 图片 blob 响应 `Cache-Control: private, no-store`（视频保持 max-age=3600），避免 GC 后 WebView 内存缓存掩盖缺失图片、阻止 img error。

## 验证

- Node **278 passed / 0 failed**（新增 media error 重试上限/load 清除/invalidateReady/事件测试）
- desktop build **5m24s**；zip **26,228,263 bytes** SHA-256 `6caa9fc9e0a4ae49a17a1de80fb6804a72bc89589652deb334940a98e05b8585`
- 真机（demo workspace）：
  - 初始 7.8s timeline ready frame `data-status=framePlayhead`，img 1280×720
  - `host_request preview_content_gc` 返回 preview_hash `42e45c0e…`，候选 blobs 3 且含当前 preview hash `4cc857…`；`execute_content_gc` 被拒：`authorization_required`（本通道无审批授权）。**未执行真实 GC**。
  - 事后备份 demo `.autov` 到 `target/ui-gc-demo-autov-backup`。手动删除特定 blob `…/blobs/4cc857…`（仅模拟 GC 删除派生 blob 结果），blob 缺失；
  - 派发 `window focus` 后：`frameLoadingPlayhead`（“正在生成当前时间帧…”）→ 新 preview job → `framePlayhead`（“真实渲染帧 · 当前时间”）
  - blob 被重新写回 **8972 bytes**，img natural 1280×720；无需重启 app
  - 期间 project head/aggregate 保持 v25（preview 不改项目事实）
- 初次删 blob 后仅切 animation→timeline 时，因为 WebView 内存缓存旧图不 error；已用 image no-store + focus invalidateReady 覆盖。img error 自动重试路径由单测验证，未在真机触发。

## 限制

- 真正 Host GC 执行需走受信本地审批 channel（未对 UI/本会话公开）；本轮只能以 blob 删除模拟其删除结果。未验证 GC 后的 job 事件/其他 artifact 类型。
- `media_protocol` 的图像 no-store 会减少 WebView 图片缓存；属于本地方案正确性折中，视频仍 max-age=3600。
- 视觉 gate 仍 blocked（1d06132 gate3：9 regressions）；axe 0 violations / 174 incomplete。
- 字体注册表、0-layer scene playhead 帧、动画/分镜 playhead 映射仍未做。
