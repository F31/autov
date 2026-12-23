# R4-UI-30：axe incomplete 收敛

日期：2026-12-23
基线源提交：`2a74577`（capture 时 sourceDirty=true，含随后提交的 R4-UI-30）

## 结论

- 最终全量 axe：**60 captures，0 violations，60 incomplete 规则，526 incomplete nodes**
- D4 主 10 状态：**0 violations，10 incomplete，78 nodes**
- variants 48 状态：**0 violations，48 incomplete，453 nodes**
- 不把 incomplete 改为 pass；未宣称完整 WCAG 合规
- 本轮真实发现并修复了一项对比度 violation：**选中图层 `.layer-tree-kind` 4.36 → 6.84**

## 真实发现的低对比修复

选中图层行时 `.layer-tree-kind` 继承 `--muted` #8993a5，落在选中背景（合成后 #2a2e3c）只有 **4.36**，标准 4.5 未达。

```css
.layer-tree-kind { color: var(--sub); }
```

修复后同一背景 #b0b9c9 对比 **6.84**；全量 axe violations 回到 **0**。

> 说明：首次 UI30 审计（选中的文本层状态）发现 6 个 viewport 的 `.layer-tree-kind` violations；修复后重跑全部为 0。

## 最终 incomplete 分布

| 范围 | gradient | short text | icon glyph | partially obscured | nodes |
|---|---:|---:|---:|---:|---:|
| all 60 | 400 | 60 | 48 | 18 | **526** |
| D4 主10 | 57 | 10 | 8 | 3 | **78** |
| variants 48 | 315 | 48 | 72 | 18 | **453** |

对比 UI27 审计（all60 = 514 nodes；D4 = 76）：
- gradient、short、icon 数量相同（400/60/48）
- obscured +12：当前选区是文本层，storyboard 的 Inspector 新增 2 个 textarea ×6 viewport；这是之前选区状态下没有呈现的节点（同一 UI），不是新增组件
- 本轮没有通过藏元素减少 incomplete；`aria-hidden` 对 axe 的可见文字 color-contrast 判定不起作用

## 手动对比核算（真实 CSS token / gradient stops）

| 区域（前景 / 背景） | 最差比值 | 结论 |
|---|---:|---|
| dark project card text/sub/accent | 12.95 / 7.48 / 7.98 | 达 AA |
| light project card text/sub/accent | 14.10 / 6.84 / 6.11 | 达 AA |
| dark home hero text/sub/accent | 13.02 / 7.52 / 8.03 | 达 AA |
| light home hero text/sub/accent | 11.60 / 5.63 / 5.03 | 达 AA |
| dark canvas h2/p/preview layer | 12.19 / 7.55 / 12.49 | 达 AA |
| dark shot layer text | 12.27 | 达 AA |
| dark shot-empty | 4.81（最差 stop） | 刚好达 AA |
| light shot-empty #b0b9c9 | 7.54 | 达 AA |
| dark assistant drawer sub | 7.48 | 达 AA |
| dark menu panel sub/accent | 7.18 / 7.67 | 达 AA |
| dark projectbar sub/text | 8.37 / 14.48 | 达 AA |
| light projectbar sub/text | 6.84 / 14.10 | 达 AA |
| brand `.mark` ink dark/light | 6.05 / 7.10 | 达 AA（另设 aria-hidden，避免“映”重复读出） |
| project cover initial #cdd9ff | 8.92 | 达 AA |
| icon glyphs project-back / history | 8.37 dark / 6.84 light | 达非文本对比；按钮有 aria-label |

这些是按 CSS gradient stops 的保守计算，不是屏幕像素采样；不把计算结果写成 axe pass。

### 其余真实 DOM 核验

- `.brief-description`（D4）：648.7×82，solid #14181f；5 点 `elementFromPoint` 全部命中 textarea 自身
- D4 storyboard 的两个 Inspector textarea：267×96，solid #14181f；5 点全部命中自身
- 所以 `partially obscured` 未证实真实遮挡；axe 仍保持 incomplete，未当 pass
- `.mark` 与撤销/回退/重做箭头是装饰字形，本轮加 `aria-hidden`（可访问名称仍由 h1 / aria-label 提供）；axe 对可见文字仍然报 incomplete，因此没有计入 reduction
- 未改“已确认通过”的既有手动项；剩余 gradient 仍归为“工具无法判定 + 已人工算分”，不是 axe pass

## 产物

- `reports/ui-audits/2026-12-23-r4-axe/after-ui30-all-axe.json`（60 captures）
- `reports/ui-audits/2026-12-23-r4-axe/after-ui30-variants-axe.json`（48 captures）
- 基线 matrix / variants 已重拍（layer-tree-kind 颜色变化；无 modal/preview 状态）
- `after-ui30-*` 使用 capture 顶层 `violations[]` / `incomplete[]` / `incomplete[].nodes[]` 统计

## 检查 / 构建

- Node **244 passed / 0 failed**
- OpenSpec strict **8 passed**
- 未改 Rust；既有 Rust 391 / 2 ignored 不回退
- desktop rebuild 6m18s；zip **26,157,153 bytes**
- SHA-256 `0910f2cfbeaf7be50f1ea57796a0997476acfddaf48772a369659bfaee3c3bec`
- 当前运行 Host 46824 / desktop 19788
- 后续：R4-UI-31 键盘/读屏专项 → R4-UI-32 视觉 diff 门禁
