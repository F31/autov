# V0.9.6 R4 工作台 D1–D6 全状态截图矩阵

> **范围纠正（2026-12-23）**：用户指出移动端从未设计/批准。M1–M3 移动基线、移动专属 CSS（单列恢复/jobs 行/底部导航）与对应专用报告已回退移除；本页中 mobile/M1–M3 段落仅为撤回前历史记录，**不作为当前验收依据**。见 [范围纠正报告](S1-2026-12-23-v096-r4-ui-scope-correction.md)。


> **2026-12-23 a11y 后刷新**：本页截图/hash 已按源提交 `3b86d79` 重拍，见 [基线刷新报告](S1-2026-12-23-v096-r4-ui-baseline-refresh.md)；正文的旧 hash/字节数属于历史捕获，当前值以对应 manifest 为准。


日期：2026-12-23
源提交：`e62a076`（capture 时 working tree dirty=true：仅 harness 扩展未提交，运行时代码同 e62a076）
方法：WebView2 CDP 自动切状态 + `Emulation.setDeviceMetricsOverride` + `Page.captureScreenshot`，deviceScaleFactor=1

## 覆盖

6 个 CSS 视口 × 10 个状态 = **60 张 PNG**，全部无横向/纵向 document overflow。

| state id | 页面/视图 | 覆盖 |
|---|---|---|
| `home` | 首页 | 首页 hero、最近项目 |
| `projects` | 项目 | 项目筛选/列表 |
| `materials` | 素材 | 当前 0 素材空态 |
| `jobs` | 任务 | 真实任务摘要/列表 |
| `delivery` | 交付 | 真实交付摘要/列表 |
| `settings` | 设置 | 4 张设置卡 |
| `workbench-brief` | 工作台 · 创作方案 | 4 视图之一 |
| `workbench-storyboard` | 工作台 · 脚本分镜 | 4 视图之一 |
| `workbench-animation` | 工作台 · 动画编辑 | 4 视图之一 |
| `workbench-timeline` | 工作台 · 时间轴 | 4 视图之一 |

状态固定为 dark / standard（expert=false），工作台为 `R4场景删除撤销验收` / Revision 16。六个公共页面的 header project 字段在非工作台页为 null（页面自身仍显示当前项目）；工作台四个视图均识别为工作台与正确 view。

## 各视口

D1 1920×1277 / D2 1440×900 / D3 1366×768 / D4 1280×820 / D5 1100×800 / D6 960×640。
每个视口均有上述 10 状态截图，文件命名 `<D档>-<state>-<宽>x<高>.png`。

几何检查：所有 60 captures `overflow.x=false`、`overflow.y=false`。可见 stage 的视图里，最小 stage 为 animation 454×359、timeline 454×174（均在 D6）；brief/storyboard 不渲染 stage 区域，不是漏拍。

## 与旧时间轴基线的一致性

对比 `reports/ui-baselines/2026-12-23-r4-workbench/`：

- D1、D2、D3、D5、D6 的 `workbench-timeline` PNG SHA-256 与旧基线**完全相同**。
- D4 的 PNG 有 34 个像素不同（最大通道差 9），差异包围盒 (257,626)–(968,657)；两边的 DOM state、区域尺寸与 overflow 完全相同，属细微绘制/焦点差异，不是布局变化。因此不宣称绝对 bitwise determinism。

## 产物

- `reports/ui-baselines/2026-12-23-r4-desktop-matrix/manifest.json`
  - `captures[60]`: id/stateId/width/height/screenshot/bytes/sha256/state/overflow/regions
  - `summary`: captures=60, horizontalOverflow=0, verticalOverflow=0
  - `sharedStates`: 每个 state 的真实 page/view/theme/expert/project/revision
- 目录：`reports/ui-baselines/2026-12-23-r4-desktop-matrix/`，60 PNG，共 6,644,299 字节。

## 复现

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9333'
Start-Process <dist>\bin\autov-desktop.exe
node scripts/capture-ui-baseline.mjs --port 9333 --preset desktop --states all `
  --out reports/ui-baselines/2026-12-23-r4-desktop-matrix
```

`--states` 支持：`current`（默认旧行为）、`views`、`pages`、`all`，或逗号分隔 state id。
脚本通过 `.rail-item[data-icon]` 与 `.view-tab` 的 DOM click 切换，等待 `aria-current=page` / `aria-pressed=true` 后截屏；不写 Host 数据；结束时 `Emulation.clearDeviceMetricsOverride` 恢复窗口视口。

## 范围与遗留

- 覆盖的是 desktop D1–D6、dark/standard、demo 项目 Rev16 的 10 个主状态；不包含 light 主题、expert 模式、modal/drawer 展开、hover/focus、错误注入等额外状态。
- 移动端另有 `reports/ui-baselines/2026-12-23-r4-workbench-mobile/`（M1–M3）。
- 本轮机器验证了截图尺寸、文件 hash、状态身份与 layout overflow；未对每张图做主观视觉审查。

相关补充状态见 [变异/变体截图报告](../../../reports/S1-2026-12-23-v096-r4-ui-desktop-variants.md)：light/expert/candidate drawer/assistant drawer/focus/hover，36 张，0 overflow。


> 2026-12-23 已按 a11y 后提交 3b86d79 刷新（timeline contrast 等样式已变化）；旧 hash/字节数留作历史对照。

## 后续：D6 短窗口 stage 优化

D6 的 workbench-animation stage359→400、timeline174→215；其余不变。matrix 60 张重拍（39相同/21变化，其中实质 stage变化2个state，其余为像素漂移）。见 [D6 报告](S1-2026-12-23-v096-r4-ui-desktop-d6-density.md)。

## 后续：R4-UI-28 干净重启后的基线纠正

UI27 验证手动展开 storyboard 左栏后重拍，使旧 matrix storyboard states 带展开态；R4-UI-28 重启恢复默认后重新捕获：matrix 60（31 same/29 changed）、variants 48（7 same/41 changed），storyboard 6档 leftPane=null，timeline6档 leftPane保留。见 reports/S1-2026-12-23-v096-r4-ui-28-candidate-preview.md。
