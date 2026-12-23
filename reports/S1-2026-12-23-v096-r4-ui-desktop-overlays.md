# V0.9.6 R4 补充浮层截图：checks / export / project menu

> **2026-12-23 a11y 后刷新**：本页截图/hash 已按源提交 `3b86d79` 重拍，见 [基线刷新报告](S1-2026-12-23-v096-r4-ui-baseline-refresh.md)；正文的旧 hash/字节数属于历史捕获，当前值以对应 manifest 为准。


日期：2026-12-23
源提交：`28b8082`（capture 时 sourceDirty=true：`--states overlays` harness 扩展未提交；运行时代码同 28b8082）
方法：WebView2 CDP harness，`--states overlays --preset desktop`

## 覆盖

D1–D6 × 3 个浮层状态 = **18 张 PNG**，全部 `overflow.x=false` / `overflow.y=false`。

| overlay id | 触发 | 验证到 |
|---|---|---|
| `checks-open` | `data-focus-key=tool.checks` | tool-drawer aria-label=`检查问题`（6/6） |
| `export-open` | `data-focus-key=tool.export` | tool-drawer aria-label=`导出`（6/6） |
| `project-menu-open` | `data-focus-key=project.menu` | `.menu-panel` 打开（6/6） |

探测时额外观察（只读，不写数据）：

- 检查 drawer 显示真实 Revision 的 2 个问题：错误 1 / 警告 0 / 提示 1 / 阻断 1，含 `delivery.review_pending`（验收报告待人工审阅）和 `job.failed`（任务失败）；具备“定位/复查此项”。这是真实检查结果，**不是故障注入**。
- 导出 drawer 初始页显示 `导出` / `准备导出`（未点击正式导出）。
- 项目菜单显示保存命名版本、生成项目备份、从 JSON 恢复为副本、关闭；用 Escape 关闭后 `.menu-panel` 消失。

## 结束状态

capture 结束调用 restoreBaseline，再 `Emulation.clearDeviceMetricsOverride`。CDP state 确认：

- theme=dark / expert=false
- page=工作台 / view=时间轴
- 无 tool / assistant drawer / menu
- innerWidth=1280 / innerHeight=820

## 产物

- `reports/ui-baselines/2026-12-23-r4-desktop-overlays/manifest.json`
- 目录 `reports/ui-baselines/2026-12-23-r4-desktop-overlays/`，18 PNG，共 2,901,434 字节。
- manifest summary：captures=18, horizontalOverflow=0, verticalOverflow=0。

## 复现

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333'
Start-Process <dist>\bin\autov-desktop.exe
node scripts/capture-ui-baseline.mjs --port 9333 --preset desktop --states overlays `
  --out reports/ui-baselines/2026-12-23-r4-desktop-overlays
```

`--states extended` 现在包含主矩阵 10 状态 + variants 6 状态 + overlays 3 状态。

## 边界

- 未覆盖错误/故障注入（如 Host 不可用、保存失败、导出 CAS 冲突等）；checks drawer 只是真实阻塞问题展示。
- modal 类状态仍待盘点；本轮补的是三个已有 overlay。
- 未对 18 张图做逐张主观视觉审查。

相关故障态另见 [故障态截图报告](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-faults.md)（bridge 不可用，6 张）。
