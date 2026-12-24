# Live Tauri 对比度审计（color-contrast incomplete 复核）

日期：2026-12-24

## 方法

新增 `scripts/audit-ui-contrast-live.mjs`（从既有 WCAG computed-style 算法适配，连接真实 Tauri CDP 9333，不再用 Edge 静态夹具）：

- 27 个状态：dark/light pages/views + checks/candidate/assistant/menu overlays
- 1440×900
- 每状态等 preview loading 结束后测量所有 visible direct text
- 算法：foreground color alpha composited over nearest opaque ancestor background；gradient 标 complex
- 生成 `autov.ui.live-contrast-audit.v1`

## 结果

**27 states / 0 failures / 0 complex / 0 small / checked **3359****（见 JSON）

真机 Tauri 的 color-contrast incomplete（axe 174 条规则 / 743 节点）在本审计覆盖的 27 状态与 1440 viewport 下未发现对比度不足。它比之前的 Edge 静态 harness 更接近实际：直接读 live Tauri DOM 的 computed style。

## 边界

- 本审计只覆盖 27 状态 × 1440×900，不是 axe 的 174 captures × 6 视口全量逐节点复核；因此不宣称 743 个 axe incomplete 全部已闭环
- 不替代完整人工读屏/键盘端到端验收（自动键盘审计已 28/28 通过，见键盘报告）
- axe 0 violations 仍作为独立事实保留
- 视觉 gate 的像素抖动诊断仍保留；语义 gate 186/186 已过

证据：
- reports/evidence/2026-12-24-v096-live-contrast-audit/contrast-audit.json
- reports/evidence/2026-12-24-v096-live-contrast-audit/contrast-audit.log