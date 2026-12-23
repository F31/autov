# V0.9.6 R4 UI 可访问性审计（axe-core）

> **范围纠正（2026-12-23）**：用户指出移动端从未设计/批准。M1–M3 移动基线、移动专属 CSS（单列恢复/jobs 行/底部导航）与对应专用报告已回退移除；本页中 mobile/M1–M3 段落仅为撤回前历史记录，**不作为当前验收依据**。见 [范围纠正报告](S1-2026-12-23-v096-r4-ui-scope-correction.md)。


日期：2026-12-23
工具：axe-core **4.10.2**（CDN bundle 553,283 bytes；SHA-256 `B511CD9DEC01C76F4B2AD1723B66B6DB37D4C2EB4ED199076E1829D9EE7B75E3`）
方法：WebView2 CDP 真实页面，`axe.run(document)`；通过 capture-ui-baseline 的 `--axe` / `--viewports` / `--states` 驱动。

## 审计范围

- **修复前** D4（1280×820）全部 19 状态：主矩阵 10 状态 + variants 6 + overlays 3。
- **修复后** 同样 D4 全 19 状态。
- **修复后** M2（390×844）主矩阵 10 状态。
- 状态数据来自真实 demo workspace，工作台 Revision 16；没有修改项目/Revision。
- 注：M2 的 `overflow.y=true` 属单列页面纵向滚动（20k 移动修复后预期），不是本次 axe 审计失败。

## 修复前（D4）

18 / 19 状态有违规；共 41 个 violation instances：

| rule | occurrences |
|---|---:|
| heading-order | 12 |
| landmark-unique | 10 |
| color-contrast | 8 |
| landmark-one-main | 8 |
| aria-allowed-role | 3 |

代表性违例：

- 公共页无 main landmark
- jobs/delivery 行 h3、structure panel h3、project menu 标题/子标题 heading 层级跳级
- `#workbench-left-pane` landmark 不可区分（左右 pane 均无 label）
- `.tool-drawer` 为 `<aside role="dialog">` 不允许
- timeline 行 label/empty 对比不足（dark 3.32–4.36；light selected/muted 2.87–4.47），light stage note 3.8

## 已修

- 公共页面 `.page-content` 加 `role="main"`。
- workbench 左右 pane 加 aria-label（新 i18n `workbench.leftPane` / `workbench.rightPane`）。
- 结构/草稿/p菜单/jobs/delivery 的 h3 通过 `aria-level=2`，project menu 的四个 h4 通过 `aria-level=3`，形成连续层级。
- tool drawer tag 从 `<aside>` 改 `<div>`（保留 `role=dialog` 和 aria-label）。
- 对比度：
  - dark timeline row label / `.timeline-empty` 改 `var(--sub)`
  - `.timeline-row.unbound` opacity 由 .72 改 1
  - light `--muted` #657187 → #566278
  - light `.mainpane > p` 改 `var(--sub)`
- 不改数据、不改变组件业务逻辑；仅 ARIA/标签/样式。

## 修复后

| 范围 | captures | violations | 违规状态 |
|---|---:|---:|---:|
| D4 全 19 状态 | 19 | **0** | 0 |
| M2 主 10 状态 | 10 | **0** | 0 |

axe 仍需人工复核的 **incomplete**（not violations）：

- D4：19 项（全部 color-contrast；182 nodes）
- M2：10 项（全部 color-contrast；157 nodes；后续 M2 jobs 行修复后）

这些 incomplete 未被视为通过；filter-bar 的 aria-prohibited-attr 已通过 `role="group"` 修复，其余见 [incomplete 复核报告](S1-2026-12-23-v096-r4-ui-accessibility-incomplete-review.md)。

## 复现

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333'
Start-Process <dist>\bin\autov-desktop.exe
node scripts/capture-ui-baseline.mjs --port 9333 --preset desktop --viewports D4 `
  --states extended --axe target/axe.min.js --out target/ui-audit-d4-final
node scripts/capture-ui-baseline.mjs --port 9333 --preset mobile --viewports M2 `
  --states all --axe target/axe.min.js --out target/ui-audit-m2-final
```

`target/axe.min.js` 是审计时从 CDN 下载的未跟踪文件；未作为产品依赖添加。

## 产物

- `reports/ui-audits/2026-12-23-r4-axe/before-d4-axe.json`（19 captures，修复前）
- `reports/ui-audits/2026-12-23-r4-axe/after-d4-axe.json`（19 captures，修复后）
- `reports/ui-audits/2026-12-23-r4-axe/after-m2-axe.json`（10 captures，修复后）

## 构建 / 验证

- desktop 最终 a11y 构建（含 filter-bar role、light shot-empty、M2 jobs 行布局）：5m33s；zip 26,147,474 字节；SHA-256 `3ca1e2689cb55108ff4e43fd390fd34458d0e98a855788638bcb8fc888704210`
- Host 51976 / desktop 43124
- Node 237 passed；Rust 391 passed / 2 ignored；OpenSpec strict 8 passed

## 边界

- 只对 D4 全 19 状态与 M2 主 10 状态做 axe；后续 variants 扩为 8 状态（48 张）并单独做 D4 8 状态审计（0 violations）；未对 D1–D3/D5–D6 全部状态复审。
- incomplete 已按 reason 分类（见复核报告）；剩余 color-contrast 仍需逐像素/视觉复核，未做逐张视觉审查。
- screenshot baseline 已在后续刷新为 `3b86d79`：见 [基线刷新报告](S1-2026-12-23-v096-r4-ui-baseline-refresh.md)。

## 后续：手动对比复核与 light 补漏

[手动对比复核报告](S1-2026-12-23-v096-r4-ui-accessibility-manual-contrast.md) 按 gradient stops 人工计算主要渐变类；发现并修复 light storyboard `.shot-empty` 对比 2.42–2.79 → 7.54–8.68。variants 扩为 light-timeline/light-home/light-storyboard/light-animation/expert-candidate/assistant-open/focus-theme/hover-project 8 状态 × D1–D6=48 张；D4 8 状态 axe 0 violations / 8 incomplete（各1）。`reports/ui-audits/2026-12-23-r4-axe/after-d4-variants-axe.json`。最终构建 bf51273d、zip 26,147,656、Host43680/desktop36416。

## 后续：M2 jobs 行布局修复

M2 实测 `.delivery-row` 仍三列，h3/多个 p 的宽度为 0、详情按钮 21×136 → axe 4 个 unable contrast + 1 个 obscured。已在 ≤700px 改成单列（`.delivery-row {grid-template-columns:minmax(0,1fr)}`，所有子项 `grid-column:1; justify-self:start; max-width:100%`，长 ID overflow-wrap anywhere）。修复后 h3 180×19、计划 190×17、进度 42×17、terminal reason 319×51、详情按钮 99×35；M2 jobs 的 4 个 unable 与 1 个 obscured 消失。M2 10 个主状态 violations 仍 0，incomplete 10；nodes 162→157（只剩 1 个 obscured `.brief-description` 与 gradient/icon/short 类）。修复后 axe: `after-m2-axe.json`。

## 后续：移动底部导航复验（2026-12-23）

M1（768）/M2（390）/M3（360）×10 主状态 axe：violations 全 0，incomplete 各10（M2 nodes157）。移动基线已重拍。详见 [移动端底部导航报告](S1-2026-12-23-v096-r4-ui-mobile-bottom-nav.md)。

## 后续：R4-UI-31 键盘 / AX 树专项（2026-12-23）

28 状态真实 CDP Tab 环：focusable906 / tabStops906 / unreached0 / focusVisibleMissing0 / outlineMissing0；fullAXTree 交互节点934空名称0、28/28地标四项齐；详见 [键盘/AX 报告](S1-2026-12-23-v096-r4-ui-31-keyboard-a11y.md)。未执行语音读屏软件实际朗读。

## 后续：UI33 state-panel 无障碍复验（2026-12-23）

after UI33 all60：0 violations / 60 incomplete rules / 514 nodes；variants48：0/48/441。loading panel role=status aria-busy=true；error panel role=alert；retry按钮有 jobs.retry/materials.retry focus key。详见 [R4-UI-33 报告](S1-2026-12-23-v096-r4-ui-33-state-panels.md)。

## 后续：UI34 资产真实缩略图（2026-12-23）

after UI34 all60：0 violations / 60 rules / 514 nodes；variants48：0/48/441。真实 thumbnail `<img>` 具 alt，无 thumbnail fallback 保持 aria-hidden；demo 0 assets 无 live `<img>` 截图。详见 [R4-UI-34 部分回执](S1-2026-12-23-v096-r4-ui-34-asset-thumbnails.md)。
