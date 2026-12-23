# R4-UI-25：任务中心真实运行进度条

日期：2026-12-23
源提交：`d462067`（capture 时 sourceDirty=true，含随后提交的 R4-UI-25）

## 范围

V0.9.6 §22.1：“任务中心显示运行进度和授权范围内的全部交付”。桌面端任务页已有真实进度文本；本轮补上可扫读的真实进度条，不改变 Host / Job / 取消 / 详情语义。

## 实现

- `jobs-page.mjs`
  - 每个 job row 的进度文本包入 `.job-progress`
  - 新增原生 `<progress class="job-progress-bar">`
  - 真实值：`max=progress.total_nodes`、`value=progress.completed_nodes`（0..total clamp）
  - `progress.indeterminate=true` 或没有有效 total 时：**不设 value**，文字改为“进度处理中…”，不造百分比
  - `aria-label="任务运行进度"`；`aria-valuetext` 与可见节点文本一致
  - `data-state=job.state`、`data-progress=determinate|indeterminate`
  - job rows 增加 `.job-row` class；list 三列为 `1.3fr / 1fr / 1fr`，避免长 terminal_reason 把进度条挤窄
- `styles.css`
  - 5px native progress、圆角、成功/失败/取消色、indeterminate shimmer（遵守全局 prefers-reduced-motion）
- `i18n.mjs`
  - 中英 `jobs.progressBarLabel`
- `format-components.test.mjs`
  - 既有 jobs 测试断言真实 max/value、data-progress、aria-label/valuetext
  - 新增 indeterminate 测试：无 value/value attr、aria-valuetext=“进度处理中…”、class job-row

## 真机验证（protocol 20，Tauri desktop）

当前真实 jobs（Revision 21）：

| job | state | nodes | progress value | data-state |
|---|---|---:|---:|---|
| job-2a21851bbc1d7bb68b8bc562 | failed | 0/2 | 0/2 | failed |
| job-76d1f28c7eb6dc1d88423053 | succeeded | 2/2 | 2/2 | succeeded |

- D4 1280×820：两条 bar 均 274×5px；aria-valuetext 分别为 `0/2 节点`、`2/2 节点`；无 overflow（scrollWidth=1280/innerWidth=1280，scrollHeight=820/innerHeight=820）
- D6 960×640：两条 bar 均 240×5px；无 overflow（960/960，640/640）
- D4 jobs 页 axe：**violations=0**；incomplete=1（color-contrast，未自动判定，不当 pass）
- 当前真实 jobs 都是 determinate；indeterminate 状态只有自动化测试覆盖，未宣称真实运行已见
- no Host write / no Revision change from this UI task

## 基线

matrix 重拍（sourceCommit `d462067` dirty=true；current 仍是 2026-12-23 状态）：

- 60 张中 19 hash 变化
- jobs 六档 D1–D6 是预期的大变化（bar + row layout）
- 其余 13 张为微小像素漂移（抽样 max diff ≤9；state/geometry 未变）
- 所有 job/revision/overflow 字段复用真实 Host：Revision 21

## 截图

- `reports/ui-baselines/2026-12-23-r4-jobs-progress/D4-jobs-progress-1280x820.png`
- `reports/ui-baselines/2026-12-23-r4-jobs-progress/D6-jobs-progress-960x640.png`

## 检查 / 构建

- Node **239 passed / 0 failed**
- OpenSpec strict **8 passed**
- 未改 Rust；既有 Rust 391 / 2 ignored 不回退
- desktop rebuild 5m24s（修正等宽后）
- zip **26,149,018 bytes**；SHA-256 `5e864dd9ef1b734e1671a2d8ae470c3c741c5291843be9cbef889966caec2e7e`
- Host 39888 / desktop 46960
- 后续：R4-UI-26 首页创建目标/导入入口 → R4-UI-27 左栏按视图上下文 → R4-UI-28 Candidate 预演卡片 → R4-UI-29 modal/dialog
