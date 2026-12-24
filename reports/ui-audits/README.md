# 人工验收清单（`reports/ui-audits/`）

本目录存放 UI/UE 优化的人工验收记录与通用验收清单模板，配合自动化审计（axe / 键盘扫描 / 对比度 / 视觉 diff）使用：自动化读数回答「有没有违规」，本清单回答「符不符合产品与设计规范」。

## 目录约定

- `template-view-acceptance.md`：**通用模板**（每个视图一份，复制后填写）。条目前置 `[ ]` / `[x]`，并在括号内写证据来源（截图文件名、审计 JSON 字段、目视复核结论）。
- `<YYYY-MM-DD>-<主题>-acceptance/`：某批优化的已填写验收记录，例如 `2026-12-24-phase-d-acceptance/summary.md`。一个批次一个目录，目录内放 `summary.md`（必要时附裁剪截图或衍生读数）。
- 历史批次目录（`2026-12-23-r4-axe/`、`2026-12-23-r4-keyboard-a11y/`、`2026-12-23-r4-visual-diff/`）保留原有机器读数，不迁移不改名。

## 模板使用方法

1. 复制 `template-view-acceptance.md` 为 `reports/ui-audits/<批次>/<view>.md`，或在同一个 `summary.md` 中按视图分节填写（视图少时推荐后者）。
2. 每个视图逐条勾选；**无法用证据支撑的条目保持未勾选并写明原因**，不得以「看起来没问题」代替证据。
3. 每条勾选须能追溯到三类证据之一：① 截图（`reports/evidence/ui-gap-2026-12-24/phase-*/<state>.png`）；② 审计读数（`axe-report.json` / `keyboard-audit.json` / `motion-audit.json` / `contrast-audit.json` / `report.json` 的字段）；③ 人工目视复核（写明复核了哪张图、看了什么）。
4. 本目录的清单与 `reports/S1-*-phase-*.md` 实施报告互相引用：报告记录改动与读数，清单记录逐视图验收结论。

## 「三件套」硬性判定（方案 §8 Phase D 固化）

| 条目 | 通过标准 | 常见不通过示例 |
| --- | --- | --- |
| 无原始 ID 上屏 | 可见标题与正文中不出现 `scene-*`、`job-*`、`plan-*`、`track-*`、`asset-*`、`issue-*`、`acceptance-*`、`rule_set`、`input_digest` 等机器标识；如需对照，只能出现在标注「技术详情」的可展开区（`details.checks-tech`）内 | 卡片标题显示 `scene-e1`；素材副标题直接显示 `asset_id`；任务标题显示 `acceptance-job-…` |
| 每视图唯一主操作 | 每个视图（含页面头/工具条）至多一个 `primary` 按钮，且它是该视图的主线动作；其余动作为 `secondary` / `quiet` / `icon` | 项目卡同时出现 4 个同权重按钮；浮层里出现两个 `primary` |
| 空状态三件套 | 空/加载/失败/降级状态均有布局：**标题 + 说明 + 下一步**（可选主按钮）；不出现空白页或只有一行小字 | 空列表只显示「暂无数据」；加载失败后无重试/回退入口 |
