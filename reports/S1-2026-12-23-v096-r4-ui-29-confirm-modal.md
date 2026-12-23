# R4-UI-29：Modal / dialog 统一层

日期：2026-12-23
源提交：`9e32c22`（capture 时 sourceDirty=true，含随后提交的 R4-UI-29）

## 范围

V0.9.6 §22.1.2 / R4 指南：对话框要优先接收 Esc，Esc 优先关闭顶层对话框，再关闭抽屉；关闭后焦点回触发点；不只是靠颜色表达风险。

本轮建立一个可复用 dialog base，并只接入一个真实已有流程：**删除选中场景**。该动作仍不立即删除；点击后先生成 `remove_scene` 修改候选，采用仍需要后续候选卡的人工确认。

## 实现

- 新增 `components/modal.mjs` `renderConfirmDialog`
  - `.modal-backdrop` + `.modal`
  - `role="dialog"`、`aria-modal="true"`
  - `aria-labelledby` / `aria-describedby` 指向实际 title/message 节点
  - cancel（`modal.cancel`，初始焦点）/ confirm（`modal.confirm`，危险色）
  - backdrop 点击取消
- `app.mjs`
  - 新增 `pendingSceneRemovalId`
  - 左栏“删除选中场景”现在调用 `requestRemoveSceneConfirmation`，先 render modal，**尚未调用 preview**
  - 取消 / Esc / backdrop 取消：关闭 modal，回焦 `scene.remove`，不创建候选
  - 确认：才调用既有 `candidate.previewRemoveScene(sceneId)`，保留原 preview/adopt 语义
  - modal 打开时给 header/rail/projectbar/editorbody/statusbar 设置 `inert` 与 `aria-hidden=true`
  - keydown：modal 打开时优先处理 Esc 与 Tab/Shift+Tab，并在 modal 期间忽略其它 shortcut
  - `changeView` / `switchProject` 清除待确认 modal 状态
- `workbench-left-pane.mjs`：删除按钮增加 `data-focus-key="scene.remove"`
- i18n：modal 标题/说明/确认/取消的中英文
- `styles.css`：backdrop、dialog、actions、危险确认按钮
- tests：
  - renderConfirmDialog 单测：ARIA、labelledby/describedby、焦点 key、cancel/confirm/backdrop
  - App 测试：取消/Esc 不 preview；Tab/Shift+Tab trap；回焦 `scene.remove`；重新打开确认后才出现 `remove_scene` preview
  - **Node 244 passed**

## 真机验证（protocol 20，D4 1280×820，Revision 21）

打开：animation → 点“删除选中场景”：

- role=dialog, aria-modal=true
- title `移除这个镜头？`
- message `确认后会生成“移除镜头 scene-1797970225951-1”的修改候选。尚未采用，不会立即改变当前已采用版本；候选仍可在卡片中取消。`
- buttons：保留镜头（modal.cancel）/ 继续生成候选（modal.confirm）
- initial focus：`modal.cancel`
- 背景 editorbody `inert=true`、`aria-hidden=true`
- D4 axe：violations=0 / incomplete=1 color-contrast
- D6 960×640：不 overflow；截图留有

键盘路径（真实 CDP Input）：

1. Tab → `modal.confirm`
2. Tab → `modal.cancel`
3. Shift+Tab → `modal.confirm`
4. Esc → modal 关闭，焦点回 `scene.remove`
5. 取消按钮 → 关闭，焦点回 `scene.remove`
6. 点击 backdrop → 关闭，焦点回 `scene.remove`
7. 确认 → modal 关闭，等待 preview → 打开候选，出现 `remove_scene` 行，原值 scene id → 候选值 `—`
8. 确认后的候选状态仍未采用，revision badge 仍 `Revision 21`

Esc precedence（候选抽屉开着）：

- 同屏 tool drawer `修改候选` + modal：
  - Esc #1 → 只关闭 modal，tool drawer 仍在，焦点回 `scene.remove`
  - Esc #2 → 才关闭 tool drawer，焦点回 `tool.candidate`

## 基线

- 重启后含 UI29 的无 modal 状态与 UI28 规范 baseline 对比：
  - all 60：52 same / 8 hash drift；state JSON diff=0
  - variants 48：38 same / 10 hash drift；state JSON diff=0
  - 抽样漂移 max pixel diff ≤3（D1 projects 有一个 393px 小区域 max 160，state相同）
- 没有新增可见静态状态，因此未重拍已提交 baseline；无 modal 的截图仍有效
- 预览的 remove_scene 候选没有采用，无 Revision 写入

## 截图

- `reports/ui-baselines/2026-12-23-r4-confirm-modal/D4-confirm-remove-scene.png`
- `reports/ui-baselines/2026-12-23-r4-confirm-modal/D6-confirm-remove-scene.png`

## 检查 / 构建

- Node **244 passed / 0 failed**
- OpenSpec strict **8 passed**
- 未改 Rust；既有 Rust 391 / 2 ignored 不回退
- desktop rebuild 5m23s；zip **26,156,939 bytes**
- SHA-256 `d4d140b6df7e1266cd6b3fdcf0703968c5f94778ae8d0cd0dfa5bce694db700f`
- 当前运行 Host 10660 / desktop 47752（干净重启后的同包）
- 后续：R4-UI-30 axe incomplete 收敛 → R4-UI-31 键盘/读屏专项 → R4-UI-32 视觉 diff 门禁
