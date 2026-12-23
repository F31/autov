# R4-UI-33：空 / 错 / 加载态统一

日期：2026-12-23
基线源提交：`e593660`（capture 时 sourceDirty=true，含随后提交的 R4-UI-33）

## 实现

### 统一 state-panel 组件

新增 `components/state-panel.mjs` `renderStatePanel`：

- 统一 `<section class="state-panel state-panel-{loading|empty|error|info}">`
- h2 标题 + 可选 hint + 可选 action button
- loading：`role=status` + `aria-busy=true`，marker 脉冲（reduced-motion 下停止）
- error：`role=alert`
- empty/info：`role=status`
- 可选真实 `onAction` / `actionFocusKey`
- 纯展示“已注入的真实状态”，不执行重试或改 Host 数据（操作由调用方 callback 完成）

### 接入页面

- `home-page.mjs`：0 项目最近列表 → empty state-panel
- `projects-page.mjs`：搜索/筛选 0 结果 → empty panel（有筛选时 hint 改为过滤提示）
- `materials-page.mjs`
  - !hasProject → info panel
  - loading/idle → loading panel
  - failed → **error panel**（以前误用 `materials.empty`），真实 “素材库读取失败” + hint + retry
  - empty → empty panel
  - 新增 `onRetry`
- `jobs-page.mjs`
  - !hasProject → info panel
  - loading/idle → loading panel
  - failed → error panel（以前误用 `jobs.empty`），真实 “任务列表读取失败” + hint + retry
  - empty → empty panel
  - 新增 `onRetry`
- `delivery-page.mjs`
  - scope all / project 两条加载、失败、0 记录都改用 state-panel
  - failed → error panel（以前用 menu.deliveriesUnavailable） + retry
  - chooseProject → info panel
  - 新增 `onRetry`
- `app.mjs`
  - workspaceProjects loading / hostMissing / loadFailed → state-panel
  - loadFailed 重试仍调用真实 `workspaceProjects.load()`
  - onRetry: materials → `assetsController.loadLibrary()`；jobs → `jobsController.load()`；delivery → 当前 scope 的 loadAll/loadCurrent
  - 删除页面里的裸 p / 裸 retry 实现
- i18n：新增中英状态 hint、loadFailed、empty hint、chooseProjectHint 文案
- CSS：统一 state-panel 卡片/颜色/间距/loading 动效
- 保留：所有 inline 保存、候选、检查、导出状态继续用原 `statusMessage`，不混为页面级 state-panel

## 测试

新增：

- `state-panel` loading/error 的 role、aria-busy、action 与 focus key
- materials/jobs/delivery failed state 都渲染 error panel，点击 retry 触发注入回调

Node：**246 passed / 0 failed**

## 真机验证（D4 1280×820，dark，Revision 21）

- materials（当前 0 个可见素材）：
  - `.state-panel.state-panel-empty`
  - role=status
  - 文案：`当前查询没有可见素材` + hint
- projects：输入无匹配搜索值
  - `.state-panel.state-panel-empty`
  - 文案：`暂无项目` + 无匹配过滤 hint
- jobs：通过 Tauri callback fault injection 让下一次 list_project_jobs 失败
  - `.state-panel.state-panel-error`，role=alert
  - 文案：`任务列表读取失败` + `请重试；任务状态不会被修改。` + retry 按钮
  - 点击 `[data-focus-key="jobs.retry"]` 后加载成功，state-panel 消失，2 条 job 恢复
- 全局 loading/hostMissing/loadFailed 和 materials/delivery error 路径由单测覆盖；本轮真机重点触发 materials/projects 空态和 jobs 失败重试

## 无障碍 / 视觉 gate

- after UI33 all 60 captures：**violations=0 / 60 incomplete rules / 514 nodes**
- after UI33 variants 48：**violations=0 / 48 rules / 441 nodes**
- 新 state-panel 未引入 axe violations
- 视觉 gate：
  - 当前 selection（clip）与上一轮基线 selection（layer）不同先报 96 张差；重新以当前 selection 拍基线
  - 最终 gate：144 screenshots、102 same、42 minor noise、0 regression/missing/extra/stateMismatch，passed=true
  - 6 组基线已按 UI33 与当前 selection 重拍

## 产物

- `reports/ui-baselines/2026-12-23-r4-state-panels/`：UI33 真机空/错态证据图
  - `D4-projects-search-empty-1280x820.png`
  - `D4-materials-empty-1280x820.png`
  - `D4-jobs-error-panel-1280x820.png`
  - 注意：CDP 截图在 Windows DPR1.5 下为 1920×1230 物理像素（CSS viewport 1280×820）
- `reports/ui-audits/2026-12-23-r4-axe/after-ui33-all-axe.json`
- `reports/ui-audits/2026-12-23-r4-axe/after-ui33-variants-axe.json`
- `target/ui33-visual-diff/diff/summary.json`（本轮 gate 结果）

## 检查 / 构建

- Node 246 passed
- OpenSpec strict 8 passed
- 未改 Rust；既有 Rust 391 / 2 ignored
- desktop rebuild 4m14s；zip **26,160,397 bytes**
- SHA-256 `cc464b3c8f20d2fe1bfd4bc8b848dc5dd0435dc3aa9feebad0a36295cff628e5`
- 当前运行 Host 2600 / desktop 27972
- 后续：R4-UI-34 真实缩略/预览接入（依赖 renderer）
