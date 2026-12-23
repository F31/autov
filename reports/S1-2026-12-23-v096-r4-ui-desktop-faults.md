# V0.9.6 R4 故障态截图：bridge 不可用 / 项目数据读取失败

日期：2026-12-23
方法：`scripts/capture-ui-fault-bridge.mjs` + WebView2 CDP

## 注入方式

不杀 Host、不写 Host；通过 `Page.addScriptToEvaluateOnNewDocument` 在 reload 前注入 app 已有的 `window.__AUTOV_HOST__` browser-dev 分支：

- 一个 Proxy host bridge，任何 bridge 方法调用都 reject
- `window.__AUTOV_ACTOR__ = local-user`
- bridge 的 workspaceId `autov-ui-fault-baseline`
- 真实 Host sidecar 未被停止/调用，也没有数据写入

这组注入让 `workspaceProjects.load()` 的请求失败，但页面的 `workbench_context` 等 boot 流程不受 Tauri invoke frozen 属性影响。第一次尝试包装 frozen `__TAURI_INTERNALS__.invoke` 无效，已废弃。

## 捕获到的真实 UI 状态

`fault-evidence.json`（同目录）：

- `installed=true`
- `errorText=项目数据读取失败`
- `hasRetry=true`
- body 摘要包含：工作台、尚未采用内容、项目数据读取失败、重试、`工作区 autov-ui-fault-baseline · 用户 local-user`
- 故障时 manifest 中 view=创作方案（reload 后默认），page=工作台，theme=dark
- D1–D6 六张 PNG 全部 `overflow.x=false` / `overflow.y=false`
- 截图目录：`reports/ui-baselines/2026-12-23-r4-desktop-faults/`
  - 文件名 `D1-1920x1277.png` … `D6-960x640.png`（current 模式命名）

## 恢复

finally 执行：

1. `Page.removeScriptToEvaluateOnNewDocument(identifier)`
2. `Page.reload`
3. 等待回到正常 UI
4. 通过 DOM 确保工作台 / 时间轴
5. CDP state：page=工作台，view=时间轴，theme=dark，expert=false，innerWidth=1280，innerHeight=820

`fault-evidence.json` 中 `recovered=true`，恢复后 `recoveryState` 为上述状态。Host sidecar 全程保留，Revision 未变。

## 产物

- `reports/ui-baselines/2026-12-23-r4-desktop-faults/fault-evidence.json`
- `reports/ui-baselines/2026-12-23-r4-desktop-faults/manifest.json`
- 6 PNG，共 198,640 字节
- `scripts/capture-ui-fault-bridge.mjs`

复现：

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333'
Start-Process <dist>\bin\autov-desktop.exe
node scripts/capture-ui-fault-bridge.mjs --port 9333 `
  --out reports/ui-baselines/2026-12-23-r4-desktop-faults
```

## 范围

- 仅覆盖 `host bridge` 不可用导致的 `项目数据读取失败` 状态；不覆盖导出 CAS 冲突、保存失败、检查复验失败等其它错误。
- 没有触发「Host 未连接」的 hostMissing（bridge undefined）路径；本次是 loadFailed（bridge 存在但调用失败）。
- 未对六张图做逐图主观视觉审查。

相关导出准备失败（callbacks Map 注入）见 [导出失败截图报告](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-fault-export.md)。
