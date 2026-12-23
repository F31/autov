# V0.9.6 R4 工作台 D1–D6 视口基线

> **范围纠正（2026-12-23）**：用户指出移动端从未设计/批准。M1–M3 移动基线、移动专属 CSS（单列恢复/jobs 行/底部导航）与对应专用报告已回退移除；本页中 mobile/M1–M3 段落仅为撤回前历史记录，**不作为当前验收依据**。见 [范围纠正报告](S1-2026-12-23-v096-r4-ui-scope-correction.md)。


> **2026-12-23 a11y 后刷新**：本页截图/hash 已按源提交 `3b86d79` 重拍，见 [基线刷新报告](S1-2026-12-23-v096-r4-ui-baseline-refresh.md)；正文的旧 hash/字节数属于历史捕获，当前值以对应 manifest 为准。


日期：2026-12-23
源提交：`83b82f4`（20a–20j 首轮原型对齐完成后）
方法：WebView2 CDP（`Emulation.setDeviceMetricsOverride` + `Page.captureScreenshot`），deviceScaleFactor=1
当前界面状态：工作台 · **时间轴**视图 · 主题 **dark** · **standard**（expert=false）· 项目 `R4场景删除撤销验收` · Revision 16

## 视口与截图

目录：`reports/ui-baselines/2026-12-23-r4-workbench/`

| 档位 | CSS 视口 | 范围 | 截图字节 | SHA-256 |
|---|---:|---|---:|---|
| D1 | 1920×1277 | 大屏 | 192,088 | `e9fdb9ba84fe23e1699d0d031de968e0c0ae458ca9441f9d48c46494d5c17a19` |
| D2 | 1440×900 | 常见桌面大窗 | 176,314 | `f4812bd7024f513f8f4ab213982f731238fa060c0d8bd21dfa6b1220fd15567f` |
| D3 | 1366×768 | 常见笔记本 | 146,489 | `616cbfd6f8786a1390be58c33c6d84bd4f96023ba84517ad083bde93be68e8d0` |
| D4 | 1280×820 | Tauri 默认 | 169,917 | `e9e3088d7344b1b19b89c19b92df355ad9e758dde6872489c46767054a414a76` |
| D5 | 1100×800 | 紧凑桌面 | 159,073 | `7234779be2ffea2292be77ad10c71e5562507338b50c5a9843cd5d716551f98a` |
| D6 | 960×640 | Tauri 最小窗口 | 115,281 | `b0367b21beebd43e991e90421aefda3e02e53ef5e795337429f9a7dedbefecf8` |

所有视口 `overflow.x=false`、`overflow.y=false`（document scrollWidth/scrollHeight 不大于 innerWidth/innerHeight）。

## 几何快照（CSS px）

| 档位 | brand h | left pane w | right pane w | stage w×h | timeline h |
|---|---:|---:|---:|---:|---:|
| D1 | 50 | 216 | 326 | 1312×811 | 185 |
| D2 | 50 | 180 | 300 | 894×434 | 185 |
| D3 | 50 | 180 | 300 | 820×302 | 185 |
| D4 | 50 | 180 | 300 | 734×354 | 185 |
| D5 | 50 | 160 | 280 | 594×334 | 185 |
| D6 | 50 | 160 | 280 | 454×174 | 185 |

这确认了 20a 的三栏断点（216/326 → 180/300 → 160/280）和 20g 的固定时间轴高度生效。D6 时 stage 只剩 174 CSS 高，时间轴 185；D6 仍无页面溢出，但可见空间非常紧，后续可作为移动端/窄窗结构优化的证据。

## 复现

1. Host 运行（例如现成 workspace）。
2. 带 localhost CDP 端口重启 desktop：
   ```powershell
   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333'
   Start-Process <dist>\bin\autov-desktop.exe
   ```
3. 捕获：
   ```powershell
   node scripts/capture-ui-baseline.mjs --port 9333 --preset desktop `
     --out reports/ui-baselines/2026-12-23-r4-workbench
   ```
4. 脚本会写六张 PNG 与 `manifest.json`（含 sourceCommit、每档 PNG SHA-256、state、overflow、region bounds）。完成后脚本调用 `Emulation.clearDeviceMetricsOverride` 回到真实窗口视口。
5. `--preset mobile` 已随后补捕获 M1 768×1024 / M2 390×844 / M3 360×800，见下方“Mobile 后补”。

## 验证与边界

- 仅捕获当前选中的 **时间轴**视图（dark、standard、Rev16）；不是四视图/项目/素材/交付/设置所有状态的完整 screenshot matrix。
- 本轮没有改变应用数据；基线前后 host/Revision/theme/expert/view 均不变（capture 只改视口）。
- 图像内容只作后续人工/图像模型检查与回归比对；本轮以 Node 测试 + CDP geometry + screenshot 文件存在/哈希验证，未对截图做主观像素级判断。
- 在 `83b82f4` 之后若 UI 有意变更，应重新捕获并更新此基线；对比时同时看 manifest 的 overflow 与区域 bounds。

## Mobile 后补：M1–M3 与横向溢出修复（2026-12-23）

先用 `--preset mobile` 捕获并发现真实布局问题，随后修复：

- 修复前：M1 768×1024 仍三栏（left200/right285/stage283）；M2 390×844、M3 360×800 `overflow.x=true`，scrollWidth552、editor485×633、stage40×24、timeline24×185。
- 根因：后置 `@media(max-width:1100px)` 的 `.editorbody{grid-template-columns:200px minmax(0,1fr) 285px}` 覆盖旧 `max-width:900px` 的 1fr。
- 修复：CSS 末尾增加 ≤900 最终覆盖（块级自然流 shell、横向可滚 rail、editorbody 单列 center→left→right、center min-height min(75vh,560px)、侧栏取消内滚、header 可换行、隐藏 badge；≥901 不变）。
- 修复后基线：`reports/ui-baselines/2026-12-23-r4-workbench-mobile/`

| 档位 | 请求视口 | inner scrollWidth | overflow.x | overflow.y | stage | timeline |
|---|---:|---:|---|---:|---:|---:|
| M1 | 768×1024 | 760 | false | true | 760×237 | 760×185 |
| M2 | 390×844 | 382 | false | true | 382×206 | 382×185 |
| M3 | 360×800 | 352 | false | true | 352×206 | 352×185 |

横向溢出全部清除；纵向 overflow 为单列堆叠后的正常页面滚动（总高1724/1771/1791）。left/right 全宽425–503高，可按顺序访问。Node237；desktop2m52s；zip26,146,975 SHA-256 `3f3a1b6e488dbc621a831d9bb17e12d3d9f7fa0884d14be9a57a942123998a25`；Host18980/desktop2556。这是最小单列可用性修复，不是完整移动产品设计（rail横向滚动，无底部tab/抽屉/手势）。

## 后续：桌面全状态矩阵

D1–D6 下 6 公共页 + 工作台 4 视图 共 60 张 PNG 已补，见 `reports/ui-baselines/2026-12-23-r4-desktop-matrix/` 与 [全状态矩阵报告](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-matrix.md)。

## 后续：移动端底部导航（2026-12-23）

mobile 基线已重拍：M1–M3 rail 改为 fixed bottom grid（57px），scrollHeight 1728/1767/1787，无 x overflow；M1–M3 axe 0 violations。详见 [移动端底部导航](../../../reports/S1-2026-12-23-v096-r4-ui-mobile-bottom-nav.md)。

## 后续：D6 桌面短窗口优化（2026-12-23）

D6 优化后 timeline stage 174→215，animation 359→400；D1–D5 不变，全部0 overflow。桌面基线已重拍。详见 [D6 桌面优化](S1-2026-12-23-v096-r4-ui-desktop-d6-density.md)。

## 后续：R4-UI-32 视觉 diff 门禁

`scripts/check-ui-baseline-diff.py` + `scripts/check-ui-visual-diff.ps1` 已加入：noiseChannel4 / maxSignificantPixels24，状态/缺失/多余/尺寸均fail，allowlist需reason。capture-ui-baseline截图前归零所有滚动。6组基线重拍，最终 gate 144张=119same+25 noise+0 regression。详见 [R4-UI-32 报告](S1-2026-12-23-v096-r4-ui-32-visual-diff.md)。
