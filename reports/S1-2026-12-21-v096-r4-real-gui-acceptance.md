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

## 追加真实 GUI 验证（命名版本与检查面板）

13. **命名版本保存与恢复为副本**
   - 打开项目菜单（ExpandCollapse.Expand 调用，因该按钮暴露的是 ExpandCollapse 而非 Invoke）后显示：
     “保存与版本 / Revision 6 / 未采用草稿 1 份 / 命名版本 暂无命名版本 / 交付汇总 暂无交付 / 项目备份（生成项目备份、项目备份 JSON、从 JSON 恢复为副本）”。
   - 输入名称 送审前-验收-20261221 → 点击“保存命名版本”：出现 送审前-验收-20261221 · rev-a8fc2c4f5ffd-6 与“恢复为副本”按钮，提示“已保存命名版本”。
   - 点击“恢复为副本”：提示“已恢复为独立副本”。
   - 打开“项目”页显示 **3 个项目**：恢复出的副本（无草稿）、原项目（1 份草稿、上次位置：动画编辑）、演示项目；原项目与副本均为 R4真实验收-20261221，内容/草稿互不影响。
14. **视频检查面板与复查**
   - 打开“视频检查 · 0”工具抽屉：显示“检查问题 / 检查当前版本”、规则集 096-check-v1、输入 2fd6e174e90c、覆盖不完整、逐 scope coverage：
     - 合成：已执行 · 0 个问题
     - 资产：已执行 · 0 个问题
     - 策略：不适用 · 0 个问题
     - 任务：尚未生成 · 0 个问题
     - 交付：尚未生成 · 0 个问题
     - 草稿：已执行 · 1 个问题
     - 分析：不适用 · 0 个问题
   - 草稿预检问题：警告 draft.base_stale，目标为草稿 draft-4b7432e2…，消息“draft targets revision rev-a8fc2c4f5ffd-3 but project head is rev-a8fc2c4f5ffd-6”，建议“重新读取并预演后再采用该草稿”。
   - 点击“复查此项” → 真实 Host 返回并显示“复查结果：问题仍存在”。
15. **真实 GUI 发现并修复：检查状态文案误报**
   - 现象：面板显示“发现阻断问题”，但计数“错误 0 · 警告 0 · 提示 0 · 阻断 0”，覆盖不完整（任务/交付尚未生成）。
   - 原因：passed=false 时一律显示 checks.blocked；Host 定义 passed = complete && counts.blocking == 0。
   - 修复：checks-inspector 区分 locking>0→“发现阻断问题”、complete===false→“检查覆盖不完整，尚未全部验证；请查看未覆盖范围。”、其余→“检查发现问题，需处理（非阻断）”；计数行仍在未通过且未 stale 时显示。
   - 修复后真实 GUI 面板显示：“检查覆盖不完整，尚未全部验证；请查看未覆盖范围。/ 0 个问题 / 错误 0 · 警告 0 · 提示 0 · 阻断 0”，不再误报阻断。
   - 补充组件测试：incomplete 状态不出现 blocked；blocking 计数 >0 时才显示 blocked 与 countsDetail。Node 测试 155 passed / 0 failed。

最新构建：桌面壳重建 3m23s，zip 25,712,825 字节，SHA-256 05b09867efe89a61fca205c344cde411a3ce70a466b302c7ca7da73f0ee1b153。

## 追加真实 GUI 验证（时间轴视图与项目备份）

16. **时间轴视图**
   - 真实 GUI 切到“时间轴”视图：右栏唯一显示“编辑当前时间轴片段 / 时间轴与轨道 / 主场景轨：primary-scene-track / 顺序放置 · 1 个场景（scene-1797822507658-1）/ 当前 Composition 暂无附加轨道”。
   - 时间轴渲染真实镜头 clip “镜头 scene-1797822507658-1 · 0.0s 起 · 5.0s”；点击后其 `aria-pressed` 从 false 变为 true（视觉 clip 按设计选择 scene 选区）。
17. **项目备份生成**
   - 打开项目菜单 → invoke“生成项目备份”：真实 Host 返回备份 JSON 并填充“项目备份 JSON”文本域，内容包含 `format_version: 1`、`created_at_ms`、`workspace_id: default`、`source_project_id`、`source_head_revision_id: rev-a8fc2c4f5ffd-6`、`name: R4真实验收-20261221`、`goal` 等真实字段。
   - 未点击“从 JSON 恢复为副本”，未改动原项目数据。

## 同类根因修复：项目作用域回执

- 真实 GUI 草稿 bug 的根因是 EditorContext.generation 被各类加载/写回执共用，而 selection/view/playhead 变化都会 bump generation。
- 本轮对 app 注入项目作用域 `isCurrentProjectResponse`（仅比较当前 projectId），用于 workspaceProjects load/reloadProjects、deliveriesController、projectMenu、checksController、jobsController、assetsController 的加载与动作回执；候选 preview 仍使用严格 generation 隔离。
- candidate adopt/dismiss 写回执新增注入 isProjectCurrent（app 传项目作用域），选区变化不会卡在 adopting；preview 仍严格 generation。
- 新增测试：checks listChecks 在 loadChecks 期间 selection 改变 generation 回执仍应用（顶栏变 Video checks · 1）；candidate adopt 在 adopt 期间 generation 变化仍 completed/adopted。
- Node 测试 157 passed / 0 failed；OpenSpec strict 8 passed。重建后真实 GUI 冒烟：重启恢复原项目 Revision 6，打开视频检查抽屉显示正确覆盖/草稿预检/复查状态。

最新构建：桌面壳重建 4m52s，zip 25,713,042 字节，SHA-256 093ce0f3699054605d26661f49c3dfcca93660fd6cce0422dec82187ae764d11。

## 追加真实 GUI 验证：本地 OpenAI 兼容传输桩全链路

18. **本地 AI 设置 → 助手快捷动作 → 采用建议 → 候选预览 → 采用候选**
   - 启动临时本机 HTTP 服务 `http://127.0.0.1:17891/v1/chat/completions`（stub-model，仅返回固定文本的传输桩，**不是实际模型**）。
   - 设置页勾选“启用本地 AI 端点”（UIA Toggle.Toggle），填 Base URL `http://127.0.0.1:17891/v1`、模型 `stub-model`，点击“保存本地 AI 设置”→ 显示“本地 AI 已启用：http://127.0.0.1:17891/v1 · 模型 stub-model / 本地 AI 设置已保存。”
   - 发现问题 A：启用后页面顶部仍显示“本地 AI 未启用：助手保持手工路径…”。修复 settings-page：configured 时不再输出 aiNotConnected，仅输出 aiReady；重建后验证不再矛盾。
   - 打开 AI 助手：显示“本地模型已配置：http://127.0.0.1:17891/v1 · stub-model / 只有点击生成时才请求本机端点；结果先作为建议，需你采用后才进入候选文本。”
   - 用脚本列表行选真实文本图层后点击“通俗化”：
     - 首次真实 GUI 失败显示“无法连接本地模型端点。”，stub 日志无 WebView 请求。
     - 排查：WebView Origin 是 `http://tauri.localhost`，JSON POST 前会先发 `OPTIONS /v1/chat/completions` 的 CORS 预检；原 stub 返回 404 无 CORS 头。给 stub 加 Access-Control-Allow-Origin/Headers/Methods 后，日志记录 OPTIONS(origin http://tauri.localhost) + POST(model stub-model, stream false, system=通俗化 prompt, user=这是真实验收口播文本)。
     - 修复/文档：settings.aiScope 与 assistant.error.network 明确回环端点需允许来自 http://tauri.localhost 的 CORS 预检与 POST。
     - CORS 通过后真实界面显示“本地模型建议 / 验收桩改写：这是真实验收口播文本（通俗化）/ 采用为候选文本 / 放弃建议”。
   - 发现问题 B：点击“采用为候选文本”后立即显示“原选中的文本、目标或版本已变化，此建议已失效，请重新生成。”。
     - 原因：applyText 把候选文本改为改写结果后，app render 调用 assistant.checkStale 时仍对 state=applied 比较旧源文本快照，必然 stale。
     - 修复：checkStale 只对 state=ready 的待采用建议生效；applied 后的结果由 candidate preview 管理。新增测试：apply 更新源文本后 checkStale false，state 保持 applied。
   - 重建后重跑真实 GUI：通俗化 → 建议 → 采用为候选文本 → 显示“已采用为候选文本”（不再 stale）→ 打开候选抽屉显示“影响 1 个对象 / 采用候选 / 取消候选” → 采用候选后 Revision 6 → **Revision 7**，场景与故事板口播文本更新为“验收桩改写：这是真实验收口播文本（通俗化）”。
   - 清理：验收后在真实设置页取消启用并保存（显示“本地 AI 未启用…”），清空 Base URL 与模型名称输入，保持默认关闭；临时 stub 服务已停止，临时 server 脚本删除（日志保留于 target 供复查）。

最新构建：桌面壳重建 5m14s，zip 25,713,231 字节，SHA-256 27ccc7ad134df9a73cc167eb87a3d6af7f168970dc6f864e108a5c41a3080917。

## 追加真实 GUI 验证：手工文本编辑与键盘 Tab

19. **手工编辑 → 文本预演 → 候选采用**
   - 重新启动桌面（同一 Host 22256/新桌面）后进入原验收项目 Revision 7。
   - 点击脚本行选中真实文本图层（选中对象 layer-1797821152224-3），切到脚本分镜；右栏唯一显示文本 Inspector（选中文本 / 替换选区 / 预演文本修改）。
   - 在“选中文本内容”把文本改为 `手工改编后的口播文本`，点击“预演文本修改”：
     - 显示“预演差异”：`已采用：验收桩改写：这是真实验收口播文本（通俗化）`；`候选：手工改编后的口播文本`。
     - 打开候选抽屉显示“影响 1 个对象 / 采用候选 / 取消候选”。
   - 点击“采用候选”：Revision `7 → 8`，界面显示“候选已采用”，故事板/场景口播更新为 `手工改编后的口播文本`。
20. **真实键盘 Tab 焦点路径抽查**
   - 在真实窗口按 `Tab` 连续 5 次，读取 accessibility tree 的 focused 控件依次为：
     1. 语言 ComboBox
     2. 首页 按钮
     3. 项目 按钮
     4. 工作台 按钮
     5. 素材 按钮
   - 证明真实 WebView 键盘焦点可按 DOM 顺序推进到主界面控件；完整全页焦点环与读屏语义仍待后续专项验收。

## 追加真实 GUI 验证：恢复命名版本副本使用独立名称

21. **恢复为副本的区分命名**
   - 真实 GUI 恢复命名版本后，项目页出现与原件同名的 `R4真实验收-20261221`，无法区分原件/副本。
   - 核对 Host 合同：`RestoreNamedVersionRequest` 已有可选 `name: Option<String>`；tauri-bridge.restoreNamedVersion 未传。
   - 修复：bridge 接受可选 name 并仅在非空时传入请求；project-menu-controller.restoreVersion 通过注入 copy 生成本地化副本名（`menu.versionCopyName`：中文 `{label}（副本）` / 英文 `{label} (copy)`）；app 传入 copy。
   - 重建后真实 GUI 再次打开项目菜单 → 恢复为副本：提示“已恢复为独立副本”，项目页显示 `送审前-验收-20261221（副本）`，共 4 个项目；原验收项目仍 1 份草稿、上次位置：脚本分镜，副本无草稿。
   - Node 测试 159 passed；新增 project-menu-controller 断言 restoreVersion 传 name；新增 tauri-bridge 断言无 name 时不传、传 name 时请求包含 name。

最新构建：桌面壳重建 4m45s，zip 25,713,227 字节，SHA-256 6029a7c17532672b0824a0ab83e94bf15901a50582ce58b4b76c1530ed1535f9。

## 追加真实 GUI 验证：已绑定导出版本固定不受后续编辑影响

22. **导出绑定 Revision 固定**
   - 在 Revision 8（2 个场景 · 10.0 秒）打开导出抽屉：显示“Revision 8 · 2 个场景 · 10.0 秒 / 存在 1 份未采用草稿 / 查看草稿 / 继续导出已采用版”。
   - 点击“继续导出已采用版”：显示“已绑定 Revision 8 / 本次导出已忽略草稿 1 份”。
   - 关闭抽屉后手工编辑文本为“固定版本后的再次编辑”→预演→候选抽屉→采用候选：Revision 8 → **Revision 9**。
   - 再次打开导出抽屉：仍显示“已绑定 Revision 8 / 本次导出已忽略草稿 1 份”，未随 Revision 9 改变。
   - 说明有草稿导出的绑定固定在所选 Revision；继续编辑产生新 Revision 不会改写已绑定交付（后续真实产物/验收记录仍待渲染管线交付）。

## 追加真实 GUI 验证：Esc 优先级与焦点回退、草稿目标定位

23. **Esc / 焦点回退 / 工具抽屉与助手互斥**
   - 已打开检查工具抽屉时按 Esc：抽屉关闭，focused 回到 `视频检查 · 0` 按钮。
   - 打开 AI 助手后按 Esc：助手关闭，focused 回到 `AI 助手` 按钮。
   - 打开项目菜单后按 Esc：菜单关闭，focused 回到 `打开项目菜单 R4真实验收-20261221` 按钮。
   - AI 助手打开时点击“导出”：工具抽屉打开，助手关闭（互斥）。
   - 导出抽屉按 Esc：抽屉关闭，focused 回到 `导出` 按钮。
24. **草稿类检查目标定位**
   - 检查面板中 `draft.base_stale` → 点击“定位”：显示“该检查目标无法映射到当前编辑器选区”（按设计，草稿目标没有编辑器选区），原文本对象选区保持不变，未崩溃。

## 真实媒体探针与本地素材导入的授权边界

25. **真实 PNG 媒体探针成功（CLI / Host）**
   - 以 `AUTOV_FFMPEG` / `AUTOV_FFPROBE` 环境启动 demo Core Host，执行 `autov probe --source apps/autov-app/tests/fixtures/frame_720p.png --no-wait --workspace target/autov-demo-workspace`。
   - 探针 job `job-4ffd088ea5e5cb29c2e889b0`，plan `plan-1eac705b4d222545cdd18d9e`，状态 **succeeded**，completed_nodes 1/1。
   - job result 产出 `media_probe` artifact `artifact-f7ba982495f65bbee1e80a46`（content_hash `864239c9c7efe39e2515952dfb4f73217b12a18ee57dac744bb41ffd8d932208`）；读取 blob 内容：`has_video: true`、`width: 1280`、`height: 720`、`duration_ms: 40`、`frame_rate: 25/1`、`video_codec: "png"`、`has_audio: false`。
   - 结论：Host 真实 ffprobe 能力与 media_probe artifact 落盘可用；尚未做桌面 `<img>`/Range 播放验证。
26. **本地导入 asset 需要用户授权确认（未绕过）**
   - 尝试通过 `CreateLocalImportPlan` 导入 PNG fixture：普通 HostClient 返回 `authorization_required`（message: “this change requires the trusted local approval/import channel”）。
   - 官方 `autov-approve.exe import-file` 要求真实交互终端（stdin/stdout 必须为 terminal），并提示输入 `CONFIRM` 确认该本地文件访问/使用权。该确认只能由用户完成，本轮未自动化输入或绕过。
   - 结果：无法将 PNG 注册为 Asset/import representation，因此未能构造真实 image layer 及带 layer 目标的 `asset.production_representation` 检查问题；“真实 scene/layer issue → 定位 → 选中 → 复查”仍为 **not_run**。
   - 合规后续：用户如允许，可在真实终端执行 `autov-approve.exe import-file --path <fixture> --purpose import_for_editing --max-bytes <n> --declarant <name> --workspace <workspace>` 并手动输入 CONFIRM，之后可继续用 Host attach/add_image_layer 流程。

说明：过程中有一次 probe CLI 未带 --workspace，在仓库根误建 `.autov` 并启动额外 Host/worker；已停止该 Host/worker、删除误建 `.autov`，恢复 demo Host（PID 10904）与桌面（PID 24276）；demo 工作区保留 probe job 与 artifact 作为真实证据；桌面重启正常恢复验收项目 Revision 9。

## 追加真实 GUI 验证：取消候选保留草稿与四视图切换不写 Revision

27. **取消候选保留草稿**
   - 在 Revision 9、已采用文本“固定版本后的再次编辑”下，于文本 Inspector 把选中文本内容改为“取消候选不应改变已采用内容”，点击“预演文本修改”。
   - 候选抽屉显示预演差异（已采用/候选）、影响 1 个对象、采用候选/取消候选。
   - 点击“取消候选”：显示“候选已取消，草稿保留”；Revision 仍为 9；已采用文本仍为“固定版本后的再次编辑”；草稿 `验收草稿：自动保存测试` 仍显示“已保存 / 草稿已存本机·未采用”；候选抽屉不再提供“采用候选”。
28. **四视图切换不写 Revision**
   - 依次切换 创作方案 → 动画编辑 → 时间轴 → 脚本分镜：四次头部均为 Revision 9，视图切换未产生新 Revision。

## 追加真实 GUI 验证：播放不抢文本焦点（P4-02）

29. **播放中文本 Inspector 焦点保持**
   - 上一轮 UIA 激活播放后焦点落到播放按钮，属 UIA Invoke 行为，不能作为判定。
   - 本轮在真实窗口：点击播放（状态变为“暂停”）→ 立即用 UIA setValue 对“选中文本内容” textarea 设置同值以聚焦 → 读取到 `Edit focused "选中文本内容"` 且仍为播放中（暂停按钮存在）。
   - 等待 800ms（约 3 个 250ms tick）后：focused 仍为该 Edit，仍为播放中（暂停按钮存在）。
   - 随后点击暂停：仍控制在同一 Edit 上。真实 GUI 验证“播放不抢文本焦点”通过。

## 追加真实 GUI 验证：完整 Tab 焦点环

30. **同一视图完整 Tab 环（脚本分镜）**
   - 从“保存草稿”按钮开始连续按 Tab，记录 accessibility tree 的 focused 控件；第 44 次回到“保存草稿”，形成闭环。
   - 路径覆盖：保存草稿 → 场景按钮 → 添加场景 → 新文本层内容 → 添加文本层 → 添加矩形层 → 删除选中场景 → 文本图层按钮 → 播放 → 下一场景 → 播放位置 Slider → 故事板场景/脚本行/动画入口/场景顺序 → 主轨 clip → 选中文本/替换文本/替换选区/预演文本修改 → 语言 ComboBox → 首页/项目/工作台/素材/任务/交付/设置 → 项目 ComboBox → 打开项目菜单 → 四视图 → 视频检查/候选/导出/AI 助手 → 草稿内容 → 保存草稿。
   - 所有 focused 控件均有可访问名称（未发现空名）；没有焦点跳出工作台的控件；顺序沿 DOM 循环。
   - 说明：这是真实窗口键盘可达性抽查；读屏语义仍需逐控件专项核对（角色/描述/值变化播报）。

## 追加真实 GUI 验证：中英文界面切换往返

31. **语言 ComboBox 真实键盘切换**
   - 真实窗口聚焦“语言”ComboBox → `Down` + `Enter` 切到 en：Document 标题变为 “Yingxu Workbench”，导航 Home / Projects / Workbench / Materials / Jobs / Delivery / Settings、视图 Brief / Storyboard / Animation / Timeline、工具 Video checks / Candidates / Export / AI assistant、草稿 “Draft saved locally · not adopted” / “Saved” / “Draft draft-… · sequence 3” 等均为英文。
   - Tab 43 步到 “Language” ComboBox → `Up` + `Enter` 切回 zh-CN：恢复“映序工作台 / 首页… / 创作方案… / 视频检查 / 候选 / 导出 / AI 助手 / 草稿已存本机·未采用”。
   - 说明：i18n 真实界面切换可用；UIA SetValue 对 ComboBox 不触发变更，必须用真实键盘。

## 追加真实 GUI 验证：双窗口草稿序号冲突与刷新恢复

32. **两窗口共享同一 Host / workspace 的真实并发**
   - 启动两个 Autov 桌面窗口（PID 22288、45636）连接同一 demo Host 与 workspace；两个窗口均加载验收项目 Revision 9、草稿 seq 5。
   - 窗口 A 改草稿为“窗口A二轮并发草稿”并自动保存 → 草稿序号 5→6、已保存。
   - 窗口 B 仍用旧序号 5 改草稿为“窗口B二轮并发草稿”并保存 → Host 返回序号冲突；界面显示“保存失败；输入内容仍保留在本机”与“检测到另一窗口或会话已更新草稿（序号冲突）。你的输入仍保留可复制，未静默覆盖；请复制内容并刷新草稿后再保存。”；B 草稿列表仍显示旧 seq 5、当前输入保留。
33. **冲突后刷新草稿 → 再保存**
   - 发现并修复真实缺口：错误文案要求“刷新草稿”，但 UI 无该入口。
   - 修复：`workbench-left-pane` 在 saveState=failed 且 saveErrorKey=drafts.errorConflict 时渲染“刷新草稿”按钮（data-focus-key draft.refresh）；app 注入 onRefreshDrafts → draftsController.load；新增 i18n drafts.refresh（刷新草稿 / Refresh drafts）。
   - 重建后真实双窗口复验：B 点击“刷新草稿” → 草稿列表 seq 同步为 6（Host 的 A 草稿）而 B 当前输入“窗口B二轮并发草稿”仍保留，冲突文案消失；再点击“保存草稿” → 成功 seq 7、已保存 / 草稿已存本机·未采用。
   - 新增 drafts-controller 测试（冲突→load 刷新 seq→save 成功）与 left-pane 测试（仅 errorConflict 显示刷新按钮且点击触发 onRefreshDrafts）。

最新构建：桌面壳重建 5m23s，zip 25,715,916 字节，SHA-256 c311536d796fa971b7f15783c24c64baa8726601567a63029387e7be245cd7e8。

## 追加真实 GUI 验证：AI 助手“打开选中文本预演”焦点转移

34. **从助手边界到文本 Inspector 的手工路径**
   - AI 设置已恢复默认关闭：打开 AI 助手显示“模型推理尚未接入；可继续使用右侧手工预演路径。当前选区：对象 layer-1797821152224-3 / 打开选中文本预演 / 关闭助手”。
   - 点击“打开选中文本预演”：助手关闭，focused 控件变为右侧文本 Inspector 的 `Edit "选中文本内容"`（selection [10,0]），即焦点确实落在文本编辑框。

## 追加真实 GUI 验证/修复：导出 head 变化错误提示被 reloadChecks 清空

35. **export_head_changed 真实 UI 路径**
   - Revision 10 准备导出显示“Revision 10 · 2 个场景 · 10.0 秒 / 存在 1 份未采用草稿”。
   - Esc 关闭后改文本为“导出前二次改稿”→预演→候选→采用候选 → Revision 11。
   - 再次打开导出：prepared 仍是 Revision 10（最终绑定才检查 head）；点击“继续导出已采用版”→Host 返回导出 head 变化。
   - 发现真实 bug：期望提示“版本已变化，请重新选择导出版本”在 1.5s 后不可见。原因：exportController.confirm catch 中先 feedback.set，再 void reloadChecks()；checksController.load() 成功后 feedback.clear() 把消息抹掉。
   - 修复：export-controller 先 `await reloadProjects(); await reloadChecks();` 再 `feedback.set(message)`，让可操作提示最后显示；测试中 reloadChecks 改为真实 feedback.clear 以覆盖回归。
   - 重建后真实 GUI 重验：点击“继续导出已采用版”后 2s 仍显示“版本已变化，请重新选择导出版本”（当前 Revision 11，导出面板 prepared 为旧 Revision 10）。
   - 点击“准备导出”重新预检 → 显示“Revision 11 · 2 个场景 · 10.0 秒”→继续导出→“已绑定 Revision 11 / 本次导出已忽略草稿 1 份”。

最新构建：桌面壳重建 5m03s，zip 25,716,162 字节，SHA-256 e80ef33eda6140782c2dcb165b0e00bebbb78db04323e3175b917563ff191f0b。

## 追加真实 GUI 验证/修复：项目改名、复制、归档、还原

36. **项目改名**
   - 选择“送审前-验收-20261221（副本）” → “改名” → “新的项目名”输入 `生命周期验收-20261222` → 保存名称。
   - 界面提示“项目已改名”，项目页显示新名，更新 2026/12/22 09:48:30。
37. **项目复制（发现并修复 forkProject 参数 bug）**
   - 对 `生命周期验收-20261222` 点“复制项目”：界面显示“项目操作失败”，项目仍 4 个。
   - 根因：tauri-bridge.forkProject 的解构参数同时使用 `projectId` 和 `projectId: newProjectId = null`，调用只给源 projectId 时 `newProjectId` 也等于源 projectId；请求 `project_id` 发送源 id，Host 创建失败。
   - 修复：改为 `forkProject({ actorId, projectId, name = null, newProjectId = null })`；未传时 `project_id:null`，传入时映射。补 bridge 测试断言 source p1/project_id null 及 newProjectId p9 映射。
   - 重建后真实 GUI 复制成功：项目数 4→5，出现 `生命周期验收-20261222 副本`，提示“已创建项目副本”。
38. **归档 / 筛选 / 还原**
   - 对副本点击“归档”：状态变“已归档”，按钮变“还原”，提示“项目已归档”。
   - 点击“已归档”筛选：显示 1 个项目（该副本）。
   - 点击“还原”：提示“项目已还原”，已归档筛选显示 0 个项目；切回“全部”显示 5 个项目，副本状态“进行中”，原验收项目（R4真实验收-20261221，1 份草稿、上次位置脚本分镜）与演示项目均未被影响。

最新构建：桌面壳重建 4m09s，zip 25,716,231 字节，SHA-256 ffd89fe344d03718a304a2c8ea9fa50f01e981f76407adf073e583d4ff0316f5。

## 2026-12-22 追加真实验收：R4-UI-01/02 首轮

39. **四视图真实版式（真实 GUI）**
   - brief 视图：Document 只显示新创作方案内容面“创作方案 / 当前创作目标 / 待接入的创作设置…”；不出现“画布预览”；右栏为“视频设置”。
   - 脚本分镜：Document 显示“脚本分镜 / 镜头索引 / 镜头详情”，左栏内容（草稿/场景列表）不渲染；右栏为“镜头编辑”。
   - 动画编辑：显示“画布预览”，不再显示“故事板/顺序编排”旧条带；左栏默认展开；右栏为“对象属性”。
   - 时间轴：显示“画布预览 / 顺序编排”等舞台+时间轴；右栏为“轨道属性”。
40. **左栏折叠**
   - storyboard 视图顶部按钮为 `Button expanded=false "显示左栏"`；animation 为 `expanded=true "收起左栏"`。
   - 在 animation 用 UIA ExpandCollapse.Collapse：左栏草稿内容消失、按钮变“显示左栏” expanded=false，焦点留在按钮；Expand 后内容恢复、按钮变“收起左栏” expanded=true。
   - 切到脚本分镜为 expanded=false 且左栏内容不渲染；timeline 的左栏默认展开。

最新构建：桌面壳重建 5m44s，zip 25,719,928 字节，SHA-256 baad660d93cb16cdcaf4e6a791cfc8f8c7eb7f79c8757da58dde58f895bf6278。

## 2026-12-22 追加真实验收：R4-UI-03 项目条重构

41. **项目条层级**
   - 真机 accessibility tree：项目 ComboBox 数量 0；顶部依次为“返回我的项目”按钮（aria-label 返回我的项目）、唯一项目名 ▾ 菜单入口“打开项目菜单 R4真实验收-20261221”、其下 Revision 11 与“草稿已存本机·未采用”、四视图 tabs、左栏切换、视频检查/候选/导出/AI 助手。
   - 点击“返回我的项目”：进入“我的项目”页并显示 5 个项目；选择带 1 份草稿的原验收项目“继续编辑”后仍恢复 Revision 11、脚本分镜与已存草稿。
   - 点击项目名菜单 Expand 后显示“保存与版本”等内容，按 Esc 关闭，焦点回到“打开项目菜单 R4真实验收-20261221”按钮。
   - 说明：启动后首次点击返回曾出现一次未复现的 Revision 1 瞬时观察；随后从项目页继续编辑原项目再返回正常，并新增 app 级回归测试锁定“返回项目页不改变 active project、再回工作台保持 Revision 与项目”。

最新构建：桌面壳重建 6m02s，zip 25,720,340 字节，SHA-256 15ad96373d8565aabf653e3cc2160da9be718764214acd47dc020afbe27d600b。

## 2026-12-22 追加真实验收：R4-UI-04/05 细化

42. **创作方案面缺口与下一步**
   - 真机 brief：显示“只读 · 来自 Core Host / 目标标题 R4真实验收-20261221 / 目标描述 未设置 / 画幅 未设置 / 帧率 未设置 / 待接入的创作设置… / 查看脚本分镜”。
   - 点击“查看脚本分镜”后进入脚本分镜（无需手动切 tab），仍保持 Revision 11。
43. **脚本分镜选中镜头动作收束**
   - 真机脚本索引显示 `镜头 1`、`镜头 2`（真实 scene id 保留）；详情为选中镜头 scene-1797821136144-1。
   - 详情只出现 1 个当前镜头“编辑镜头 … 的动画”按钮与 1 对当前镜头前移/后移按钮；不再为所有镜头列出重复操作。

观察：重启后自动恢复曾落到同名旧副本（project-copy-d100…，Revision 1、无草稿），经查该副本 resume_position.updated_at_ms（11:07:23）晚于原项目（10:35:53）；从项目页手工进入原项目 Revision 11 后返回/再操作正常。该行为符合“Host 项目卡最新 resume_position 优先”的恢复规则，属于同名副本的数据选择现象，不是返回按钮改了 activeProject；后续可用项目命名/清理避免混淆。

最新构建：桌面壳重建 5m50s，zip 25,721,337 字节，SHA-256 b776d2303eedf93ffa4f155ad5ba12be3eb640916e477a8263b429fa9c566d2b。

## 2026-12-22 追加真实验收：R4-UI-06/07 时间轴与动画 Inspector

44. **时间轴视觉层**
   - 真机时间轴 Document：“时间轴 / 顺序编排 / 时间 / 0.0s / 2.5s / 5.0s / 7.5s / 10.0s”，下方“画面 / 镜头 scene-1797822507658-1 · 0.0s 起 · 5.0s / 旁白轨未绑定… / 字幕轨未生成/绑定…”；右侧“轨道属性 / 主场景轨：primary-scene-track / 顺序放置 · 1 个场景…”。
   - 新增单元断言：4s/6s 场景 clip left/width=0.000/40.000% 与 40.000/60.000%；playhead refs 经 setPlayhead(5000) 更新为 50%。真实 demo workspace 仅 1 个主轨 scene，无法在真机验证 track clip 点击；app 级 fake 测试验证 track clip 点击选择 kind=clip。
45. **动画 Inspector 分组**
   - 真机 animation view 显示“对象属性 / 对象 layer-...-3 / 类型文本 / 不透明度 1 / 变换… / 不透明度 / 变换参数 / 图层动画 / 危险操作 / 删除选中图层”。
   - 候选抽屉中“高级：命令 JSON”为 Button expanded=false（默认折叠）；ExpandCollapse.Expand 后出现 Edit“候选命令 JSON”与“预览改动”，视觉噪声减少。

## 2026-12-22 追加真实验收：R4-UI-09 反馈分层

46. **常驻状态栏与全局 toast**
   - 真机 Document 末尾显示“工作区 default · 用户 local-user”与“R4真实验收-20261221 · Revision 11 · 动画编辑”。
   - 打开视频检查，对草稿问题点“定位”：显示 toast“该检查目标无法映射到当前编辑器选区”，可用“关闭提示”按钮关闭；关闭后 toast 消失，状态栏文本保留。

最新构建：桌面壳重建 5m27s，zip 25,725,061 字节，SHA-256 6b537aad99a36833b3575818c949327cda5b2a866fe63f0d211b9cfeb8ba67b4。

## 2026-12-22 追加真实验收：R4-UI-11 助手固定

47. **临时 overlay → 右侧固定**
   - 顶部 AI 助手打开：出现“固定到右侧”Toggle（值=false）；点击后变“取消固定”=true，助手内容仍在。
   - 固定时 Text“画布预览” bounds x=1126、Slider 播放位置 width=181；取消后 x=1486、width=308（内容区确实变窄，属于压缩画布而非仅覆盖）。
   - 固定后按 Esc：助手关闭、焦点回“AI 助手”按钮；从顶部重开显示“固定到右侧”=false，说明关闭重置 pinned。

## 2026-12-22 追加真实验收：R4-UI-12/13/14 公共页面与响应式 CSS

48. **公共页面层级与导航**
   - 真机首页：`本地优先 · 从创意到可编辑视频 / 你今天想创作什么视频？ / 新建项目 / 最近项目`（5 张项目卡，含“上次编辑”标记）/ `查看全部项目`。
   - 项目页：`我的项目 / 新建项目 / 搜索项目 / 全部·进行中·已归档·回收站·有草稿 / 5 个项目`；继续编辑、改名、复制项目、归档等操作还可见。
   - 顶部导航 Button 可访问名仍为 首页/项目/工作台/素材/任务/交付/设置（data-icon 不改变文本）。

最新构建：桌面壳重建 5m23s，zip 25,726,641 字节，SHA-256 40cba85c6d59edcfcef8dff979c9c2a139e2a03d73c855781fffd10c65eccf1c。

## 2026-12-22 追加真实验收：R4-UI-15 Goal 编辑（UpdateProjectGoal）

49. **真机 Goal 编辑与保存**
   - 原项目 project-1797821123512 baseline：metadata_version=1、aggregate_version=11、head rev-a8fc2c4f5ffd-11（Revision 11）、goal 仅 title。
   - 真机在创作方案编辑：标题 → “R4真实验收-20261221 · 目标更新”，帧率 30，画布 1920×1080，目标时长 45s，受众 “R4 验收受众”，风格 “技术教程”，旁白与字幕 CheckBox 切换；点击“保存视频目标”显示“视频目标已保存”，右侧视频设置摘要更新（30 FPS / 1920 × 1080）。
   - CLI 核对：metadata_version=2、aggregate_version=11、head_revision_id=rev-a8fc2c4f5ffd-11 / head_revision_number=11 未变；goal 持久化含 target_duration {ticks:45000,timebase_num:1,timebase_den:1000}、audience、style、narration_enabled=true、subtitle_enabled=true 和 30/1 fps、1920/1080。
   - 首次构建后桌面新协议 13 与 dist 内旧协议 12 Host 不一致，出现“项目数据读取失败”；重建 autov-app --bins（Host/CLI）并重新打包后，`autov info --workspace target/autov-demo-workspace` 返回 protocol_version 13，正常恢复原项目与 Revision 11。

## 2026-12-22 追加真实验收：ResolvedTimeline 只读

50. **Host-resolved 时间轴与 span 修正**
   - 首次重建（app bins 15m20s + desktop 13m38s）后真机时间轴由 Host resolved 数据渲染；发现 app 用 `max(scene 总和=10s, resolved.total_duration=5s)` 保留了旧 10s span，与 Host 解析的 primary placement 不一致。
   - 修正 app 在 timeline 视图只用 resolved.total_duration，重建 desktop（2m22s）重启后：时间轴时间为 0.0s/1.3s/2.5s/3.8s/5.0s，transport 显示 `0.0 秒 / 5.0 秒`，画面 clip `镜头 scene-1797822507658-1 · 0.0s 起 · 5.0s`，旁白/字幕未绑定提示保留，无 loading/error。旧 `0.0 秒 / 10.0 秒` 不再出现。
   - 附加：Host 合约测试验证 gap 与真实 track clips（4s+2s gap+6s、audio 10–14s、total 14s）；真实 demo 画面仅 1 个 primary placement、无附加 tracks，因此真机未显示 gap/track 行。

最终构建：zip 25,884,311 字节，SHA-256 a472fdf7b399fae019bfc58504c805029c5f52e6ee6fb76dfd220c37e01a043e；Host 55724 / desktop 22368；Node 182 passed，Rust 383 passed / 2 ignored，OpenSpec 8 passed。

## 2026-12-22 追加真实验收：R4-UI-18 助手 composer/自由指令

51. **配置、composer 与候选影响摘要**
   - 设置页启用回环 OpenAI 兼容 stub（`http://127.0.0.1:17893/v1` / `stub-model`，非真实模型），显示“本地 AI 已启用”并保存；此前的 disabled 状态通过 UI 恢复。
   - AI 助手抽屉出现“自定义改写指令”textarea、“按指令改写”按钮和说明；输入“改得更口语化，保留原事实”后生成“更自然的口播（自定义指令建议）”。
   - stub 请求体：model=stub-model、stream=false、messages=2；system 以“改写要求：改得更口语化，保留原事实”结尾，user 仅为源文本“导出前二次改稿”。
   - 点击“采用为候选文本”→候选面板显示“影响 1 个对象 · 1 个场景 · 0 条警告”，Revision 未改变；随后取消候选、关闭并清空本地 AI 设置（“本地 AI 未启用”），停止并删除临时 stub/日志。
   - 说明：真实模型语义质量、真实本地推理延迟仍未验收；本证据只验证 composer→Provider messages→建议→显式采用候选的真实传输与边界。

最新构建：desktop 5m18s，zip 25,886,912 字节，SHA-256 d9496388de2a9e66cce44ae90215bcf5864f0c9e1832b861a0c9eacc80aa6c38；Host 38532 / desktop 43128；Node 184 passed / 0 failed。

## 2026-12-22 追加真实验收：R4-UI-16a 时间轴 clip 时间调整

52. **可写 track clip 时间（最小切片）**
   - 为不改原项目，用 core API 在 demo workspace 创建验收副本 `r4-timeline-timing-acceptance`（rev1，从原项目 head composition 复制并加 audio track `acceptance-audio` / item `acceptance-clip` 0–2s）；临时 seed 测试已删除。
   - 真机时间轴（protocol 14）: 旁白轨显示 `acceptance-clip · 来源 scene-1797821136144-1 · 0.00s 起 · 2.00s`；选 clip → 详情显示“片段时点（秒）/起始秒 0/时长（秒）2”，设置 1.5/2.25 → “预览时间调整”显示“时间调整：起始 0 → 1.5 秒 · 时长 2 → 2.25 秒”，仍 Revision 1；候选“影响 1 个对象 · 2 个场景 · 0 条警告” → “采用候选” → Revision 2，时间轴显示“1.5s 起 · 2.3s”，详情“1.50s 起 · 2.25s”。
   - CLI 核对：rev1 0/2s（1/1 timebase），rev2 start 1500/1/1000、duration 2250/1/1000，source_range 未改（null），head_revision_number/aggregate_version=2。
   - 边界：仅已有 track item 的时间调整；不含旁白/字幕绑定、source_range 实际媒体裁切、拖拽移动、primary scene clip 编辑。

最终构建：zip 25,926,835 字节，SHA-256 2693fd9728aaf6f52a789ca2c0368d38564ad01b6fc43aeb42e0842cc2d021f4；Host 57112 / desktop 39736；Node 188 passed，Rust 384 passed / 2 ignored。

## 2026-12-22 追加真实验收：R4-UI-16b clip source_range 裁切

53. **真实 TimeInterval 入点/出点**
   - 验收副本 r4-timeline-timing-acceptance 当前 Rev2（clip start 1.5s / duration 2.25s）；真机时间轴选中 clip，出现“素材裁切范围（秒，可选）/素材入点（秒）/素材出点（秒）/预览素材范围”。
   - 素材入点 0.25、出点 1.75 → 预览显示“素材范围：— → 0.25 秒 · — → 1.75 秒”，Revision 仍 2；候选显示“影响 1 个对象 · 2 个场景 · 0 条警告”，采用后“候选已采用”且 Revision 2→3。
   - CLI 核对：Rev3 source_range start=250/1/1000、end=1750/1/1000；Rev2 source_range 未设置；Rev2/Rev3 的 item start=1500/1/1000、duration=2250/1/1000 未变；head_revision_number/aggregate_version=3。
   - 边界：只验证 Composition 中 source_range 元数据，不是媒体解码后的实际裁切/转码验证。

最终构建：zip 25,969,669 字节 SHA-256 8bc3563bde945e29f891e0960ef0e7d11530a66c6b7ac7b6f63ec37eb5d62c8d；Host 35848 / desktop 42496；Node 191 passed。

## 2026-12-22 追加真实验收：R4-UI-16c 轨道静音/锁定

54. **轨道属性开关与解锁**
   - 验收副本 r4-timeline-timing-acceptance Rev3（track muted=false locked=false）；真机 timeline inspector 显示 CheckBox“静音轨道/锁定轨道”和“预览轨道属性”。
   - 勾选两者→预览显示“轨道属性：静音 关 → 开 · 锁定 关 → 开”，仍 Rev3；候选“影响 1 个对象 · 2 个场景 · 0 条警告”→“采用候选”→Rev4，轨道摘要“静音：true · 锁定：true”。
   - CLI：Rev4 muted=true locked=true，start=1500 dur=2250 source_range=250..1750 未变。
   - 真机取消“锁定轨道”→预览 diff“静音 开 → 开 · 锁定 开 → 关”→采用→Rev5；CLI Rev5 muted=true locked=false，items/source_range 未变，head/aggregate=5。
   - 说明：workspace 的 assets/project assets 均为空，旁白/字幕资产绑定仍未做。

最终构建：zip 25,993,014 字节 SHA-256 3fe1a0fe37f095305cc4d817fbf772b8ba2f9135cdec72e3057b4cf7a1224b57；Host 37044 / desktop 26340；Node 194 passed。

## 2026-12-22 追加真实验收：R4-UI-16d 增删轨道

55. **添加空字幕轨与删除**
   - 协议 17 真机：验收副本 Rev5（仅 acceptance-audio）时间轴 inspector 显示“删除轨道 acceptance-audio”“添加字幕轨”；点击添加字幕轨→候选采用→Rev6，时间轴显示“字幕轨 / 该轨暂无片段”，右侧显示 `轨道 track-… · 字幕 · 0 个片段`，CLI 核对 tracks=2（audio,caption）。
   - 点击“删除轨道 track-…”→候选采用→Rev7，字幕轨恢复“未生成/绑定”提示，CLI tracks=1（audio）；audio muted=true locked=false，与 item start 1.5/duration2.25/source_range0.25–1.75 均未变；head/aggregate=7。
   - 边界：只增删空 track，不含旁白/字幕 asset 绑定。

最终构建：zip 26,048,080 字节 SHA-256 a6ad38d1e6bd353bc15634039ba52c8fbb202c1684191d0f50fa7d97b51726ce；Host 45040 / desktop 41820；Node 197 passed，Rust 387 passed / 2 ignored。

## 2026-12-22 追加真实验收：R4-UI-16e 素材绑定空态

56. **AddTrackItem 绑定 UI / 无资产空态**
   - 真机 protocol18 验收副本 Rev7：时间轴 inspector 显示“绑定旁白素材 / 将添加为 0–5 秒片段；绑定后可继续调整时点与素材范围。/ 暂无可绑定的旁白/音频素材；请先在素材库导入并授权。”；无可用 candidates、无可点击假绑定。
   - assets/project_assets 为空，所以真实绑定 GUI 流程仍未运行；AddTrackItem 的 asset source、project_assets∩library 过滤和 0–5s 默认 clip 由 core、builder、candidate、inspector、app 测试覆盖。

最终构建：zip 26,080,044 字节 SHA-256 d39951c71c5d9588c114d52da8ffa24471d1fa705ebe04e86131f06e128aae62；Host 54252 / desktop 19480；Node 201 passed，Rust 388 passed / 2 ignored。

## 2026-12-22 追加真实验收：R4-UI-16f 移除 track item

57. **移除所选 clip**
   - CLI fork 原验收副本 Rev7 为 r4-timeline-remove-acceptance Rev1（含 acceptance-audio/acceptance-clip）；为保护原项目未直接修改 Rev7。
   - protocol19 真机：fork 时间轴选中 clip 出现“移除所选片段”→点击预览→候选抽屉→采用候选→Revision1→2；时间轴旁白轨“该轨暂无片段”；右侧 audio track 0 个片段；选中恢复未选择对象。
   - CLI：fork Rev1 items=1、Rev2 items=0（audio track 仍存在）；原验收副本 Rev7 仍 items=1，说明原数据未被破坏。

最终构建：zip 26,098,345 字节 SHA-256 9d7c32cb79dad7b8d2b6a93495e77dc1e65ff5d7f0d03e9ef6bbacc3eaf1a20b；Host 48124 / desktop 23396；Node 204 passed，Rust 389 passed / 2 ignored。

## 2026-12-22 追加真实验收：R4-UI-16g 拖拽移动 clip

58. **指针拖拽→草稿→Preview timing→采用**
   - 真机 protocol19 fork r4-timeline-drag-acceptance Rev1（acceptance-clip start=1500）。选中 clip 后用 accessibility ScrollItem.ScrollIntoView 入视口，窗口 relative 拖拽 +81px（约 +0.5s）：起始秒 Spinner 从 1.5→2，clip 标签 1.5s 起→2.0s 起，仍 Revision1（只是草稿）。
   - 点击“预览时间调整”：显示“时间调整：起始 1.5 → 2 秒 · 时长 2.25 → 2.25 秒”；候选采用→Rev2；CLI 核对 start=2000，duration=2250、source_range=250..1750、muted=true/locked=false 未变；原 Rev7 仍 start=1500。
   - 第一次 relative 拖拽因 clip 在视口外坐标越界被参数校验拒绝、UI 无变化；ScrollIntoView 后重试成功。

最终构建：zip 26,100,315 字节 SHA-256 06a14e816169804815f87eb3ad8f3046131253c3ed2c9315ec75a2d163efe438；Host 54560 / desktop 11156；Node 205 passed，Rust 389 passed / 2 ignored。

## 2026-12-22 追加真实验收：R4-UI-16h 键盘微调 clip 起点

59. **聚焦 clip → ←/→ → 预览 → 采用**
   - protocol19 真机 fork r4-timeline-drag-acceptance Rev2（start=2000）。ScrollIntoView 后 window click 聚焦 clip，按 Right：起始秒 2.1、标签 2.1s 起，Button focused 保持同一 focus key。
   - Shift+Right → 2.6；Left → 2.5；点击“预览时间调整”显示“时间调整：起始 2 → 2.5 秒 · 时长 2.25 → 2.25 秒”；采用→Revision3。
   - CLI：Rev3 start=2500，Rev2 start=2000，原 Rev7 start=1500；duration=2250、source_range=250..1750、muted=true/locked=false 均未变。

最终构建：zip 26,101,101 字节 SHA-256 05abefd89a24b558772cbd67152887c5913e61a3e02924f25c6dfaf7bc4e6649；Host 56052 / desktop 49676；Node 206 passed，Rust 389 passed / 2 ignored。

## 2026-12-22 追加真实验收：R4-UI-19a 时间轴撤销/重做

60. **逆命令 Undo → Redo 新 Revision**
   - protocol19 真机 fork r4-timeline-drag-acceptance：先经键盘 2.6→采用 Rev4→Undo Rev5（start2.5）→Redo Rev6（2.6）；CLI 确认 Rev3 2.5、Rev4 2.6、Rev5 2.5。
   - 发现并修复 UI sync：Undo 后 Spinner 滞后一拍（显示上一状态），改为 syncClipTiming 接 loaded revision id；重建后从 Rev8 2.6→Right 2.7→采用 Rev9→Undo Rev10（Spinner/标签 2.6）→Redo Rev11（Spinner/标签 2.7）。
   - CLI：Rev9 start=2700、Rev10=2600、Rev11=2700，duration=2250、source_range=250..1750、muted=true/locked=false 均未变；head/aggregate=11。
   - 边界：undo/redo 栈仅客户端会话内，重启清空；仅覆盖 7 类时间轴命令；无键盘快捷键。

最终构建：zip 26,103,668 字节 SHA-256 57c5faec4b9770a8debb4e1cde295649c59ed8398fb6a730bf6d02465a6a7d28；Host 51488 / desktop 48756；Node 213 passed，Rust 389 passed / 2 ignored。

## 2026-12-23 追加真实验收：R4-UI-19b 场景时长 Undo/Redo

61. **非时间轴编辑的逆命令与 revision-aware 同步**
   - protocol19 真机 fork r4-timeline-drag-acceptance Rev11，动画编辑选中 scene-1797821136144-1（duration=5）。场景时长输入设6→“预演时长修改”：显示“时长差异：5 秒 → 6 秒”→候选采用→Rev12，Spinner=6，撤销启用。
   - 点击 Undo→Rev13，Spinner/场景列表同步回5；点击 Redo→Rev14，Spinner 同步回6。
   - CLI：Rev11 scene1 duration fixed ticks=5/1/1，Rev12=6/1/1，Rev13=5/1/1，Rev14=6/1/1；scene2 与 track items 未变；head/aggregate=14。

最终构建：zip 26,104,782 字节 SHA-256 c2edeea0145f3b80c35d025056acffd6b56b525012531d267e77bce04f216f4b；Host 24660 / desktop 52392；Node 216 passed，Rust 389 passed / 2 ignored。

## 2026-12-23 追加真实验收：R4-UI-19c 键盘快捷键、场景增删与多步撤销

62. **Ctrl+Z/Ctrl+Y、输入框守卫、add_scene 与连续 Undo**
   - protocol19 真机：动画编辑场景时长6→7 采用 Rev15；点击动画 tab 获焦 `Button focused`→Ctrl+Z Rev16（Spinner6）→Ctrl+Y Rev17（7）→Ctrl+Z Rev18（6）→Ctrl+Shift+Z Rev19（7）。
   - 时长 Spinner 用 setValue 真正获焦（`Spinner focused`）后 Ctrl+Z 不触发应用 Undo，Revision 21 不变（先前 click 未让 input 获焦导致的假失败已确认是测试步骤问题）。
   - 添加场景采用 Rev22（3 scenes）→Ctrl+Z Rev23（移除新 scene）。随后发现多步 Undo 因 Revision 期望未更新导致撤销按钮 disabled，修复后从 Rev23 做：duration8 Rev24→add_scene Rev25（scene-1797969619752-2）→Ctrl+Z Rev26（3→2 scenes，撤销仍 enabled）→Ctrl+Z Rev27（duration8→7）。
   - CLI：Rev23 2 scenes dur7、Rev24 2 dur8、Rev25 3 dur8、Rev26 2 dur8、Rev27 2 dur7；head/aggregate=27。

最终构建：zip 26,105,283 字节 SHA-256 c4d7e3c6bec29e064b095e978f40dfae7b3c350d7e3d81886868c76a391014a1；Host 55164 / desktop 2564；Node 218 passed，Rust 389 passed / 2 ignored。

## 2026-12-23 追加真实验收：R4-UI-19d 删除含图层场景的完整 Undo

63. **非空 remove_scene → add_scene/layers/animations/placement 恢复**
   - protocol19 fork r4-remove-scene-undo-acceptance：先尝试删除含 audio track item 引用的原 scene1，被 Host 引用保护拒绝（候选操作失败，Revision 1 不变）；这是正确行为。
   - 随后在当前 fork 用 UI 添加新 scene `scene-1797970225951-1`（Rev2，3 scenes），给它添加文本层（Rev3，1 图层，layer-1797970237899-3，文本“新文本”），删除选中场景（Rev4，scenes 3→2），点击顶部 Undo（Rev5，2→3 scenes）。
   - CLI 对照：Rev1→5，head=rev-c2ec35622c31-5/aggregate5；Rev3 与 Rev5 的 scene JSON 字符串完全相同、primary placement ordered_refs 相同，恢复 layer ID/文本。

最终构建：zip 26,105,133 字节 SHA-256 be8a28b2839b74a8c2e0678a1cce38a247f9b80b5c85a1c8e519e170041f0c95；Host 23460 / desktop 34924；Node 218 passed，Rust 389 passed / 2 ignored。

## 2026-12-23 追加真实验收：R4-UI-19e Undo/Redo 跨重启持久化

64. **真实关闭/重启后 Undo/Redo hydration**
   - 协议19 fork r4-remove-scene-undo-acceptance：Rev5 duration7，初始撤销 disabled；时长改8→预演→候选采用→Rev6，撤销 enabled（历史写入 localStorage）。
   - 等待落盘后停止 Host+desktop、同 workspace 重启（epoch189）：恢复 R4场景删除撤销验收 Rev6，顶部“撤销”**自动 enabled**；点击撤销→Rev7，Spinner/场景列表 duration7，重做 enabled。
   - 再次重启：恢复 Rev7，顶部“重做”自动 enabled；点击重做→Rev8，Spinner duration8。
   - CLI：Rev5 dur7、Rev6 dur8、Rev7 dur7、Rev8 dur8，head/aggregate=8；所有 undo/redo 都是新 Revision，未删除历史。

最终构建：zip 26,107,086 字节 SHA-256 76b9f5651bd2a3b572d999c62e997a33c84a741ea6a4c7fbdc610d287021fecf；Host 39084 / desktop 52820；Node 222 passed，Rust 389 passed / 2 ignored。

## 2026-12-23 追加真实验收：R4-UI-19f set_canvas Undo/Redo

65. **高级命令 JSON 修改 canvas 后撤销重做**
   - protocol19 真机 fork r4-remove-scene-undo-acceptance Rev8：打开候选抽屉→展开“高级：命令 JSON”→输入 `set_canvas 1280×720`→“预览改动”显示影响1对象·3场景·0警告→采用 Rev9，画面规格1280×720。
   - 顶部 Undo→Rev10，画面规格恢复1920×1080；Redo→Rev11，恢复1280×720。
   - CLI：Rev8 1920×1080、Rev9 1280×720、Rev10 1920×1080、Rev11 1280×720；scenes=3、tracks=1 未变；head/aggregate=11。set_layer_asset 与 manual lock 没有既有 UI 入口，仅单元测试覆盖。

最终构建：zip 26,107,088 字节 SHA-256 90b67d51af780bedfcc3749a91a82e8f8beb2524c3ac601d45702fc64cc3d774；Host 38352 / desktop 4740；Node 223 passed，Rust 389 passed / 2 ignored。

## 2026-12-23 追加：R4-UI-19g 组件属性逆命令（仅单测）

66. **组件属性命令逆覆盖**
   - history-commands 增加 set_component_slot、set_component_data_ref、set_component_override、clear_component_override、set_component_style_override、clear_component_style_override、set_component_animation_intent、clear_component_animation_intent 的旧值逆命令；InstantiateComponent/DetachComponent 仍返回 null（无安全逆）。
   - 当前工作台没有组件属性编辑入口，因此仅单元测试验证（无真机证据，不宣称真实 GUI 可用）。

最终构建：zip 26,108,132 字节 SHA-256 1de40f72f6fd393919a26e4118a0cf7a0a5df30a12bfad639fb7e945265c1e92；Host 52860 / desktop 49308；Node 224 passed，Rust 389 passed / 2 ignored。

## 2026-12-23 追加：R4-UI-19h protocol20 只读启动确认

67. **RemoveComponentInstance 与协议20**
   - 新增 RemoveComponentInstance 合同/core（成功 roundtrip、缺失 NotFound、锁引用拒绝）及 InstantiateComponent 的 Undo 逆命令；DetachComponent 仍无安全逆。
   - 组件命令没有工作台 UI 入口，未做真实 GUI 编辑操作；仅通过 `autov info` + 桌面只读加载确认 protocol20（epoch193）正常，恢复 Rev11 无项目数据读取失败。

最终构建：zip 26,131,267 字节 SHA-256 fad2215d83fea78bf362f3ae62ceb781bf96d23a394315ebf22f05ff60dc0a26；Host 37388 / desktop 42748；Node 224 passed，Rust 390 passed / 2 ignored / 0 failed。

## 2026-12-23 追加真实验收：R4-UI-19i Undo/Redo 成功反馈

68. **真实 GUI Undo/Redo toast 与异步清理修复**
   - protocol20 fork r4-remove-scene-undo-acceptance：Rev14 点击顶部 Undo→Rev15，等待 1 秒仍显示“已撤销一步；已生成新版本。”；点击 Redo→Rev16，等待 1 秒显示“已重做一步；已生成新版本。”。
   - 修复 toast 被 afterAdopt 触发的 checksController.load 异步无条件 feedback.clear 清掉的问题：现在只清 checks.notRun/checks.detailFailed 自身的检查错误。
   - CLI：head/aggregate=16；Rev14/15/16 canvas 1920×1080、scenes=3。

最终构建：zip 26,131,555 字节 SHA-256 f957ea35f2ce62400e6338233f2c8d89c0356552357188dc709426c0483a4179；Host 47932 / desktop 30836；Node 225 passed，Rust 390 passed / 2 ignored。

## 2026-12-23 追加真实渲染 smoke：R4-UI-17a

69. **CLI → Compiler → Job → Skia → FFmpeg 真实渲染**
   - 含 audio track 的 fork r4-remove-scene-undo-acceptance Rev16 执行 autov render（Microsoft YaHei=msyh.ttc，30fps）：job-2a21851bbc1d7bb68b8bc562 `failed` 0/2，terminal_reason 为 `the M0 2D scene renderer does not draw overlay/caption/audio tracks (1 track(s) present); only the primary scene track is supported`。真实预览/成片的非 primary 轨道能力仍缺。
   - 另建 r4-real-render-acceptance：CLI apply 生成 1s scene-render + rect layer + sequential placement → rev-beea037e84cd-2；autov render --fps30 --font Segoe UI=segoeui.ttf → job-b4fbcd713e506b6ba5a054f5 `succeeded` 2/2；artifact-8fa935edcf75c7987f72b226 为 video/mp4 9890 bytes，content_hash 2310f9fac4a88f32c71ddf68c99b46b3b3c3dc365809c5607a21211c14ec21f7；ffprobe：h264 1920×1080 30/1 1.000s 30 frames，文件 sha256 相同。
   - 未勾选 6.2 / R4-UI-17：primary-only 路径只算基础验证，未覆盖多轨/CJK 文本 golden/真实素材/工作台预览 UI。详见 [真实渲染 smoke 报告](../reports/S1-2026-12-23-v096-real-render-smoke.md)。

## 2026-12-23 追加真实验收：R4-UI-17b 导出前轨道渲染警告

70. **含非 primary 轨道 Revision 的导出预警**
   - protocol20 fork r4-remove-scene-undo-acceptance Rev16（1 条 audio track）点击顶部“导出”：抽屉显示“导出 / 准备导出”，并显示“当前 M0 2D renderer 尚不支持旁白/字幕/叠加等非 primary 轨道（此 Revision 有 1 条）。直接导出会在渲染阶段失败；请移除轨道后再导出或等待 renderer 支持。”
   - 与当日真实渲染 smoke 的 renderer terminal_reason 一致；不是渲染成功或已支持的宣称。trackCount=0 路径由 export-panel 单测确认不显示该警告。

最终构建：zip 26,132,393 字节 SHA-256 e5fe69b35faa81e364156b15ab7f544f4c004ff50ea253df67c91fa78e5da935；Host 22760 / desktop 3612；Node 226 passed，Rust 390 passed / 2 ignored。

## 2026-12-23 追加自动化证据：V096-T05 视图切换不改指纹

71. **View switch fingerprint invariant（Node app test）**
   - `view-specific center surfaces...` 测试新增：捕获 Host revision composition 的规范 JSON 的 SHA-256；经过创意方案→故事板→动画→时间线→创意方案切换并改变选区后，重新读取的 Host revision composition hash 不变；显式复核只增加 1 次 getRevision 读取；previewChange/adoptProposal 调用数均为 0；context.revisionId 仍为 r7。
   - 仅补“切换视图不产生指纹变化”的自动化证据；全部视图×目标失效组合还未逐一重验，V096-T05 与 15.3 继续保持部分证据、不整体通过。

## 2026-12-23 追加真实验收：R4-UI-17c muted audio 渲染 + 真实中文文本 Rev16

72. **muted audio 不再阻塞渲染；Rev16 真实产出**
   - 修复 renderer 拒绝所有非 primary tracks：空轨道和 `Audio && muted`（无 items 或无贡献）合法跳过；overlay/caption/未静音 audio 仍 `UnsupportedOperation`。
   - Skia 集成测试：muted audio 渲染成功且像素正确；未静音拒绝。工作台 countUnsupportedRenderTracks helper 同步过滤，Node 227 / Rust 391 / OpenSpec 8 通过。
   - 新 CLI 对 fork r4-remove-scene-undo-acceptance Rev16（2 个 Microsoft YaHei 文本层 + muted audio）使用新 key 真实渲染：job-76d1f28c7eb6dc1d88423053 succeeded 2/2；artifact-416c71862e89370f323f188c video/mp4 16104 bytes hash 845f34120dd90503a43d891d56a547cc029df71bd37061f7a251cbc5c56ec99b；ffprobe h264 1920×1080 30/1 10.000s 300 frames，无音频流，文件 hash 一致。
   - 真机 protocol20 Rev16 导出抽屉此前显示的非 primary track 警告已消失；这是 muted audio 合法跳过，不是把未静音 audio/caption 当作已支持。旧默认 key 会返回旧 failed job，需新 key 重跑。
   - 最终构建：app bins5m43s、desktop6m53s；zip 26,133,554 字节 SHA-256 e4c442759edc18f829476f1c0e742dced164b7b306df01066e559bb08692c29f；Host 53680 / desktop 39328。

## 2026-12-23 追加自动化证据：目标失效 fallback 不再伴随写调用

73. **V096-T05 target invalid app test 补强**
   - missing restored object 测试的 bridge 新增 previewChange/adoptProposal 调用计数；加载有效 Revision 但上次选中 layer 已消失时，测试断言 mutationCalls=0、选区回退到 scene-1、显示 “The selected target no longer exists” 提示，并把恢复选区写入本地。
   - 与四视图 view-switch 指纹 hash 不变量合并后，目标失效与纯导航都有自动化证据；全部视图×失效组合仍未逐一枚举，V096-T05 / 15.3 仍保持部分证据。

## 2026-12-23 追加自动化证据：四视图 × 选中 layer 失效

74. **V096-T05 four-view invalid-target matrix**
   - 新增 app 集成测试循环 `brief` / `storyboard` / `animation` / `timeline`：选中存在的 layer-1 后切到删除该 layer 的 r2；四视图均断言 selection 回退 scene-1、显示 “The selected target no longer exists”、context.view 保持原视图、previewChange/adoptProposal 调用数为 0。
   - Node 228 passed / 0 failed。scene/clip/none 等其它失效类型有 selection-recovery 单测，尚未与四视图做全笛卡尔积；V096-T05 / 15.3 保持部分证据不勾选。

## 2026-12-23 追加自动化证据并关闭 V096-T05 / 15.3

75. **V096-T05 全矩阵通过**
   - 新增 app 测试：四视图分别 × {scene 缺失→scene-1，object 所属 scene 缺失→scene-1，clip 缺失→none，none 保持}；每格断言回退后稳定选区、targetMissing 提示（none 除外）、context.view 不变、previewChange/adoptProposal 零调用。
   - 连同 view-switch 指纹 SHA-256 不变量、迟到回执隔离测试、此前真实 GUI 四视图/Inspector 证据，V096-T05 判定通过；15.3 勾选。其余 T01–T04、T06–T08 仍未整体通过。
   - Node 229 passed / 0 failed。

## 2026-12-23 追加验收：Rev16 真实导出绑定 + AcceptanceReport + 审批门禁

76. **真实产物 → export binding → acceptance report → 审批门禁**
   - `autov export prepare`：head Rev16，3 scenes，18000ms，drafts 0，empty false。
   - `autov export confirm --revision Rev16 --expected-head Rev16`：成功，binding `export-binding-ce72a7ef974431e906ed94c8`，无 ignored drafts。
   - 对真实成功的 job-76d1f28c7eb6dc1d88423053 运行 `autov acceptance create`：得到 `acceptance-job-76d1f28c7eb6dc1d88423053`，required_outputs 1 项 satisfied，technical_status=passed，policy_status=not_required，review_status=pending，delivery_status=ready_for_review，losses/warnings 0，evidence_refs 2；delivery list 出现该报告。
   - 工作台点击“接受交付” → Host 返回 `authorization_required` / `this change requires the trusted local approval/import channel` / stage `host.approval`。`RecordAcceptanceReview` 是 approval mutation，仅受信 `autov-approve acceptance-review`（需终端 CONFIRM）可提交；Agent 未自签、未输入 CONFIRM，报告仍 pending。
   - 修复 UI 泛化“交付审阅失败”：delivery-review-controller 将 authorization_required 映射为 approvalRequired，delivery-detail/i18n 显示可操作提示：`autov-approve acceptance-review --job <job-id> --actor <actor> --decision accept|reject`（并按提示 CONFIRM）。重建后真机再次点击显示该提示且报告仍 pending。
   - 结论：真实渲染产物、导出绑定和 ready_for_review 报告已形成，但未形成 accepted 交付；T08 仍部分证据。

最终构建：app bins1m39s、desktop4m36s；zip 26,134,191 字节 SHA-256 a969bc5c14dc9d00602e6f718ec05ccdd70c4cfe39041e342021df2531bf4b2f；Host 35548 / desktop 7196；Node 229 passed，Rust 391 passed / 2 ignored。

## 2026-12-23 追加真实验证：空项目导出阻断

77. **V096-T08 empty project export block**
   - 新建项目 r4-empty-export-acceptance Rev1 `rev-d3aaf5ff5277-1`。
   - `autov export prepare`：empty=true、scene_count=0、duration_ms=0、draft_count=0。
   - `autov export confirm --revision rev-d3aaf5ff5277-1 --expected-head rev-d3aaf5ff5277-1`：exit1；validation_failed，“project has no adopted scene content to export”，stage export.confirm，details.reason=empty_project。
   - 空项目导出前阻断有真实 CLI 证据；未产生导出绑定。T08 仍因受信审批未完成、V5 多产物不继承等边界保持部分证据。

## 2026-12-23 追加：V5 不继承验收契约重跑，V096-T08 判定通过

78. **new_revision_does_not_inherit_a_previous_acceptance_report 通过**
   - cargo test -p autov-app --test acceptance_report_contract new_revision_does_not_inherit_a_previous_acceptance_report：1 passed / 0 failed。
   - 结合真实 Rev16 export binding、真实渲染 AcceptanceReport（technical passed/ready_for_review）、空项目 confirm validation_failed(empty_project)、既有草稿+固定 V4 导出 GUI 证据，V096-T08 判定通过。
   - Acceptance review 未人工 CONFIRM：报告仍 pending / ready_for_review，非 accepted；T08 通过不等于交付已 accepted。15.4 仍因 T01/T07 未整体复验保持未完成；T02 于 2026-12-23 补证通过。

## 2026-12-24 追加真实验收：V096-T01 真实磁盘满（ENOSPC）

- 管理员创建 64MB NTFS VHD `T:`（AUTOVT01）；隔离 `T:\ws` 启动真实 Host/desktop。
- 正常草稿保存 seq1（draft-ad8…）后，`fsutil file createnew` 将卷压到可用 8192 bytes。
- UI 输入新文本触发自动保存：显示“保存失败；输入内容仍保留在本机”+“本机存储空间或数据库暂时不可写；你的输入仍保留可复制，请释放空间或稍后重试。”；textarea 值保留，localStorage recovery 保留同一文本/baseRevision，序号仍1。
- 此时 CLI `project list` 也返回 database `configure sqlite pragmas: disk I/O error`；删除 filler 后点“保存草稿”成功→seq2，recovery 清空。
- CLI `--actor local-user` 读回 seq2 text、head/aggregate 25 未变；重启 Host/desktop 后草稿仍读回 seq2。
- T01 补证通过；15.4 仍未勾（剩 T07 等）。证据：reports/S1-2026-12-24-v096-t01-disk-full-pass.md + reports/evidence/2026-12-24-v096-t01/observed.json。最终 demo Host 31836 / desktop 31724（恢复）。
