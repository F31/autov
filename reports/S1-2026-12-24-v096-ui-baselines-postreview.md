# Tauri 基线重拍与视觉 gate 复验（post-review）

日期：2026-12-24 范围：b454f8b 工作台 + 真实 preview 字体/帧

## 完成

- 6 组官方基线全部以真实 Tauri/WebView2 重拍（demo workspace，新包）：
  - workbench 6、matrix 60、variants 84、overlays 24、faults 6、fault-export 6 = **186 张**
  - 新增 states：light-projects/materials/jobs/delivery/settings、projects-list、candidate-open
- `scripts/capture-ui-baseline.mjs` 捕获前等待：
  1. preview loading 标记消失（最多 15s；真实帧 ready/明确 fallback），避免 loading/ready 竞态
  2. 所有有限 CSS 动画完成（最多 3s；无限 spinner 保留），避免背景窗口动画节流导致半透明入场帧
- `node --check scripts/capture-ui-baseline.mjs` 通过

## gate 结果（未通过，阻塞验收）

- gate1（同一页面连续 capture）：186 / 11 regressions / 0 missing/extra/stateMismatch
- gate2（重启 demo 清状态）：186 / 12 regressions（集合变化）
- gate3（加入动画等待并重拍 baseline）：186 / 9 regressions / 149 same / 28 minorNoise / 0 missing/extra/stateMismatch
  - workbench D5-1100x800 (sig37 bbox 239 503 807 637)
  - matrix D1-projects-1920x1277 (sig1787 bbox 66 1249 1912 1250)
  - overlays 6 张（checks/export/project-menu 的 1px 竖线/按钮边缘，sig27）
  - fault-export 2 张（余同 1px 竖线 sig27）
- 两次独立 capture 之间也有 9–15 张字节差异；diff 位置在按钮/边框/底部线，颜色差（max 24–51），不是真实帧或布局变化。
- **结论：第 2 项视觉门禁仍 blocked，不宣称通过；未提高阈值、未添加 allowlist、未伪造同 sha。**
- 最后 summary：`target/ui-postreview-visual-diff3/diff/summary.json`

## 剩余

- 需定位 WebView2 CDP 像素级抖动根因（候选：`is-entering` overlay 动画在背景窗口未推进/部分合成、1px subpixel 抗锯齿、GPU 合成非确定）；可考虑启用 `prefers-reduced-motion` 的捕获模式或固定动画终态 `getAnimations().finish()` 后再截图，但不得放宽真实 UI 回归。
- **axe/a11y 未重跑**（本轮被 gate 稳定性阻塞）。
- 真正 playhead 帧映射、GC 预览缓存失效、字体注册表仍未完成。
