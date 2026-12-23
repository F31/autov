# R4-UI-28：Candidate 修改预演卡片

日期：2026-12-23
源提交：`5051e6b`（capture 时 sourceDirty=true，含随后提交的 R4-UI-28）

## 范围

V0.9.6 §22.1.2：“预演展示原值、新值、目标及影响，支持确认、放弃和稍后查看。编辑抽屉关闭不丢候选。”

Host `PreviewChangeResult` 真实字段：proposal_id、targets、base_revision_id、command_digest、input_drafts、changed_objects、affected_scene_ids、warnings、missing_requirements、disposition。**响应本身没有 before 字段**；本轮从本次 preview 请求的 commands + 当前 composition 推导 before，无法读取时显示“—”。

## 实现

- 新增 `preview-summary.mjs`
  - `buildPreviewChanges(commands, composition)`：为 18 类 preview command 生成 labelKey / target / before / after
  - 支持 text、duration、opacity、transform、add/remove scene/layer/animation、primary placement、clip timing/source range、track flags、add/remove track/clip
  - 未知 command fallback：before="—"，after=截断 JSON；不猜测
- `candidate-controller.mjs`
  - 新增只读 `previewCommands` getter（最近一次成功 preview 的真实请求 commands）
- `candidate-panel.mjs`
  - preview 时渲染统一 `.candidate-preview-card`：
    - “待采用修改” + “尚未采用” badge
    - “基于 rev-…-21”
    - 真实 targets（项目/场景/脚本段/组件实例）
    - 变更行：命令标签、目标、**原值 → 候选值**
    - 原 `candidates.impact` 计数（objects/scenes/warnings）
    - warnings / missing_requirements 列表（有则显示）
    - 关闭抽屉不丢候选的说明
  - actions：采用候选（primary）、取消候选、稍后查看（仅传入 callback 时）
  - 高级命令 JSON 仍在 expert-only `<details>`，普通用户不被命令 JSON 干扰
- `app.mjs`：传入 `previewCommands`、当前 `composition`、`onLater: closeActiveToolPanel`
  - 稍后查看只关闭抽屉，保留 preview；回焦 `tool.candidate`
- `styles.css`：candidate card / change rows / warning sections / actions
- i18n：新增 18 个 command 名称、目标类型、before/after、pending/warning/missing/later 中英文
- tests：
  - helper：text、duration、transform、track flags、unknown fallback 的纯函数断言
  - card：base/target/before/after/warnings/missing/稍后查看
  - **Node 243 passed**

## 真机验证（protocol 20，D4 1280×820，Revision 21）

流程：storyboard → 选择文本层 `layer-1797970237899-3` → 将 `新文本` 改为 `R4 UI28 预演文本` → 点击“预演文本修改”→ 打开候选抽屉。

实际卡片内容：

- 状态：待采用修改 · 尚未采用
- 基于：`rev-c2ec35622c31-21`
- 目标：场景 `scene-1797970225951-1`
- 变更：“修改文本”，目标 `scene-... / layer-...`
- 原值：`新文本` → 候选值：`R4 UI28 预演文本`
- 影响：1 个对象 · 1 个场景 · 0 条警告
- 提示：尚未采用；已采用版本保持不变。关闭抽屉不会丢失本次候选，可从顶部“候选”重新打开。
- 按钮：采用候选 / 取消候选 / 稍后查看
- 此预览没有 warnings / missing_requirements，故列表不渲染
- 点击“稍后查看”：tool drawer 关闭，焦点回到 `tool.candidate`；重新点击顶部候选，卡片与预览仍在
- 前后 `.revision-badge` = Revision 21（未采用，不写 Revision）
- 卡片 D4/D6 无 overflow；D6 960×640 卡片保留
- 卡片状态 axe：violations=0；incomplete=1（color-contrast，未自动判定）

## 基线（修正）

UI27 验证时手动展开了 storyboard 左栏，随后重拍把该展开态带进了一轮 baseline（`regions` 中 6 个 storyboard capture 的 `leftPane` 非空）。UI28 开始重启后恢复默认（storyboard 左栏收起），已用干净重启的 all/variants 捕获作为规范基线：

- matrix：60，31 same / 29 changed（与上一轮基线对比）
- variants：48，7 same / 41 changed
- 规范 manifest 的 storyboard 6 档 `leftPane` 全为 null；timeline 6 档左栏都保留
- 其余集合未受预览分支影响

## 截图

- `reports/ui-baselines/2026-12-23-r4-candidate-preview/D4-candidate-preview-1280x820.png`
- `reports/ui-baselines/2026-12-23-r4-candidate-preview/D6-candidate-preview-960x640.png`

## 检查 / 构建

- Node **243 passed / 0 failed**
- OpenSpec strict **8 passed**
- 未改 Rust；既有 Rust 391 / 2 ignored 不回退
- desktop rebuild 4m29s；zip **26,154,862 bytes**
- SHA-256 `8913abda4317347a3cbebd6e04a73702122f7e13d08f239ebcd6dacb22f293dc`
- 当前运行 Host 39216 / desktop 52220（干净重启后；同包）
- 后续：R4-UI-29 modal/dialog 统一层
