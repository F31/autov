# V0.9.6 R4 补充状态截图：light / expert / drawer / focus / hover

日期：2026-12-23（首次补充状态）；2026-12-23 手动对比复核后扩展为 8 状态
源提交：`0688c31`（capture 时 sourceDirty=true：working tree 含随后提交的 light-storyboard `.shot-empty` 对比度修复与 harness 新增两项状态；运行时其余代码同 0688c31）
方法：同一 WebView2 CDP harness，`--states variants --preset desktop`

## 覆盖

D1–D6 × 8 个补充状态 = **48 张 PNG**，全部 `overflow.x=false` / `overflow.y=false`。

| variant id | 状态 | 验证到 |
|---|---|---|
| `light-timeline` | 浅色主题，时间轴 | theme=light（6/6） |
| `light-home` | 浅色主题，首页 | theme=light（6/6） |
| `light-storyboard` | 浅色主题，脚本分镜 | theme=light, view=脚本分镜（6/6） |
| `light-animation` | 浅色主题，动画编辑 | theme=light, view=动画编辑（6/6） |
| `expert-candidate` | 专家模式 + 候选 drawer + 展开高级 JSON | expert=true, tool=修改候选, advanced open=true, display=block（6/6） |
| `assistant-open` | 时间轴 + AI 助手 drawer | assistant=true（6/6） |
| `focus-theme` | 主题按钮 focus 状态 | activeElement focus key=theme.toggle（6/6） |
| `hover-project` | 首页第一个真实项目卡 hover | hoveredProjectCard=true（6/6） |

每个 variant 在每个 D 档各一张。主题、专家模式、drawer、焦点与 hover 均由 CDP 驱动真实 UI / DOM 状态，不使用假数据。

运行结束自动恢复 baseline：`dark`、`standard`、无 tool/assistant drawer、workbench timeline、activeElement blur（已用 CDP state 验证）。

## 与上一版比较

上一版 36 张（6 状态）；本轮 48 张（8 状态）：

- 新增 12 张：light-storyboard / light-animation × D1–D6
- 既有 36 张中 20 张 hash 相同、16 张变化（重新执行/状态顺序变化）
- 扩展原因：手动 contrast 复核发现 light 下原来的变体只覆盖 timeline/home，未覆盖 storyboard；新增该状态后发现并修复 `.shot-empty` 在 light 下仍用深色 `--muted` 的对比不足（见 [手动对比复核](S1-2026-12-23-v096-r4-ui-accessibility-manual-contrast.md)）
- 新 states 的 D4 axe 审计（8 variants）violations=0，8 状态各 1 incomplete（color-contrast 自动工具无法判定，详见 `after-d4-variants-axe.json`）

## 产物

- `reports/ui-baselines/2026-12-23-r4-desktop-variants/manifest.json`
  - 48 captures：stateId / screenshot / SHA-256 / state（theme/expert/focus/overlays/hover/regions/overflow）
  - sourceCommit=0688c31, sourceDirty=true
  - summary：captures=48, horizontalOverflow=0, verticalOverflow=0
- 目录 `reports/ui-baselines/2026-12-23-r4-desktop-variants/`，48 PNG，共 7,661,698 字节。
- `reports/ui-audits/2026-12-23-r4-axe/after-d4-variants-axe.json`（8 状态 axe；0 violations）

## 复现

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333'
Start-Process <dist>\bin\autov-desktop.exe
node scripts/capture-ui-baseline.mjs --port 9333 --preset desktop --states variants `
  --out reports/ui-baselines/2026-12-23-r4-desktop-variants
```

`--states variants` 现为 8 状态；`extended` = 主矩阵 10 状态 + 8 变体 + 3 overlays = 21。`--states all` 仍保持主矩阵 10 状态。

## 范围与残余

- 覆盖 light、expert+candidate drawer、assistant drawer、focus、hover。
- 尚未覆盖错误/故障注入、modal、多窗口并发等。
- 除自动 axe 外，本轮对 light storyboard 的 shot-empty 做了手动 color-pair 计算（修复后 7.54–8.68），其它渐变/图标/短文本 incomplete 仍需人工复核。
- 对 48 张图未做逐张主观视觉审查。
