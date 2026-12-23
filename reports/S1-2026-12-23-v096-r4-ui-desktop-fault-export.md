# V0.9.6 R4 故障态截图：导出准备 host 请求失败

日期：2026-12-23

## 注入方式

新增 `scripts/capture-ui-fault-export.mjs`，在已加载的正常 workbench / timeline 状态上通过 CDP 操作：

1. 打开导出 drawer（真实 UI）。
2. 包装 `window.__TAURI_INTERNALS__.callbacks.set`，记录 `export.prepare` 的 `host_request` 注册的 success/error 回调。
3. 第 2 个新回调（error callback）注册的同一时刻主动调用它并传入 Error，使 `invoke` 返回的 Promise reject。
4. 还原 `callbacks.set`；导出 controller 的 catch 分支执行 `feedback.set(errorMessageKey(error))` → render。
5. 捕获 `feedback-toast` 错误态 D1–D6。

期间未改草稿（textarea 为空、保存按钮 disabled），未改 Revision；`prepareExport` 的只读请求可能仍到达 Host，但该截图验证的是客户端错误呈现路径。**不是** Host 响应错误或真实 `export_head_changed` CAS 冲突。

## 捕获结果

- D1–D6 = 6 张 PNG，全部 overflow.x/y=false
- 总 PNG 字节：**852,416**
- 故障证据 `fault-evidence.json`：
  - `openedDrawer=导出`
  - `rejectedCallbacks=2`
  - `invokedError=true`
  - `feedbackText=操作失败，请根据错误详情重试\n×`
  - `toastRole=status`
  - `bodyExcerpt` 包含导出 drawer 仍在（“准备导出”等）
  - `recovered=true`
  - `recoveryState`：page=工作台 / view=时间轴 / leftTab=结构 / theme=dark / expert=false / innerWidth=1280 / innerHeight=820

## 恢复

finally `Page.reload` → 等待正常 UI → 确保 workbench 时间轴/结构 tab → 写回 evidence。

## 产物

- `reports/ui-baselines/2026-12-23-r4-desktop-fault-export/manifest.json`
- `reports/ui-baselines/2026-12-23-r4-desktop-fault-export/fault-evidence.json`
- 6 PNG（`D1-1920x1277.png` … `D6-960x640.png`）
- `scripts/capture-ui-fault-export.mjs`

复现：

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333'
Start-Process <dist>\bin\autov-desktop.exe
node scripts/capture-ui-fault-export.mjs --port 9333 `
  --out reports/ui-baselines/2026-12-23-r4-desktop-fault-export
```

## 范围

- 只覆盖导出准备失败到通用 feedback toast 的路径（“操作失败，请根据错误详情重试”）；非 CAS 冲突/保存失败/检查复验失败。
- 未做逐图主观视觉审查。
