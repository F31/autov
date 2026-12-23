# R4-UI-24：我的项目 · 列表 / 卡片切换

日期：2026-12-23
源提交：`c54a31d`（capture 时 sourceDirty=true，含随后提交的 R4-UI-24）

## 范围

V0.9.6 §22.1 要求“我的项目 … 支持搜索和列表、卡片切换”。本轮只做**桌面端**，不涉及移动端。

## 实现

- `project-operations-controller.mjs`
  - 新增 UI-only `viewMode: "grid" | "list"`，默认 `grid`
  - `setViewMode`：非法值忽略；仅改 render，不写 Host/Revision
  - 跨页面导航保持该视图状态
- `app.mjs`：把 `projectOps.viewMode` / `onViewModeChange` 注入 projects page
- `projects-page.mjs`
  - 新增 `.project-view-toggle`（role=group，aria-label=项目显示方式）
  - 两个 aria-pressed 按钮：`卡片` / `列表`，focus key 分别 `projects.viewMode.grid/list`
  - 同一份 project card 数据：grid 走 `.project-grid`，list 走 `.project-list`；卡片加 `project-card-list`
  - 搜索、状态筛选、有草稿筛选、全部项目操作不变
- `styles.css`
  - toggle 造型、选中态；list 紧凑横向行，隐藏首字封面 pseudo，保留所有文字/动作
- i18n：`projects.viewModeLabel`、`projects.viewMode.grid`、`projects.viewMode.list` 中英

## 真机验证（protocol 20，Tauri desktop）

- D4 1280×820：`projects` 页 11 个项目
  - 默认 grid：`.project-grid` 11，`.project-list` 0；卡片按钮 aria-pressed: grid=true / list=false
  - 点列表：`.project-list` 11，`.project-card-list` 生效；卡片数仍 11
  - aria-pressed 切换正确（grid=false / list=true）
  - 去首页再回项目：仍有 `.project-list`，11 项（页面内 UI 状态保持）
  - 切回卡片：grid 11；再回工作台时间轴
  - 无横向 overflow（scrollWidth 1280 / innerWidth 1280）
- D6 960×640 列表：11 项，`.project-list`，无 x/y overflow
- D4 列表 axe：violations=0；incomplete=1（color-contrast；自动无法判定，未当 pass）
- 既有 Host/Revision 不因 toggle 写入

## 重要上下文：Host head 已到 Revision 21

验证时 Host 头为 **Revision 21**，不是此前的 16。只读 workspace DB 显示 17–21 是 2026-12-23 17:12:39 的 5 次 `workbench-adopt-...` 采用（`workbench-adopt-...-1..5`）；早于本轮实现/构建。视图切换 `setViewMode` 无 Host 调用路径。

因此旧 Rev16 截图与当前数据内容不同，不能按 PNG hash 判为 UI 回归。全部桌面基线已统一重拍为 Rev21。

## 截图 / 基线

- 新证据图（directory `reports/ui-baselines/2026-12-23-r4-projects-view/`）：
  - `D4-projects-grid-1280x820.png`
  - `D4-projects-list-1280x820.png`
  - `D6-projects-list-960x640.png`
- 全量桌面基线（sourceCommit `c54a31d`，captured working tree dirty）：
  - current 6、desktop-matrix 60、variants 48、overlays 18、faults 6、fault-export 6
  - 全部 workbench 状态的 revision=Revision 21；fault bridge 为 expected “尚未采用内容” error state
- previous Rev16 baseline 仍可经 git history 查。

## 检查 / 构建

- Node **238 passed**（新增 controller viewMode 与 projects list toggle 测试）
- Rust **391 passed / 2 ignored**（未改）
- OpenSpec strict **8 passed**
- desktop rebuild 4m13s；zip **26,148,191 bytes**
- SHA-256 `b6b67e73107abcff14f077c340dfc040258f8784ef50d83f5f6a7980c9d4b388`
- Host 38328 / desktop 41036
- 后续：R4-UI-25（任务中心真实进度条）→ R4-UI-26（首页入口）→ R4-UI-27（左栏按视图上下文）
