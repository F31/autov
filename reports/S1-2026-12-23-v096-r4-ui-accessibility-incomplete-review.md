# V0.9.6 R4 UI 可访问性 incomplete 复核

> **范围纠正（2026-12-23）**：用户指出移动端从未设计/批准。M1–M3 移动基线、移动专属 CSS（单列恢复/jobs 行/底部导航）与对应专用报告已回退移除；本页中 mobile/M1–M3 段落仅为撤回前历史记录，**不作为当前验收依据**。见 [范围纠正报告](S1-2026-12-23-v096-r4-ui-scope-correction.md)。


日期：2026-12-23
依据：axe-core 4.10.2，D4 全 19 状态 / M2 主 10 状态；详细节点数据在 `reports/ui-audits/2026-12-23-r4-axe/after-*.json`

## 1. 复核前后

| 范围 | 修复前 violations | 修复后 violations | 修复前 incomplete | 修复后 incomplete |
|---|---:|---:|---:|---:|
| D4 全 19 状态 | 41 instances / 18 states | **0** | 23 instances（187 nodes） | 19 instances（182 nodes） |
| M2 主 10 状态 | n/a | **0** | 14 instances（167 nodes） | 10 instances（162 nodes） |

修复前 incomplete 中还有 4 instances / 5 nodes 为 **aria-prohibited-attr**：

- `.project-filters` 是带 aria-label 的 div 但没有角色
- 修：`createFilterBar` 增加 `role="group"`
- 修后 D4/M2 的 aria-prohibited-attr incomplete 均清零
- 新增回归断言 `bar.getAttribute("role") === "group"`

## 2. 修复后剩余 incomplete（全部 color-contrast）

按 axe 的 reason 分组（同节点在多状态重复计数）：

| reason | D4 instances nodes | M2 nodes |
|---|---:|---:|
| background gradient | 127 | 134 |
| content only non-text characters（图标字形） | 33 | 12 |
| text too short（`.mark` 单字“映”） | 19 | 10 |
| partially obscured | 3 | 2 |
| unable to determine contrast ratio | 0 | 4 |

D4 去重后 82 个 target，M2 去重后 140 个 target。

### 复核判断

- **已确认并修复**：aria-prohibited-attr（filter bar role=group）。
- **gradient**：axe 对 CSS gradient 背景不自动判定；涉及 home hero、project cards、canvas、shot preview、menu、assistant drawer 等。这是自动工具限制，不等于通过；仍需渲染后人工/像素级对比度复核。
- **非文本字形**：`.project-back`、`撤销`、`重做` 三个图标按钮都有 aria-label；axe 不自动测字形对比度。无 aria 命名问题，但颜色对比仍需人工看。
- **短文本**：`.mark` 只有单字“映”，axe 不推断。需人工看 logo 对比。
- **partial obscure / unable**：`.brief-description`、`.code-field`、M2 `.jobs.detail...` 按钮和 M2 jobs 行。未确认是否实际遮挡/低对比，不能当作通过。

## 3. 本轮结论

- 自动 axe **violations 仍为 0**（filter-bar role 修复后复验）
- incomplete 数量从 D4 23→19、M2 14→10，剩余均为需要人工视觉/像素级确认的 color-contrast 项目
- **未宣称完整 WCAG 合规**；未把 incomplete 改判为 pass
- 基线截图不受本 DOM-role-only 修复影响（无视觉变化）

## 4. 复现

```powershell
node scripts/capture-ui-baseline.mjs --port 9333 --preset desktop --viewports D4 `
  --states extended --axe target/axe.min.js --out target/ui-audit-incomplete-d4-final
node scripts/capture-ui-baseline.mjs --port 9333 --preset mobile --viewports M2 `
  --states all --axe target/axe.min.js --out target/ui-audit-incomplete-m2-final
```

## 5. 产物

- `reports/ui-audits/2026-12-23-r4-axe/after-d4-axe.json`（含完整 incomplete nodes/check data）
- `reports/ui-audits/2026-12-23-r4-axe/after-m2-axe.json`
- [可访问性审计报告](S1-2026-12-23-v096-r4-ui-accessibility-audit.md)

## 后续：手动对比复核（2026-12-23）

见 [手动对比复核](S1-2026-12-23-v096-r4-ui-accessibility-manual-contrast.md)：按 CSS gradient stops 计算主要前景/背景，发现 light storyboard `.shot-empty` 2.42–2.79，已修 `body.light .scene-shot-thumb .shot-empty {color:#b0b9c9}` → 7.54–8.68；新增 light-storyboard / light-animation 变体后 D4 8 状态 axe 0 violations。obscured/unable 与其它 gradient 仍未逐项确定。

## 后续：M2 jobs 行修复与 obscured 实测（2026-12-23）

- M2 `.delivery-row` 修复前仍 3 列：h3 / p 多个 width=0，详情按钮 21×136，导致 axe unable x4 + obscured x1。
- 修：≤700px `.delivery-row` 单列（grid-template-columns:minmax(0,1fr)，子项 grid-column1/justify-self:start，长 ID anywhere）→ h3 180×19、计划190×17、生产任务44×17、0/2节点42×17、terminal reason319×51、按钮99×35。
- M2 after: violations0；incomplete 10；nodes 162→157（134 gradient/12 nontext/10 short/1 obscured）。jobs 的 unable x4 + obscured x1 消失，剩余 `.mark` gradient。
- obscured 点测：D4 `.brief-description` 三点 elementFromPoint 全命中 TEXTAREA、solid #edf0f6/#14181f；候选 `.code-field` （details open）与 project-menu `.code-field` 也命中 TEXTAREA。未证实真实遮挡；`brief-description` M2 剩 1 incomplete 为 axe 无法判定，不判通过。
- 前/后截图：reports/ui-baselines/2026-12-23-r4-m2-jobs-rowfix/before-M2-jobs-390x844.png、after-M2-jobs-390x844.png

## 后续：UI30 最终收敛（2026-12-23）

最终 all60：0 violations / 60 incomplete rules / 526 nodes（gradient400, short60, icon48, obscured18）；D4 10 rules/78 nodes；variants48 0 violations/48/453。发现并修复选中图层 `.layer-tree-kind` 4.36→6.84。详见 [R4-UI-30 报告](S1-2026-12-23-v096-r4-ui-30-axe-incomplete.md)。注意不要再用 `.accessibility.*` 读 capture 数；计数在 capture 顶层 `violations[] / incomplete[] / incomplete[].nodes[]`。
