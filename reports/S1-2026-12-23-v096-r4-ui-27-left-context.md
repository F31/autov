# R4-UI-27：左栏按视图上下文 v1

日期：2026-12-23
源提交：`fa3948b`（capture 时 sourceDirty=true，含随后提交的 R4-UI-27）

## 范围

V0.9.6 §22.1 四视图左栏表：

| 工作区 | 左栏期望 |
|---|---|
| 创作方案 | 项目资料和可用素材 |
| 脚本分镜 | 默认收起，可定位镜头或引用资料 |
| 动画编辑 | 素材、组件、场景层级 |
| 时间轴 | 轨道或素材导航 |

本轮只调整左栏主 tab 的内容/标题：tab id 仍为 `structure`（保持 `left.tab.structure`、UI 状态与切换逻辑），文案随 view 变化；“草稿” tab 继续保留。没有新增 Host 请求或写路径。

## 实现

- `workbench-left-pane.mjs`
  - 新增 props：`view`（默认 animation）、`tracks`、`assets`
  - 主 tab 文案：
    - brief → `资料`
    - storyboard → `镜头`
    - animation → 原 `结构`
    - timeline → `轨道`
  - 主面板标题：
    - brief → `项目资料`
    - storyboard → `镜头导航`
    - animation → 原 `场景列表`
    - timeline → `轨道导航`
  - brief：读取真实 `project.goal`（标题/描述/画幅/fps/目标时长）；读取真实 `projectAssets`（可用素材数量、asset_id），无素材走空态
  - timeline：显示主场景轨镜头数 + composition.tracks 的真实 kind/片段数列表；无轨道走空态
  - animation：保留场景/层树与现有添加/删除操作，新增真实 summary（场景/图层/可用素材计数）
  - storyboard：保留原有场景/层定位与操作；默认收起由既有 workspaceUi 控制
  - structure/drafts 的 tab role、aria、focus keys、点击语义保持
- `app.mjs`：传入 `view: context.view`、`tracks: revision.composition.tracks`、`assets: assetsController.projectAssets`
- `styles.css`：新增左栏 context block / h4 / note / track row 样式
- `i18n.mjs`：新增中英上下文标题、空态与计数文案
- 测试：
  - 新增四视图左栏内容测试（brief 目标/素材、timeline 轨道、storyboard 镜头、animation summary）
  - 现有结构操作测试切到 animation（不再假设 brief 有结构操作）
  - Node **241 passed / 0 failed**

## 真机验证（protocol 20，Revision 21，D4 1280×820）

| 视图 | 实测 |
|---|---|
| 时间轴 | 左栏打开；tab `轨道/草稿`；h3 `轨道导航`；主场景轨：3 个镜头；1 条旁白轨/1 个片段；无场景树 |
| 创作方案 | 左栏打开；tab `资料/草稿`；h3 `项目资料`；2 个 context block：当前目标 `R4 时间轴时点验收` + 可用素材空态 |
| 脚本分镜 | 切视图后左栏默认不存在（`leftToggle aria-expanded=false`）；点开左栏后 tab `镜头/草稿`，h3 `镜头导航`，3 个 scene row |
| 动画编辑 | tab `结构/草稿`；h3 `场景列表`；summary `场景 3 · 图层 2 · 可用素材 0`；场景/层树与添加控件仍在 |

- D6 动画编辑：summary/场景树保留，scroll 960/960、640/640，无 x/y overflow
- 四视图切换不动 Host/Revision；没有新增左侧输入
- 全桌面基线六集合重拍后所有 state `overflow.x/y=false`（bad=0）

## 可访问性 / 基线（更正后的准确统计）

- UI27 all states：60 captures，**0 violations / 60 color-contrast incomplete rules / 514 incomplete nodes**
- UI27 variants：48 captures，**0 violations / 48 incomplete rules / 441 nodes**
- D4 子集：10 captures，0 violations / 10 incomplete rules / 76 nodes
- 新增 `.left-context` 元素未出现在任何 incomplete 目标中
- 更正：UI26 报告/进度文本曾误写 variants `0/0`，应为 **0 violations / 48 incomplete rules / 441 nodes**；已改正文；`after-ui26-variants-axe.json` 实际数据未变
- 基线集合变化：
  - current 6 → 6 changed
  - matrix 60 → 29 changed
  - variants 48 → 40 changed
  - overlays 18 → 14 changed
  - faults 6 → 0 changed
  - fault-export 6 → 6 changed
  - 所有 manifest sourceCommit `fa3948b` dirty=true
- 审计：`reports/ui-audits/2026-12-23-r4-axe/after-ui27-all-axe.json`、`after-ui27-variants-axe.json`

## 截图

- `reports/ui-baselines/2026-12-23-r4-left-context/D4-left-timeline-1280x820.png`
- `reports/ui-baselines/2026-12-23-r4-left-context/D4-left-brief-1280x820.png`
- `reports/ui-baselines/2026-12-23-r4-left-context/D4-left-storyboard-1280x820.png`
- `reports/ui-baselines/2026-12-23-r4-left-context/D4-left-animation-1280x820.png`

## 检查 / 构建

- Node **241 passed / 0 failed**
- OpenSpec strict **8 passed**
- 未改 Rust；既有 Rust 391 / 2 ignored 不回退
- desktop rebuild 3m10s；zip **26,151,931 bytes**
- SHA-256 `d4746df1c08b870b35feda964d3b19fbf6658a331e1b34b7d710234e274df2ea`
- Host 53172 / desktop 28152
- 后续：R4-UI-28 Candidate 预演卡片 → R4-UI-29 modal/dialog

## 基线纠正（UI28 2026-12-23）

本回执重拍时沿用了 UI27 验证中手动展开的 storyboard 左栏状态，导致 matrix/variants 的 storyboard `regions.leftPane` 非空；UI28 重启后已重新按默认收起状态重拍。规范 baseline 以最新提交为准，UI27 功能仍按默认收起。
