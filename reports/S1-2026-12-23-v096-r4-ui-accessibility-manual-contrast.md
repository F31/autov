# V0.9.6 R4 UI 手动对比复核（axe incomplete）

> **范围纠正（2026-12-23）**：用户指出移动端从未设计/批准。M1–M3 移动基线、移动专属 CSS（单列恢复/jobs 行/底部导航）与对应专用报告已回退移除；本页中 mobile/M1–M3 段落仅为撤回前历史记录，**不作为当前验收依据**。见 [范围纠正报告](S1-2026-12-23-v096-r4-ui-scope-correction.md)。


日期：2026-12-23
范围：axe-core 4.10.2 在 D4 全 19 状态 / M2 主 10 状态剩余的 color-contrast incomplete

## 方法

- 读取 `after-d4-axe.json` / `after-m2-axe.json` 的 incomplete target、html 与 check data
- 对 axe 无法判定的 CSS 渐变背景，按其 gradient stops 与前景色/`var` token 逐对计算 WCAG 对比度，取最差 stop
- 对短文本/图标等 axe 不自动测的项，根据 CSS 颜色和实际可访问名称人工核对
- 不用把 incomplete 直接当 pass：未核实的保留为待办

## 发现并修复：light storyboard `shot-empty` 低对比

手动计算发现：`body.light` 后 `--muted` 改为 #566278，但 `.scene-shot-thumb` 背景仍是固定深色渐变 #17283e → #101c2c → #131d2d；`.shot-empty` 继续用 `var(--muted)` 时对比只有 **2.42–2.79**（需要 4.5）。

修复：

```css
body.light .scene-shot-thumb .shot-empty { color: #b0b9c9; }
```

修复后 CDP computed style 实测：

- color: `rgb(176, 185, 201)`（#b0b9c9）
- background-image: `linear-gradient(150deg, rgb(23,40,62) 0%, rgb(16,28,44) 60%, rgb(19,29,45) 100%)`
- 三个 stop 的对比度：**7.54 / 8.68 / 8.56**（最差 **7.54**）

## 其他手动计算（最差 stop）

| 前景/背景 | 最差对比度 | 结论 |
|---|---:|---|
| dark `.mark` #111a38 / #b4c8ff→#8094f2 | 6.05 | 达标 |
| light `.mark` #111a38 / #b4c8ff→#8ca2ff | 7.10 | 达标 |
| dark home hero `--sub` on stops | 7.52 | 达标 |
| dark home hero `--accent` on stops | 8.03 | 达标 |
| light home hero `--sub` on stops | 5.63 | 达标 |
| light home hero `--accent` on stops | 5.03 | 达标 |
| dark project-card `--sub` / `--text` | 7.48 / 12.95 | 达标 |
| project card cover #cdd9ff | 8.92 | 达标 |
| dark canvas p #aebddd / h2 #e7edff | 7.55 / 12.19 | 达标 |
| dark assistant drawer `--sub` | 7.48 | 达标 |
| dark menu panel `--sub` / `--accent` | 7.18 / 7.67 | 达标 |
| shot text #e1e9ff on dark stops | 12.27 | 达标 |
| dark shot-empty #8993a5 on dark stops | 4.81 | 达标（刚过） |
| dark icon buttons `--sub` on header | 8.82 | 达标 |
| light icon buttons `--sub` on header | 6.37 | 达标 |

这些值是基于 CSS 渐变 stop 的保守计算，不是截图像素采样。

## 新增审计覆盖

手动复核发现 light 只有 timeline/home 两个变体，缺 storyboard/animation。已在 harness 把 `light-storyboard`、`light-animation` 正式加入 `--states variants`：

- variants: 6 → **8**（48 张，D1–D6 × 8）
- 新增 12 张（light-storyboard / light-animation × D1–D6）
- D4 8 variants axe：**violations=0**，每状态 1 incomplete color-contrast（渐变导致，详见 `after-d4-variants-axe.json`）
- light storyboard 修复前空态对比 2.42–2.79 → 修复后 7.54–8.68

## 仍未解决 / 要人工继续看的

- 部分遮挡：D4 `.brief-description` / `.code-field`；M2 `.brief-description` / jobs.detail button（未判定 background 可计算）
- M2 jobs 4 个 “unable to determine contrast ratio” 节点
- gradient 自动无法判定的其它节点（127 D4 / 134 M2 node occurrences）未逐一计算；本轮只覆盖主要 color pairs

这些仍为 **未判定**，不能据此宣称 WCAG 合规。

## 验证 / 构建

- 最终 light contrast 构建：desktop 5m25s；zip 26,147,656 字节；SHA-256 `bf51273d7af8fc9fcb874cd3ac24af04e4236575658229831a73f5516c90d2c3`
- Host 43680 / desktop 36416（CDP 9333）
- Node 237 passed；Rust 391 / 2 ignored；OpenSpec strict 8 passed
- working tree sourceCommit=0688c31（capture 时 sourceDirty=true，含本轮 light CSS/harness；提交见 git log）

## 后续：M2 jobs 行修复（2026-12-23）

M2 390px 的 `.delivery-row` 仍 3 列，实测多个文本宽度为0（详情按钮 width21 height136），对应 axe 4 unable +1 obscured。已在 `@media (max-width:700px)` 改单列并允许长ID换行；修复后 h3 180×19、计划190×17、生产任务44×17、0/2节点42×17、terminal reason319×51、详情按钮99×35。M2 after 仍 0 violations；nodes 162→157，jobs 的 unable/obscured 消失。`.brief-description`、候选 `.code-field`、project-menu `.code-field` 的 point 测试均命中自身 TEXTAREA，未证实真实遮挡（剩余 1 个 M2 .brief-description obscured 不判通过）。前/后截图在 reports/ui-baselines/2026-12-23-r4-m2-jobs-rowfix/。最终构建 3ca1e268 desktop5m33s zip26,147,474 Host51976/desktop43124。
