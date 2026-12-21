# V096 R4 真实 GUI 验收记录（2026-12-21）

## 授权与方式

- 用户于 2026-12-21 明确批准 CUA 访问当前 Autov 桌面窗口进行真实 GUI 验收。
- 使用 `cua.getCapabilities()` 确认 Windows / accessibility + screenRecording 权限、sessionLocked=false；`systemInput=false`、`keyboard=['window']`。
- 通过 `cua.listApps` → `cua.getApp(autov-desktop.exe)` → `getWindows` → `getWindow` → `show()`（Level 3 恢复最小化窗口）→ `getAccessibilityTree({details:true})` 进行真实窗口读取；通过 UIA `invoke` / `setValue` 与 `pressKey('Escape')` 进行真实操作。
- 本轮模型不支持图片输入：`getScreenshot()` 返回 `MODEL_DOES_NOT_SUPPORT_IMAGES`，因此本轮**没有新的截图证据**，以下证据均为真实 Autov 窗口的可访问性树（Document 文本 / 控件 id / focused 状态）。
- 环境：`E:\projects\autov`，分支 `build-base-v092`，demo workspace `target/autov-demo-workspace`，Core Host 与桌面均为最新打包产物（25,712,776 字节，SHA-256 `fbe84e0cf230e0f220b890f00462ba1cc5a676216a9f4e01adfd317ca6baaae8`）。

## 真实 GUI 已验证链路（验收项目：R4真实验收-20261221）

1. **新建项目（发现并修复阻断）**
   - 现象：点击“创建项目”显示“创建项目失败”，列表仍只有演示项目。
   - 原因：Tauri bridge 发送 `method:"create_project"`，但 HostRequest serde 标签是 `project_create`。
   - 修复后：`setValue` 新项目名 → invoke 创建项目 → 自动进入工作台，显示 `Revision 1`、空场景列表、空脚本列表、时间轴旁白/字幕“未绑定”缺口文案。
2. **候选添加场景**
   - 点击“添加场景” → 打开“候选”工具抽屉（看到“采用候选”）→ invoke 采用 → Revision 1 → **Revision 2**，场景列表出现 `scene-1797821136144-1 · 0 个图层 · 5.0 秒`。
3. **候选添加文本层**
   - 输入新文本层内容“这是真实验收口播文本” → 点击“添加文本层” → 候选抽屉显示“影响 1 个对象” → 采用 → Revision 2 → **Revision 3**。
   - 场景为 1 个图层；故事板显示“口播：这是真实验收口播文本”；脚本列表出现“scene-1797821136144-1 · 这是真实验收口播文本”；画布显示真实文本。
4. **草稿自动保存**
   - 在“草稿内容”输入“验收草稿：自动保存测试”。
   - 出现真实 Host 草稿 `draft-4b7432e2453928b97c63fd2e · 序号 1`，状态显示“已保存”“草稿已存本机·未采用”。
   - 点击脚本行后曾出现“保存中…”卡住 → 修复（见缺陷 2）后再次点击脚本行，保持“已保存”。
5. **重启恢复**
   - 停止并重启 Host/桌面（同一 workspace）后，直接恢复项目 `R4真实验收-20261221`、Revision 3、选中真实文本对象 `layer-1797821152224-3`、草稿 `draft-… 序号 2` 与输入内容；状态“已保存 / 草稿已存本机·未采用”。
6. **脚本行与唯一 Inspector**
   - 点击脚本行“scene-1797821136144-1 · 这是真实验收口播文本”后选中真实文本对象（对象 `layer-1797821152224-3`）。
   - 切到“脚本分镜”视图后右栏只显示文本 Inspector（选中文本、选中片段的替换文本、替换选区、预演文本修改），没有候选/检查/导出堆叠。
7. **检查/导出工具抽屉与导出绑定**
   - 打开“导出”抽屉 → invoke“准备导出” → 显示“Revision 3 · 1 个场景 · 5.0 秒”“存在 1 份未采用草稿”，以及“查看草稿”“继续导出已采用版”。
   - invoke“继续导出已采用版” → 显示“已绑定 Revision 3”“本次导出已忽略草稿 1 份”。
8. **Escape 关闭工具抽屉**
   - 打开导出抽屉后 `win.pressKey('Escape')` → 抽屉关闭，真实 focused 控件回到“导出”按钮（修复见缺陷 4）。
9. **添加场景进入主场景轨**
   - 修复后再次“添加场景” → 采用候选 → Revision 3 → **Revision 4**，总时长 10.0 秒；时间轴“画面”出现 `镜头 scene-1797822507658-1 · 0.0s 起 · 5.0s`（修复见缺陷 5）。

## 真实 GUI 发现并修复的缺陷

| # | 现象 | 原因 | 修复 |
|---|---|---|---|
| 1 | 点击创建项目总是失败 | bridge 用 `create_project`，HostRequest 标签是 `project_create` | 改 tauri-bridge 方法标签；新增与 `api.rs` HostRequest 枚举标签对账的契约测试，防止其它 method 漂移 |
| 2 | 点击脚本行后卡在“保存中…” | 选场景/图层会递增 EditorContext.generation；草稿保存回执用 `isCurrentResponse` 判断被当作过期丢弃 | drafts-controller 用 controller epoch（reset 递增）+ projectId 判定回执；已保存且无新输入时 flush 不再重发；新增中途 generation 变化测试 |
| 3 | Revision 加载存在同类风险 | revision-controller 同样用 generation 判定回执 | 改为 controller epoch + 当前 projectId/revisionId 判定；新增 generation 变化仍应用回执测试 |
| 4 | 真实按 Esc 不能关闭工具抽屉 | keydown 挂在 `#app` 根节点；真实焦点在 Document/body 时事件不经过它 | 存在 `document.addEventListener` 时改挂 `document`，测试 FakeDocument 同步模拟；真实 GUI 验证焦点回到导出按钮 |
| 5 | 添加场景后时间轴仍为空 | `add_scene` 只创建场景；Host 合同测试表明需要另外 `set_primary_placement` | `requestAddScene` 支持可选 sequential placement；`candidate.previewAddScene` 在同一预览批次追加 `set_primary_placement`（追加新稳定 scene id，保留 constraints） |

## 自动化验证

- 前端 Node 测试：**154 passed / 0 failed**（含新增的 method 标签对账、草稿 epoch 回执、revision epoch 回执、add_scene + placement 复合预览测试）。
- OpenSpec strict validate：8 passed / 0 failed（本轮代码与文档提交前执行）。
- Rust 全量基线：此前 381 passed / 0 failed / 2 ignored；本轮为前端与桥接修复，未重跑 Rust 全量。

## 仍未完成 / 未运行

- 当前模型不支持图片输入，真实 GUI 截图证据未取得；仍需要支持图片的模型或人工截图补充。
- 完整 Tab 键盘环、读屏语义、两窗口并发写入、存储已满故障注入、真实本地模型推理、真实媒体解码/视频播放仍为 not_run。
- 真实 GUI 中发现的旧验收项目 `R4真实验收-20261221` 第一个场景是在 add_scene 修复前创建，因此其主轨只有第二个场景；这是历史状态，不影响新修复的行为。未删除或改动演示项目数据。
- 本轮仅将真实 GUI 通过的部分子项记录为验收证据；R4/Base 任务整体仍保持未完成，未勾选总体任务。

## 追加真实 GUI 验证（同一验收窗口，未改代码）

10. **动画添加/移除**
   - 切到“动画编辑”视图，选中文本对象后，右栏唯一显示“对象属性 / 图层动画 / 添加图层动画（预演） / 变换参数”等；无其他工具面板堆叠。
   - 在 Spinner“动画结束时间（秒）”= 2、“动画结束值”= 0.25 后 invoke“预览添加动画”：显示“动画 opacity：1 → 0.25（2 秒）”“影响 1 个对象”。
   - 采用后 Revision 4 → **Revision 5**；图层动画显示 nimation-1797822653576-3 · opacity · 2 个关键帧 / 0.00s → 1 / 2.00s → 0.25，并出现“预览移除此动画”。
   - invoke“预览移除此动画”→显示移除动画预览→采用后 Revision 5 → **Revision 6**，恢复“该图层尚无动画”。
11. **设置页本地 AI 边界**
   - “设置”页显示“本地 AI 未启用：助手保持手工路径，不会发起任何推理请求。”以及“本地 OpenAI 兼容端点（默认关闭）/只允许本机回环 HTTP 端点；不内置远程目的地、密钥或默认模型调用。”
   - 真实 GUI 在 Base URL 填 http://example.com/v1、模型名 demo-model，点击“保存本地 AI 设置”→显示“设置无效：请填写本机回环 HTTP Base URL 与模型名称。”，未启用 AI。
12. **未配置 AI 助手边界**
   - 返回工作台 invoke“AI 助手”：显示“模型推理尚未接入；可继续使用右侧手工预演路径。当前选区：对象 layer-1797821152224-3 / 打开选中文本预演 / 关闭助手”，未出现生成/快捷动作按钮。

本轮追加验证未发现新的运行时代码缺陷，未改动运行时代码；前端 Node 测试仍为 154 passed / 0 failed，部署包仍为 fbe84e0c…（25,712,776 字节）。
