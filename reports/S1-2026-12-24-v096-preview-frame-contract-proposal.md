# 真实预览帧合同方案评审（2026-12-24）

## 背景 / 现状

R4-UI-34 的真实 renderer 场景帧预览仍阻塞：当前 Host 无 preview/frame 合同；`autov` CLI 只有完整 render job。`compile_production_with_packs` 会生成完整 RenderSpec + render/encode 两节点 Plan，并要求生产字体输入；`ProjectCard` 仅带 project/draft_summary/resume_position/writable，不含 render artifact，无法零合同给项目卡接真实缩略。

已做部分：素材卡使用 Host `getAsset` 的真实 `thumbnail` representation（commit `e166f4c`），不涉及 renderer 预览。

## 需遵守的设计约束

- 预览与最终生产共享 IR、时间解析、渲染语义；不能另造简化/伪造渲染语义。
- 近似 UI 预览需明确标识，并**提供实际渲染预览帧入口**。
- 不因预览创建正式 Revision、不替代交付/验收；本地预览副作用应可丢弃/可缓存。
- 不支持的非 primary 轨道必须明确报告，不静默跳过成“成功”。
- 不把 CPU 重渲染放入长阻塞 Host 请求之外的无界同步路径；资源、取消、并发需要合同。

## 方案比较

| 方案 | 做法 | 优点 | 风险 / 代价 |
|---|---|---|---|
| A. 预览 Job + 单帧 RenderSpec（**推荐评估**） | 新增预览请求/宿主操作，用现有 Compiler/Renderer 生成 1 帧 PNG，写 content-addressed 派生 Blob，再以 ArtifactView/preview 描述返回 | 复用 Job 状态/取消/有界资源；与最终生产语义一致；可未来做缓存 | 需要 spec/合同与持久化选择；首次渲染仍不是瞬时；要设计不进入交付的 Artifact 语义 |
| B. 同步 HostRequest `RenderPreviewFrame` | 请求内直接 Compiler→renderer 1 帧→返回 content_hash | 改动面可能较小，UI 易用 | Host 请求长时间阻塞、取消/资源水位难；易绕开 Job 记账；不建议无架构批准直接做 |
| C. UI 只对已有 render MP4 做 `<video>` seek/canvas | 用已存在的成片 Artifact 在 WebView seek 后截帧 | 不改 Host | 只适用于已导出成功 Revision；不能覆盖当前未采用/未渲染版本；媒体解码成本；不是通用预览合同，只能 stopgap |

建议：先做 **A 的设计/合同**，不直接实现 B。若只需要把已有成功渲染产物当“成片预览”，C 可作为 UI 局部功能，但不能算 R4-UI-34 的场景帧缩略解锁。

## 推荐的最小切片（待批准后才写代码）

1. 新预览请求明确：`revision_id`（必须固定，避免迟到）、`playhead_ms` 或 frame index、max width/height、预览 purpose；不接收任意路径/字体。
2. 由 Host 决定用已注册字体与当前 RenderSpec；仍走 `resolve_primary_timeline` 与现有 Compiler/Renderer 单帧（不另算时间）。
3. 1 帧只写 staging → 受控派生 Blob；不创建新 Revision，不修改 head，不作为交付 Artifact。
4. 结果返回 content hash + width/height + 实际 frame index + `unsupported_tracks`/warnings（明确失败或明确受限）。
5. 并发/取消/重复请求：固定 revision+frame 的摘要键避免重复；不改变任何项目事实。
6. UI：project/scene 卡只在 Host 给出真实帧/hash 时替换首字/类型占位；失败保持旧占位并显示原因，不伪造图片。
7. 验收：当前项目含 unsupported 轨道时明确拒绝；muted audio/空轨按现有规则跳过；可定位真实帧并核对 metadata；无 Revision 变化；axe/视觉 gate 回归。

## 未决定问题（需要产品/架构确认）

- 预览是否必须作为 Job（A）还是允许同步请求（B）；若 A，Job 是否进入 job 列表/历史、是否需要显式取消与进度。
- 字段命名、协议版本升级、Artifact kind 选择（是否复用 Thumbnail）与缓存失效策略。
- 预览分辨率/fps 上限、单帧超时、资源水位；字体选择与注册来源。
- “实际预览帧”只在显式按钮触发，还是选中/切换时自动生成（性能与打扰）。

在以上合同与 ADR 未批准前，不实现新 Host 请求、不修改 Renderer/Job 行为、不接假帧。
