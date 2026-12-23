# V0.9.6 R4 UI 范围纠正：撤销未批准的移动端开发

日期：2026-12-23
触发：用户指出“没有设计移动端”，并明确要求：停止移动端开发、回退并移除移动端代码功能，继续桌面端开发与优化。

## 结论

- 移动端此前没有用户确认的移动原型、移动交互设计、规格条款或验收标准。
- M1–M3 视图、移动单列恢复、M2 jobs 行、移动底部导航、mobile axe/截图等均为代理自行扩大的范围。
- 已从当前代码与当前交付物撤回 mobile-only 改动；移动端回到“未定义、未批准、当前不做”的状态。
- 桌面 D1–D6 与 20a–20j、a11y 修复、light 主题修复继续保留。

## 已移除（从当前工作树，历史仍可在 git log 查到）

1. `apps/workbench/styles.css` 的 mobile-only 块：
   - `@media (max-width: 900px)` 的最终移动覆盖（块级 shell、rail、单列 pane、底部 fixed nav 等）
   - `@media (max-width: 700px)` 的 delivery-row 单列修复与配套
   - 保留其后的 `/* Accessibility audit fixes */` 桌面/light 修复不受影响
2. `scripts/capture-ui-baseline.mjs` 的 `--preset mobile` / M1–M3 viewport 预设及 `all` 组合；现仅允许 desktop preset。`--viewports M1/M2/M3` 不再有效。
3. 移动端专用截图/报告/审计 artifact：
   - `reports/ui-baselines/2026-12-23-r4-workbench-mobile/`
   - `reports/ui-baselines/2026-12-23-r4-m2-jobs-rowfix/`
   - `reports/ui-audits/2026-12-23-r4-axe/after-mobile-bottomnav-axe.json`
   - `reports/S1-2026-12-23-v096-r4-ui-mobile-bottom-nav.md`

> 旧提交中的 M1–M3 数据与上文删除文件属于历史记录；其他报告/任务文本中仍有“M1–M3/mobile”叙述的，均已加上“范围纠正/仅历史、不作验收依据”的前置说明或本文件说明。`reports/ui-audits/2026-12-23-r4-axe/after-m2-axe.json` 作为历史审计证据保留，但不属于当前桌面验收范围。

## 保留的桌面成果

- 20a–20j 的桌面壳层、stage、script shot cards、Inspector、timeline、public pages、settings、theme/expert preferences。
- D1–D6 桌面截图基线、全状态矩阵、variants（含 light-storyboard/light-animation）、overlays、fault bridge/export。
- axe 审计与修复（filter-bar role=group、heading levels、landmarks、timeline contrast）、light storyboard `.shot-empty` 对比修复。
- 桌面截图基线目录保持有效；渲染 CSS 的桌面（≥901px）部分未因回退改变。

## 后续规则

- 没有用户提供的移动设计/规格前，不再新增、重构或验收移动端。
- 桌面端继续遵循 20a–20j、axe/基线验证流程。
- 如未来需要移动端：先由用户确认目标/设计，再另立方案，不沿用此前的移动推断。

## 回退后验证（2026-12-23）

- desktop 重建 3m17s；zip 26,147,381 字节；SHA-256 `eb18e4d1056fd79939a8af7c97451d7d5a697fb3f45d53a5d827610c39465e35`；Host 48612 / desktop 55940
- Node 237 passed；Rust 391 / 2 ignored；OpenSpec 8（回退前测试；回退仅删除 mobile CSS/preset/artifact）
- D1–D6 desktop current 复测：state、theme、overlays、region geometry 完全一致；D6 截图逐字节一致；D1–D5 仅有 25–43 像素的小区域差异（非布局，baseline 里原本就有此类微差），无回归迹象
- `node scripts/capture-ui-baseline.mjs --preset mobile ...` 已被拒绝（unknown preset；desktop 是唯一 in-scope preset）
- 尚未删除的 M1–M3 历史文档/审计数据带有范围纠正横幅，仅历史参考；移动专属代码与基线 artifact 已移除

回退后继续桌面优化：[D6 短窗口优化报告](S1-2026-12-23-v096-r4-ui-desktop-d6-density.md)（stage174→215, desktop baseline 已按优化重拍；移动代码不回加）。
