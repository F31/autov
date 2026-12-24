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

## 2026-12-24 15:xx 根因诊断（未提交修复）

- 手动定位 checks-open 1920×1277：`:focus-visible` 环在自动聚焦的 tool.close 上随 CDP 输入模态随机显示。用真实 Tab + Shift+Tab 强制显示后，与 baseline 的 718px 差缩到 27px。
- 剩余 27px 是 drawer 自定义 8px scrollbar thumb 的 1px 竖线（x≈1891, y94–120），15s 延时截图完全相同（不随时间收敛），属渲染抖动而非焦点。
- 给 capture 增加 `ensureKeyboardFocusRing` 后重拍并 gate4：**18 regressions / 147 same / 21 noise**，projects-list 底部 1px 横线 1846px 也重现；更差，已回退脚本与基线（保留 1d06132 gate3 的 9 regressions 状态）。
- 结论：不要接受该规则。下一方案：capture-only 隐藏/固定 scrollbar（需重拍并记录差异），或对“1px border/scrollbar 抖动”做最小 per-screenshot allowlist，不能放宽全局阈值。
- 当前 git 基线回到 1d06132；gate4 输出在 target/ui-postreview-visual-diff4（未提交）。

## 2026-12-24 15:xx gate5（capture-only scrollbar 隐藏 + 焦点确定化）

- 在 capture 注入 #__autov-visual-capture-style 隐藏 ::-webkit-scrollbar，并恢复 Tab/Shift+Tab ensureKeyboardFocusRing。
- 重拍 186 张并 gate5：**11 regressions / 148 same / 27 noise / 0 missing/extra/stateMismatch**。
- 残留：projects 底边 1px 横线 sig 1795/1852，storyboard 边框 sig 206/236，overlay/fault 若干 27–31px 线。
- 隐藏 scrollbar 未消除 27px 线 → 根因不是单纯 scrollbar；仍在 WebView2 合成/抗锯齿或 focus/边框绘制。该规则更差，已回退脚本与基线到 1d06132（gate3：9 regressions）。
- 下一步候选：停用全屏像素 gate 直至渲染稳定，或改成语义/区域 diff；不要放宽阈值或塞 allowlist。
