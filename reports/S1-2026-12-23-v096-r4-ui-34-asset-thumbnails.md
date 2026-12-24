# R4-UI-34：真实缩略 / 预览接入（部分：资产缩略图）

日期：2026-12-23
基线源提交：`ae73d5b`（capture 时 sourceDirty=true，含 R4-UI-34）

## 结论

- **已完成可做的真实资产缩略图路径**：使用 Host `getAsset` 详情返回的真实 `representation_kind="thumbnail"` representation，而不是伪造 URL/图片。
- **真实 renderer 场景帧 / 视频预览仍未完成**：当前无 preview/frame Host API，`autov` 只有 render 完整 job；renderer 对非 primary 轨道能力也有限。项目卡/场景缩略图继续保留诚实占位，不造图。
- demo workspace 当前 **assets=0 / representations=0**，所以本次无法在 live GUI 看到真实 `<img>` 缩略图；缩略图解析与 DOM 路径由 Node 单测覆盖，live 只验证 0 资产 fallback 未回归。

## 实现

### assets-controller.mjs

- 新增 `thumbnails` state（按 asset_id 的 Map）与 `thumbnailToken` 失效保护
- `loadLibrary()` 成功加载后，对 `image/*` / `video/*` asset 调用既有 `bridge.getAsset({assetId})`
- 只取 `representations.find(r => r.representation_kind === "thumbnail" && typeof r.content_hash === "string")`
- 缓存 `{ content_hash, media_type }`
- 单个 detail 失败不使 library 失败；旧请求由 token + context generation 丢弃
- reset 清空 thumbnails 并失效在途 token

### asset-card.mjs / materials-page.mjs / app.mjs

- `renderMaterialsPage` 接 `thumbnails` map，向 asset card 传 `thumbnail`
- `renderAssetCard`：
  - thumbnail 有 content_hash 且 `mediaUrl(content_hash)` 可用 → 渲染 `<img class="asset-thumbnail" loading="lazy" decoding="async" alt="素材缩略图：{name}">`
  - 移除该视觉区域的 aria-hidden，真实图片可读
  - 否则保持原有 `aria-hidden` 类型色块 fallback（不隐藏真实内容）
- app 将 `assetsController.thumbnails` 注入 materials page
- i18n：`materials.thumbnailAlt` 中英文
- CSS：`.asset-visual.has-thumbnail`、`.asset-thumbnail`（16:9 cover）

## 测试

- assets-controller test：只对 image/video 调 getAsset；只接受 thumbnail kind；音频不调用；无缩略/失败不写 map；reset 清空
- format-components test：真实 thumbnail hash + mediaUrl 渲染 `<img>`；`alt`、lazy、无 aria-hidden；无 thumbnail 保留类型色块
- Node：**248 passed / 0 failed**

## 真机 / 门禁

- demo workspace D4 1280×820 dark，Revision 21
- materials 仍 0 资产，state-panel 空态正常（fallback 未回归）
- 新包已启动：Host 25348 / desktop 7952
- 视觉 gate：144 screenshots = **95 same + 49 minor noise + 0 regression/missing/extra/stateMismatch**，passed=true
- axe after UI34：
  - all60：0 violations / 60 rules / 514 nodes
  - variants48：0 violations / 48 rules / 441 nodes
- 6 组基线保持当前 selection 有效（clip）

## 仍未完成 / 阻塞

- renderer 真实帧预览：无 Host preview/frame 合同；`autov` 只有完整 render，不能假装 UI 已有真实缩略。
- 项目卡/场景镜头卡尚未接入真实渲染帧。
- 本次 demo 0 资产，无真实缩略图 live screenshot；需要授权本地 import 或提供带 thumbnail representation 的测试 fixture 才能补 live evidence。
- 单测不替代真机渲染预览验收；R4-UI-34 保留为部分完成，不标记整个任务验收。

## 检查 / 构建

- Node 248 passed，OpenSpec strict 8 expected（提交前运行）
- 未改 Rust；既有 Rust 391 / 2 ignored
- desktop rebuild 5m06s
- zip **26,162,158 bytes**
- SHA-256 `b8b5767d50b359a5f6faada661058d7214f879cd8b829a32ef4b4385a279f5d6`
- `target/ui34-visual-diff/diff/summary.json`

## 2026-12-24 live `<img>` 证据补齐

用户通过受信终端 CONFIRM 导入合成 PNG fixture（asset `asset-28b8204a4f76dd3c7ea98eb2`）后，真机素材库实际渲染：

- `img.asset-thumbnail`，complete=true，naturalWidth=160，naturalHeight=90
- src `http://autov-media.localhost/8f67a36976d2dee25080f21f7c188dfd49f7d41d3254fb8d95b3f4a8ae650fc9`（asset 的真实 thumbnail content hash）
- alt `素材缩略图：trusted-import-fixture.png`
- 视觉容器 `asset-visual image has-thumbnail`，aria-hidden 移除

因此 R4-UI-34 的“真实资产缩略图”路径不再只有单测；剩余阻塞仅为真实 renderer 场景帧 / 项目缩略图 preview/frame 合同。
