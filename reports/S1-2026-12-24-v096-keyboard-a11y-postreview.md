# 真实 Tauri 自动键盘可达性复验（post-review）

日期：2026-12-24

## 结果

- 28 cases（D4 1280×820 / D6 960×640 × dark/light × 6 page + 4 view，减去重复组合）
- 全部通过：focusables=1170、tabStops=1170、interactiveUnnamed=0、focus-visible missing 0、outline missing 0、unreached 0
- A11y tree landmarks/headings 正常，所有交互元素有可访问名

## 审计器修复（非产品回归）

- 原脚本固定一次性收集 focusables 节点，真实 PreviewFrame 异步 settle/render 后旧节点脱离 DOM → indexOf=-1 → 误报 tabStops 0。
- 修复：每步 Tab 后重新查询当前 focusables；扫描前等待 preview loading 标记消失；同时按浏览器行为排除 closed details 内容（原来把 44 个隐藏 details 按钮误当 focusable）。
- 未改产品 UI，仅修审计器，复验 28/28 通过。

## 证据

- reports/evidence/2026-12-24-v096-keyboard-a11y-postreview/summary.json

## 边界

- 自动键盘审计不等于完整人工读屏/键盘端到端验收；未完成人工屏幕阅读器审阅。
- 斧类 0 violations / 174 color-contrast incomplete 仍需人工复核。
