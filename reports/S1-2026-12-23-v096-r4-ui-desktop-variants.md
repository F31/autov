# V0.9.6 R4 补充状态截图：light / expert / drawer / focus / hover

> **2026-12-23 a11y 后刷新**：本页截图/hash 已按源提交 `3b86d79` 重拍，见 [基线刷新报告](S1-2026-12-23-v096-r4-ui-baseline-refresh.md)；正文的旧 hash/字节数属于历史捕获，当前值以对应 manifest 为准。


日期：2026-12-23
源提交：`04a0e9c`（capture 时 sourceDirty=true：harness 扩展未提交；运行时代码同 04a0e9c）
方法：同一 WebView2 CDP harness，`--states variants --preset desktop`

## 覆盖

D1–D6 × 6 个补充状态 = **36 张 PNG**，全部 `overflow.x=false` / `overflow.y=false`。

| variant id | 状态 | 验证到 |
|---|---|---|
| `light-timeline` | 浅色主题，时间轴 | theme=light（6/6） |
| `light-home` | 浅色主题，首页 | theme=light（6/6） |
| `expert-candidate` | 专家模式 + 候选 drawer + 展开高级 JSON | expert=true, tool=修改候选, advanced open=true, display=block（6/6） |
| `assistant-open` | 时间轴 + AI 助手 drawer | assistant=true（6/6） |
| `focus-theme` | 主题按钮 focus 状态 | activeElement focus key=theme.toggle（6/6） |
| `hover-project` | 首页第一个真实项目卡 hover | hoveredProjectCard=true（6/6） |

每个 variant 在每个 D 档各一张。主题、专家模式、drawer、焦点与 hover 均由 CDP 驱动真实 UI / DOM 状态，不使用假数据。

运行结束自动恢复 baseline：`dark`、`standard`、无 tool/assistant drawer、workbench timeline、activeElement blur（已用 CDP state 验证 theme=dark / expert=false / view=时间轴 / innerWidth=1280）。

## 产物

- `reports/ui-baselines/2026-12-23-r4-desktop-variants/manifest.json`
  - 36 captures：stateId / screenshot / SHA-256 / state（theme/expert/focus/overlays/hover/regions/overflow）
  - summary：captures=36, horizontalOverflow=0, verticalOverflow=0
- 目录 `reports/ui-baselines/2026-12-23-r4-desktop-variants/`，36 PNG，共 5,994,710 字节。

## 复现

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333'
Start-Process <dist>\bin\autov-desktop.exe
node scripts/capture-ui-baseline.mjs --port 9333 --preset desktop --states variants `
  --out reports/ui-baselines/2026-12-23-r4-desktop-variants
```

新增 `--states variants`（以及 `extended` = 主矩阵 10 状态 + 6 变体）。`--states all` 仍保持主矩阵 10 状态，不混入补充变体。

## 范围

- 本批覆盖 light、expert+candidate drawer、assistant drawer、focus、hover。
- 尚未覆盖错误/故障注入、modal（如有）、其它 tool drawer（checks/export）、多窗口并发等。
- 检查了状态标记、文件存在、hash、overflow 与区域几何；没有对 36 张图做逐张主观视觉审查。

相关补充 overlay 状态见 [浮层截图报告](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-overlays.md)：checks/export/project menu 18 张，0 overflow。
