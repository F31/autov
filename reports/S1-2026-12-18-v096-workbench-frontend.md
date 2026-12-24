# V0.9.6 任务 15.3 进展：工作台前端基础（动态 Host 数据 + i18n）

> **范围纠正（2026-12-23）**：用户指出移动端从未设计/批准。M1–M3 移动基线、移动专属 CSS（单列恢复/jobs 行/底部导航）与对应专用报告已回退移除；本页中 mobile/M1–M3 段落仅为撤回前历史记录，**不作为当前验收依据**。见 [范围纠正报告](S1-2026-12-23-v096-r4-ui-scope-correction.md)。


> 日期：2026-12-18（UTC+08:00）
> 任务：`build-base-v092` 15.3，保持未完成。
> 结论：新增独立的 `apps/workbench` 前端基础，不复制未跟踪静态原型中的示例项目；项目/Revision 只来自 Host bridge，缺失桥接时结构化失败而不回落演示数据。新增 zh-CN/en 消息表与 EditorContext 纯模型，9 个 Node 测试通过。尚未接入 Tauri 2 桌面壳、IPC 代理、真实四视图渲染与 V096-T05 桌面验收。

## 本次完成

### 文件

- `apps/workbench/package.json`：私有 ESM 包，`node --test` 命令，无第三方依赖；
- `apps/workbench/index.html`：空应用挂载点，无硬编码项目名或文案；
- `apps/workbench/src/i18n.mjs`：`SUPPORTED_LOCALES = ["zh-CN", "en"]`，两种语言同一组消息键，`t(locale, key, params)` 支持插值与中文回退；
- `apps/workbench/src/editor-context.mjs`：四视图 `brief/storyboard/animation/timeline`、稳定选区、项目切换清理与请求代次（generation）；视图切换/选区/播放头变化只更新会话上下文，不写 Revision、不创建草稿；
- `apps/workbench/src/host-adapter.mjs`：`createHostBridge` / `loadWorkbench` 强制 Host bridge，按真实 snake_case Host 字段归一化项目卡片；无项目返回空数组，响应畸形返回 `HostContractError`，bridge 缺失返回 `HostUnavailableError`，绝不使用示例数据兜底；
- `apps/workbench/src/app.mjs`：最小动态工作台壳，所有项目名、Revision、空状态与按钮文案来自 Host 响应或 i18n 消息表；使用 `textContent` 构建 DOM，不使用 `innerHTML`。语言切换、项目切换、视图切换驱动 EditorContext 规则。

### 测试

`apps/workbench/tests` 三个测试文件、9 个 Node 测试全部通过：

- i18n：两种语言的键集合完全一致，插值与未知键回退正确；
- EditorContext：切视图/选区不改变项目与 Revision，切项目清空选区并重置视图，迟到响应按 generation/项目隔离，非法视图/选区被拒绝；
- Host adapter：项目数据动态来自 bridge；缺失 bridge 或畸形响应不回落示例数据；扫描工作台源码与 HTML 确认不含静态原型项目名，也不使用 `innerHTML`。

命令：`node --test tests/*.test.mjs`（工作目录 `apps/workbench`）→ **9 passed / 0 failed**。

## 未完成与边界

- 没有新增 Tauri 2 壳、受控 IPC 命令、capability、打包配置或桌面窗口；`window.__AUTOV_HOST__` bridge 需要后续 Tauri 代理实现（映射 HostRequest::ListProjects 等）。
- `app.mjs` 是最小工作台壳，不包含完整四视图画布、右侧唯一编辑面板、辅助抽屉、真实预览/时间轴渲染与交互；任务 15.3 保持未完成。
- 现有 `docs/autov.html` 仍是用户未跟踪的静态原型，未修改、未引用、未复制其中演示数据。
- 尚未执行 TypeScript 严格类型检查、ESLint/Prettier 与前端构建门禁（任务 3.8 仍为未完成）；当前基础为无依赖 ESM，等待正式前端工程时接入。
- 没有真实桌面/可访问性/焦点测试与 V096-T05 验收证据。

## 补记：Tauri invoke 桥接层（前端侧）

- 新增 `src/tauri-bridge.mjs`：`invokeHost` 将唯一的 `host_request` 调用结果解包为 HostResponse 信封；`createTauriBridge` 显式要求 `workspaceId`，按真实 HostRequest tag 构造 `list_projects` 与 `list_editing_drafts` 请求，actor 由调用方传入。
- `HostRpcError` 保留 Host 的 `code/message/details/retryable`；缺失 invoke、缺失 workspace、非预期响应变体分别结构化拒绝，不回落示例数据。
- `app.mjs` 自动选择 `window.__AUTOV_HOST__` 或 `window.__TAURI_INTERNALS__.invoke`（配合 `window.__AUTOV_WORKSPACE__` / `window.__AUTOV_ACTOR__`）创建 bridge；无 bridge 时进入本地化 hostMissing 状态。
- 新增 4 个 Tauri 桥接测试，Node 测试合计 **13 passed / 0 failed**。仍未新增 Rust Tauri crate、`#[tauri::command] host_request`、capability/打包配置或真实桌面窗口；任务 15.3 保持未完成。

## 补记：检查与导出动态交互（任务 15.4 进展）

- `tauri-bridge.mjs` 新增 `listChecks`、`prepareExport`、`confirmExport` 映射，分别调用 Host `list_checks`、`prepare_export`、`confirm_export` 信封；确认导出显式传 revision_id、expected_head_revision_id 与 continue_with_drafts。
- 最小工作台壳按当前项目动态显示检查快照的通过/阻断/过期/未运行状态与问题计数，以及“准备导出”返回的未采用草稿告警、查看草稿与继续导出已采用版按钮；错误使用本地化文案，不自动修复检查或采用草稿。
- i18n `zh-CN`/`en` 同步补充检查与导出消息键，测试校验两语言键集合一致。
- Node 测试新增 1 个桥接映射测试，合计 **14 passed / 0 failed**。仍缺保存状态/恢复副本、完整检查定位与复查界面、候选交互、焦点/可访问性、故障注入和桌面验收；15.3/15.4 保持未完成。

## 补记：检查问题定位与复查

- `tauri-bridge.mjs` 新增 `revalidateCheckIssue`，映射 Host `revalidate_check_issue` 与 `check_issue_revalidated` 信封，携带 project/actor/revision/issue_id 与稳定 target。
- 最小工作台壳在检查快照下列出 `issues` 与 `draft_issues`，每条按规则 ID、稳定目标类型与“复查此项”按钮展示；点击后调用详情复验并显示本地化的 `Present/Resolved/Stale/TargetMissing` 结果，不按列表序号定位。
- i18n 新增检查定位、复查与目标类型文案（zh-CN/en）；新增桥接测试，Node 测试合计 **15 passed / 0 failed**。仍无完整画布定位跳转、Tauri 原生窗口与桌面验收。

## 补记：动态草稿保存与状态

- `tauri-bridge.mjs` 新增 `saveDraft` 映射 Host `save_draft`，传递 kind/target/base_revision_id/expected_seq/payload/asset_refs/request_key，并解包 `draft_saved` 回执。
- 工作台在选定项目后通过 Host 读取当前 actor 的草稿列表；提供未采用草稿输入与“保存草稿”按钮，按已有 script/project_root 草稿序号计算 expected_seq，以 request_key 保证保存幂等。
- 保存过程显示“保存中”“草稿已存本机·未采用”与失败提示；保存失败不会清空本机输入，切项目/迟到响应按 generation 隔离。i18n zh-CN/en 补齐草稿相关文案。
- 新增桥接测试，Node 测试合计 **16 passed / 0 failed**。仍缺恢复副本、候选交互、完整界面与桌面验收；15.4 保持未完成。

## 补记：本机未保存恢复副本

- 新增 `src/recovery.mjs`：按 actor/project 隔离的本地恢复副本，封装 localStorage 的写入/读取/清理；异常或损坏的存储不会产生权威草稿数据。
- 工作台草稿输入变化时写入恢复副本；切回项目加载草稿时如存在恢复副本则回填并显示本地化“尚未被 Host 保存”提示；Host `save_draft` 成功后才清理恢复副本，失败时保留输入与恢复副本。
- 新增 3 个恢复副本测试，Node 测试合计 **19 passed / 0 failed**。仍缺候选交互、完整检查/导出 UI、焦点可访问性、故障注入与桌面验收；15.4 保持未完成。

## 补记：候选预览、采用与取消

- `tauri-bridge.mjs` 新增 `previewChange`、`adoptProposal`、`dismissProposal` 映射，分别对应 Host `preview_change`/`adopt_proposal`/`dismiss_proposal` 与 `proposal_preview`/`proposal_adopted`/`proposal_dismissed` 信封。
- 工作台最小候选区允许输入 CompositionCommand JSON，调用预览并显示影响对象数；采用时显式携带 proposal_id、expected base revision、expected input drafts 与幂等键；取消只调用 dismiss，不删除任何草稿。
- i18n `zh-CN`/`en` 补齐候选相关文案；新增候选桥接映射测试，Node 测试合计 **20 passed / 0 failed**。仍无完整候选 diff/冲突可视化、焦点可访问性、故障注入与桌面验收；15.4 保持未完成。

## 补记：重渲染焦点恢复

- 新增 `src/focus.mjs`：交互控件以稳定 `data-focus-key` 标记，完整 DOM 重渲染前记录当前焦点，渲染后按同一 key 恢复焦点。
- 已覆盖语言/项目选择、四视图按钮、草稿输入/保存、候选输入/预览/采用/取消、检查刷新/问题复查与导出准备/继续按钮；按钮重绘后不再无条件丢失键盘焦点。
- 新增 2 个焦点往返测试，Node 测试合计 **22 passed / 0 failed**。仍缺完整键盘导航/读屏实测、故障注入和桌面验收；15.4 保持未完成。

## 补记：读屏状态与 aria-busy

- 新增 `src/a11y.mjs`：保存/采用进行中为工作区主区设置 `aria-busy`；保存、候选、检查、导出与错误等动态状态使用 `role=status` / `aria-live=polite`，读屏可以获知状态变化。
- 新增 2 个可访问性属性测试，Node 测试合计 **24 passed / 0 failed**。仍缺完整键盘导航/读屏实测、故障注入、真实桌面 GUI 与 V096-T05 验收；15.4 保持未完成。

## 补记：保存失败的故障注入测试

- 新增最小 Fake DOM 测试驱动真实 `createWorkbench` 控制器；通过 Host bridge 注入 `save_draft` 失败。
- 验证失败时输入保持、恢复副本保留、英文错误状态显示、请求携带 expectedSeq/baseRevisionId；随后注入成功响应，恢复副本被清理、草稿列表动态刷新为 Host 返回的新草稿。
- Node 测试合计 **25 passed / 0 failed**；仍未完成真实 Tauri WebView/桌面故障注入与其它操作错误路径验收。

## 补记：采用候选后的 head/Revision 刷新

- 修复候选采用后前端仍持有旧 Revision 的问题：采用成功后重新通过 Host 读取项目卡片，更新当前 EditorContext 的 revisionId/revisionNumber，再刷新草稿列表。
- 新增 Fake DOM 测试：模拟 r7→r8 的采用结果，验证前端 context 更新为 r8 且草稿列表仍动态保留；Node 测试合计 **26 passed / 0 failed**。

## 补记：项目名 ▾ 保存与版本菜单

- `tauri-bridge.mjs` 新增 `list_named_versions` 映射；工作台项目菜单按钮显示动态项目名，打开后显示当前 Revision、动态命名版本列表与草稿摘要/状态。
- 交付汇总当前无 Host 列表查询合同，菜单明确显示“交付汇总尚未接入”，不使用静态示例数据；待后续补 Host 合同。
- i18n `zh-CN`/`en` 补齐项目菜单文案，新增命名版本桥接测试；Node 测试合计 **27 passed / 0 failed**。

## 补记：项目交付汇总 Host 合同与动态菜单

- 新增 HostRequest `ListProjectAcceptanceReports { workspace_id, project_id }` 与 HostResponse `AcceptanceReports`，Host 协议升至 **11**；核心用例按项目 scope/Job 过滤 AcceptanceReport 并按创建时间稳定排序；CLI 新增 `delivery list --project <id>`。
- 桥接新增 `list_project_acceptance_reports` → `acceptance_reports`；项目名 ▾ 菜单动态显示本项目交付列表（acceptance_id + 本地化 delivery_status），空列表/失败状态本地化，不再显示“尚未接入”占位。
- 新增 Host 请求往返测试、Host 列表断言与前端桥接测试；前端 Node 测试 **28 passed / 0 failed**；全量 Rust **380 passed / 2 ignored** 通过（kernel 首次链接重试一次）。

## 补记：结构化错误到本地化下一步

- 新增 `src/errors.mjs`，把导出准备/确认的 HostRpcError details.reason 与 revision_conflict 映射为 zh-CN/en 的下一步文案：版本变化重选、空项目先编辑采用、未采用草稿确认、素材撤权替换/重授权、检查过期重查与通用重试。
- 工作台导出错误状态现在使用该映射，不再只显示笼统失败；新增 2 个错误映射测试，Node 测试合计 **30 passed / 0 failed**。

## 补记：检查目标到 EditorContext 选区定位

- 新增 `src/locate.mjs`：将检查快照的 Scene/Layer `CheckTarget` 按稳定 scene_id/layer_id 映射为 EditorContext `scene`/`object` 选区；Asset、Revision 或畸形目标不改变当前选区。
- `revalidateIssue` 成功后应用选区并保留 generation/project 迟到隔离；新增 2 个映射测试，Node 测试合计 **32 passed / 0 failed**。仍缺完整画布滚动定位、目标删除后的只读历史视图和真实桌面验收。

## 补记：导出 head 冲突后的重选闭环

- `confirmExport` 捕获 `export_head_changed`（details.reason）时自动通过 Host 重新读取项目卡片，更新 EditorContext 的 revisionId/revisionNumber，再显示本地化“版本已变化，请重新选择导出版本”提示。
- 新增 Fake DOM 测试模拟 r7→r8 的 head 冲突；验证 context 刷新为 r8 且显示下一步文案。Node 测试合计 **33 passed / 0 failed**；全量 Rust 基线仍为 **380 passed / 2 ignored**。

## 补记：检查问题稳定目标 ID 展示

- `locate.mjs` 新增 `targetIdentity`，从 CheckTarget 提取稳定 ID（scene_id/layer_id/asset_id/draft_id/plan_id/job_id/acceptance_id 等）；问题列表同时显示 rule_id、本地化目标类型与稳定 ID。
- 新增目标 ID 测试，Node 测试合计 **34 passed / 0 failed**。仍缺完整画布滚动定位与目标删除后的历史只读视图。

## 补记：项目菜单草稿汇总与已保存状态

- 项目名 ▾ 菜单内新增当前 actor 草稿数量/空状态；Host `save_draft` 成功后同时显示“已保存”与“草稿已存本机·未采用”，并将二者作为读屏状态消息。
- 更新 Fake DOM 保存成功断言；Node 测试仍为 **34 passed / 0 failed**。

## 补记：按 R4 指南/原型重构工作台视觉与信息架构

- 新增 `apps/workbench/styles.css`：采用 R4 深色设计 token（bg/header/panel/line/text/sub/accent/mint/amber/red/field/stage），品牌顶栏、项目工具条、四视图标签、三栏 editorbody（左资料/草稿、中间舞台、右属性/检查/候选/导出）与空状态/响应式布局。
- `app.mjs` 重排为 R4 信息架构：品牌栏显示标题、中文标记、本地工作区徽标与语言选择；项目栏显示项目下拉、项目名 ▾ 菜单、当前 Revision 与四视图标签；左侧放置保存/版本菜单与动态草稿/恢复状态；中间舞台显示当前视图、稳定选区与 Revision；右侧 Inspector 放置候选、检查计数/问题目标/复查、导出确认与错误下一步。
- 所有项目、Revision、命名版本、交付、草稿、检查、错误仍来自 Host 动态数据；i18n zh-CN/en 新增 badge/舞台提示文案。原型静态示范项目数据未复制。

## 补记：R4 最终效果布局增强（rail / transport / storyboard / timeline）

- 左侧增加 R4 风格主导航 rail（首页/项目/工作台/素材/任务/交付/设置），当前“工作台”为活动项；未接入 Host 的页面明确禁用并给出本地化说明。
- 舞台增加 transport 状态条（预览就绪、16:9 工作版本）、故事板区（当前视图与稳定选区动态卡片）与时间轴区（画面/旁白/字幕轨道占位，明确未绑定片段）。
- 品牌栏标题改为“映序 · AI 视频创作工作台”并补充本地化产品文案；桌面壳重建 2m57s，新部署包 25,573,462 字节，SHA-256 `02a64a7c830e8bbd41c8cf0a3fefff5dfdf395b1d84189a41a7d84270710f50a`，18 条解压校验一致。

## 补记：真实 Revision Composition 驱动舞台/故事板/时间轴

- 桥接新增 `revision_get` → `revision`，校验 `composition.scenes` 数组；工作台在项目切换时加载当前 Revision。
- 故事板卡片按真实 composition.scenes 渲染，显示 scene.id/图层数；点击卡片通过 selectContext 更新稳定 scene 选区。
- 舞台显示当前 Revision 与选中场景图层数；时间轴轨道优先显示选中场景的 layer.id，未绑定时显示本地化空态；无场景时显示明确空态。
- 新增 revision_get 桥接测试，Node 测试合计 **35 passed / 0 failed**。

## 补记：Canvas 预览层与真实演示场景

- 舞台画布新增 `.preview-layers`：按当前选中场景的真实 layers 渲染文本层内容、图像素材层占位与形状层；无场景仍显示明确空态。演示工作区通过 Host `apply` 动态添加 `scene-1` + 文本层“映序 · R4 工作台”，并写入演示工作区（非前端硬编码）。
- i18n 新增图像/形状层文案；Node 测试仍为 **35 passed / 0 failed**。桌面壳重建 3m31s、打包 25,574,631 字节，SHA-256 `63aa4f756d750bf209ffbcb1cf7996b0b4c1bdcb0e5341ae268fd41dac94a50d`。

## 补记：R4 首页 / 我的项目动态页面

- rail 的首页、项目、工作台可切换；首页显示动态最近项目卡片（来自 Host 项目列表）与查看全部入口；我的项目页显示动态项目卡片、草稿数、继续编辑、项目名搜索过滤与空态。
- 点击项目卡片/继续编辑会进入工作台并加载该项目的动态 Host 数据；未接入 Host 的素材/任务/交付/设置页面仍明确禁用并本地化说明。原型静态示例卡片未被复制。
- 新增 Fake DOM 测试验证中英文页面切换、动态项目渲染与搜索空态；Node 测试合计 **36 passed / 0 failed**。
- 桌面壳重建 5m09s，新部署包 25,575,245 字节，SHA-256 `ecc77edb46d95c07ae987e9b55b19af19c0c914e1c1ba384e24680635dcd7c70`，18 条校验和一致。

## 补记：R4 交付历史动态页面

- rail 的“交付”可进入交付历史页：从当前项目的 `list_project_acceptance_reports` 动态显示 AcceptanceReport 的 acceptance_id、revision 与本地化状态；无项目/加载/失败/空列表均有本地化状态，不写死示例记录。
- 新增 Fake DOM 测试验证交付页动态记录与状态；Node 测试合计 **37 passed / 0 failed**。
- 桌面壳重建 1m47s，最新部署包 25,575,808 字节，SHA-256 `af287382aa87909f66288c7946fcf4ea21fd49667fb0a87a1e05a895260a49cc`。

## 补记：R4 素材库动态页面

- rail 的“素材”页面已接入 Host `search_asset_library`：按当前项目显示可见资产卡（asset_id/原始文件名、media_type、字节数、available、workspace/project scope），支持按资产 ID/哈希前缀/文件名搜索（请求带 query/include_unavailable），无项目/加载/失败/空结果均有本地化状态。
- 新增素材库桥接测试与 Fake DOM 页面测试，Node 测试合计 **39 passed / 0 failed**。未复制原型静态素材数据。
- 桌面壳重建 4m18s，最新部署包 25,576,998 字节，SHA-256 `c95a56325d9f00b3faa94ce3d7de2a4bccfb97c69fd0e646ba0a86c23aa811c0`。

## 补记：R4 任务中心动态页面

- 新增 Host `ListProjectJobs { workspace_id, project_id }` / HostResponse `Jobs(Vec<Job>)`（Host 协议 12）与核心用例：按项目目录、Plan scope 过滤 Job 并稳定排序；CLI 新增 `jobs list --project <id>`。
- rail 的“任务”页面接入 `list_project_jobs`：显示当前项目真实 Job 的 job_id、plan_id、本地化 state 与 terminal_reason；无项目/加载/失败/空列表有本地化状态，不写死原型任务示例。
- 新增 Host 请求往返测试、Host 列表断言、桥接测试与 Fake DOM 任务页测试；Node 测试 **41 passed / 0 failed**，全量 Rust **381 passed / 2 ignored**。任务中心暂未接取消/重试操作，后续补。
- Host 协议 12 的 Core/CLI release（5m04s）与桌面 release（14m27s）重建并打包：最新包 25,587,781 字节，SHA-256 `0e756cea747ea9fafaecc7e13d6cf635e322b71ae4863b07f4217d3d83452cd0`。

## 补记：素材引用/移除项目引用

- 桥接新增 `list_project_assets`、`attach_asset`、`detach_asset`；素材卡根据当前项目 `ProjectAssetReference` 判断是否已引用，按钮显示“引用到项目/移除项目引用”，attach 生成幂等 `workbench-asset-*` request_key，成功后刷新项目引用并显示本地化反馈。
- 新增桥接与 Fake DOM 测试覆盖 attach/列表/界面按钮切换；Node 测试合计 **42 passed / 0 failed**。
- 桌面壳重建 2m40s，最新部署包 25,589,193 字节，SHA-256 `926048d9feec4150cb21b2b2e6b3dc14eb36f69a36f0730802ba9b19eddc1a2b`。

## 补记：设置页与运行时信息

- Tauri `workbench_context` 的 `workspace_id` 注入 createWorkbench/bridge 运行时上下文；设置页显示真实 Workspace、当前 actor、zh-CN/en 语言切换与本地工作区隐私说明。
- AI 助手/模型设置尚未接入运行时，设置页明确说明并省略假开关/假模型配置。新增 Fake DOM 设置页测试，Node 测试合计 **43 passed / 0 failed**。
- 桌面壳重建 4m12s，最新部署包 25,589,611 字节，SHA-256 `f8be1552fd647e0f5433865aa4f345c75c03b06993fcf820678bc4e568149186`。

## 补记：Inspector 选中文本预演/差异/采用

- 选中真实 Text 图层后，右侧 Inspector 显示当前选中文本编辑区与“预演文本修改”：通过 Host `preview_change` 发送 `set_layer_text` 命令，保留已采用 Revision 不变；显示“已采用/候选”对比 `<del>/<ins>` 差异，再采用或取消；原始命令 JSON 归为“高级：命令 JSON”。
- 新增 Fake DOM 测试覆盖选中文本、预演请求、差异文案与采用；Node 测试合计 **44 passed / 0 failed**。
- 桌面壳重建 3m52s，最新部署包 25,590,400 字节，SHA-256 `1a3fd617764e3352eadf07c47b8415a6c99a60c29b4c5fe2509c929e1ae3a307`。
- 补记：时间轴真实图层改为可点击按钮（aria-pressed），点击更新稳定 object 选区并打开对应 Text 预演 Inspector；Fake DOM 测试改为通过点击时间轴 layer-1 进入预演。桌面壳重建 2m55s，最新部署包 25,590,807 字节，SHA-256 `42a823f59346a0623dca55a0214e70239c1d921eba409021ba80cdd7a61d2d49`。

## 补记：画布层直接选择与真实文本样式

- 画布 `.preview-layer` 改为可点击按钮，点击真实 Text/Image/Rect 层更新稳定 object 选区并打开对应 Inspector；Text 层用 Composition 真实 color/font_size 生成预览样式；Fake DOM 文本预演测试改由点击画布层进入。
- 桌面壳重建 5m01s，最新部署包 25,590,963 字节，SHA-256 `70b2632ad6c93e58725b54a0eee7d086fef14ac6b9fe7b6abdb15cf6c6c7a522`。

## 补记：任务中心取消任务

- 任务中心非终态 Job 显示“取消任务”按钮；桥接新增 `cancel_job`，按 Host CancelOutcome（requested/already_cancelled/already_terminal）显示本地化反馈，成功后重新加载项目 Job 列表；失败显示本地化错误。新增桥接与 Fake DOM 任务取消测试，Node 测试合计 **45 passed / 0 failed**。
- 桌面壳重建 4m59s，最新部署包 25,590,873 字节，SHA-256 `1b380048af71b6d8d7d98b49e3407651c6e0867387ba66557dbf0f79e39d784f`。

## 补记：任务中心 Kind/进度/phase 展示

- Job 行新增真实 `kind`（operation/preparation/production）、`progress.completed_nodes/total_nodes`、indeterminate 文案与可选 phase；终态原因继续显示。更新 Fake DOM 断言，Node 测试仍为 **45 passed / 0 failed**。
- 桌面壳重建 5m58s，最新部署包 25,591,315 字节，SHA-256 `b5e0874687a4f935ddffff71fa418ee3049dba72ae2beccdbc2037b97373babb`。

## 补记：视频检查问题详情与计数分项

- 右侧检查问题列表从 rule_id/目标扩展为真实 severity（错误/警告/提示）、message、suggestion、missing_evidence、evidence_refs 条数，并显示 CheckCounts 的 error/warning/info/blocking 分项；稳定目标 ID 与复查按钮保留。
- 新增 Fake DOM 检查详情测试，Node 测试合计 **46 passed / 0 failed**。
- 桌面壳重建 6m16s，最新部署包 25,591,975 字节，SHA-256 `cca50e06cbd5ff0ae0a5e6c44d84ea2c6ae33439957c603c7130d4a03fa4ba3e`。

## 补记：Inspector 局部选区替换

- 选中 Text 图层后，Inspector 新增“选中片段的替换文本”与“替换选区”按钮：读取 textarea 的真实 selectionStart/End，将选中片段仅在候选文本中替换，再统一走 Host preview_change/差异/采用；取消候选不会改写手工已采用文本。新增 Fake DOM 选区替换断言，Node 测试仍为 **46 passed / 0 failed**。
- 桌面壳重建 5m09s，最新部署包 25,592,448 字节，SHA-256 `4778d9fe220fea1fa4bd9a3cc65105681c14795b8391a535c1379bb0176b7003`。

## 补记：命名版本保存与恢复副本

- 项目名 ▾ 菜单补齐 R4 关键闭环：版本标签输入 +“保存命名版本”调用 Host `name_revision`（当前 Revision/actor）；每个命名版本显示“恢复为副本”调用 `restore_named_version`，成功后刷新项目列表与命名版本并显示本地化结果；空标签/失败有本地化状态。
- 新增桥接与 Fake DOM 测试覆盖 name/restore；Node 测试合计 **48 passed / 0 failed**。
- 桌面壳重建 6m06s，最新部署包 25,593,198 字节，SHA-256 `8530af6553d578e83c9bac05b5b223ce7c81615ab60df4a9cd4dbbe46ddb3ec7`。

## 补记：我的项目改名/复制/归档还原

- normalizeProject 保留真实 `metadata_version`；我的项目卡片新增“改名/复制项目/归档或还原”，分别调用 Host `rename_project`、`fork_project`、`set_project_state` 并携带 expected_metadata_version CAS，成功后刷新项目列表、草稿摘要与状态，空名称/失败有本地化提示。
- 新增桥接与 Fake DOM 测试覆盖 rename/copy/archive；Node 测试合计 **50 passed / 0 failed**。
- 桌面壳重建 5m57s，最新部署包 25,595,814 字节，SHA-256 `a1ebf973c6a7db92246e20a6b10de3d225cf7529f2f16681538809c97cc48484`。

## 补记：项目备份 JSON 生成/恢复副本

- 项目名 ▾ 菜单新增真实 Host `create_project_backup` 与 `restore_project_backup`：生成 ProjectBackup JSON（可复制留存在本机文件）、粘贴备份 JSON 后恢复独立副本；无效 JSON/失败有本地化状态；成功后刷新项目与命名版本。因桌面 capability 未授权文件访问，当前用可复制/粘贴 JSON textarea 而非假文件对话框；外部媒体不包含在备份。
- 新增桥接与 Fake DOM 备份恢复测试，Node 测试合计 **52 passed / 0 failed**。
- 桌面壳重建 5m21s，最新部署包 25,598,110 字节，SHA-256 `65519ead23f35aa665b7964839051d55c64111b791228579f1eb5bc61c8490c0`。

## 补记：Host 草稿回填与旧基准提示

- 修复`草稿继续编辑`：Host `list_editing_drafts` 返回的脚本草稿 `payload.text` 在本地无恢复副本时回填编辑区，并标记已保存；若草稿 base_revision 与当前 Revision 不一致，显示本地化旧基准警告（保留查看/复制，不按序号套用）。
- 本机恢复副本提示旁新增“放弃本机恢复副本”，清理本地恢复键并重新读取 Host 草稿。新增 Host 草稿回填/旧基准 Fake DOM 测试，Node 测试合计 **53 passed / 0 failed**。
- 桌面壳重建 4m42s，最新部署包 25,598,848 字节，SHA-256 `50b74ad652dc642bc4ca256964f9acfa3070c54d3ea2976eeddff29678af2403`。

## 补记：场景固定时长预演

- 选中真实 Scene 后 Inspector 显示场景固定时长（秒）、输入与“预演时长修改”：按原 RationalTime timebase 生成 `set_scene_duration` 命令，经 Host preview_change 显示 5s → 8s 等时长差异，然后沿用采用/取消；Auto 时长场景不伪造固定数值。新增 Fake DOM 时长预演测试，Node 测试合计 **54 passed / 0 failed**。
- 桌面壳重建 5m36s，最新部署包 25,598,917 字节，SHA-256 `ccf628044b2ae5cda41d5000dedff696344fac1d4d9d6ff60a0189d92cedff7b`。

## 补记：导出遇草稿“查看草稿”真实聚焦

- 点击导出警告中的“查看草稿”现在关闭导出准备、重渲染并把焦点恢复到 `draft.input`（支持 scrollIntoView），不再只是无反馈消失；新增 Fake DOM 焦点断言，Node 测试合计 **55 passed / 0 failed**。
- 桌面壳重建 5m19s，最新部署包 25,598,964 字节，SHA-256 `839ed73f32c05fbe3ab67f8b9f08a90d6758696c08e0e9e5aaa5d622f71f1d7f`。

## 补记：创作方案/动画编辑 Inspector 视图差异

- normalizeProject 保留真实 goal；brief（创作方案）Inspector 显示目标标题/说明/目标 FPS/宽高；animation（动画编辑）Inspector 显示选中图层的真实 id、kind、opacity 与 transform（x/y/scale/rotation）。缺少目标/未选中图层有明确本地化空态。新增 Fake DOM 视图差异测试，Node 测试合计 **56 passed / 0 failed**。
- 桌面壳重建 3m05s，最新部署包 25,599,757 字节，SHA-256 `9ccdecc87ea3bd86e4a1baf24ad42a6d1a0a7540e282f6d1162fd5d406842ad3`。

## 补记：时间轴 Inspector 真实轨道信息

- timeline 视图 Inspector 显示真实 `primary_scene_track` id 与 placement：Sequential ordered_refs/场景数，或 Free explicit_placements 数；显示 `tracks` 的 id、Overlay/Audio/Caption kind、items 数、muted/locked；无附加轨道显示明确空态。
- 扩展 Fake DOM 视图差异测试断言时间轴轨道信息，Node 测试仍为 **56 passed / 0 failed**。
- 桌面壳重建 2m35s，最新部署包 25,600,507 字节，SHA-256 `ffc58cccbc9592c8d6068a372e77c135811a495bd5e1aa1735f8d8ed29e0843c`。

## 补记：顶部检查计数与 AI 助手抽屉边界

- 项目工具条新增“视频检查 · N”真实计数入口（点击加载 CheckSnapshot）与“AI 助手”入口；抽屉显示真实当前选区、明确模型推理未接入并提供“打开选中文本预演”手工路径；关闭/返回恢复焦点。新增 Fake DOM 抽屉测试，Node 测试合计 **57 passed / 0 failed**。
- 桌面壳重建 5m21s，最新部署包 25,601,150 字节，SHA-256 `a81780f1616ec4af6ccdc368d274d72430ab098af1dac2e8c978e66292cb31cc`。

## 补记：我的项目状态/有草稿筛选

- 我的项目页新增真实筛选控件：全部/进行中/归档/回收站与“有草稿”，基于 Host 返回的 project.state 与 draft_summary.draft_count 过滤；错误/空结果沿用本地化空态。新增 Fake DOM 筛选测试，Node 测试合计 **58 passed / 0 failed**。

## 补记：素材同名校验与不可用保护

- 素材卡显示真实 asset_id 与 content_hash 前 12 位（同名文件不合并）；`available === false` 时禁用新的“引用到项目”，但已引用仍允许移除。扩展 Fake DOM 素材身份断言，Node 测试仍为 **58 passed / 0 failed**。

## 补记：交付历史跨项目聚合

- 交付历史页新增“查看全部项目交付/仅查看当前项目”切换：逐项目调用真实 Host `list_project_acceptance_reports` 聚合全部项目 AcceptanceReport 并显示所属项目、acceptance_id、revision 与本地化状态；加载/失败/空态本地化。扩展 Fake DOM 交付测试，Node 测试仍为 **58 passed / 0 failed**。
- 桌面壳重建 2m58s，最新部署包 25,601,902 字节，SHA-256 `87a4764d63465a73d8e33418693c6cf73eca786f60495118fa17ae60370e8d04`。

## 补记：交付记录真实详情展开

- 交付历史每条记录新增“查看详情/收起详情”，展开真实 AcceptanceReport 的 job_id/plan_id/plan_hash、goal title、technical/policy/review 状态、required_outputs 数、losses/warnings 数、evidence_refs 数、updated_at 本地化时间（所属项目在当前/全部范围均保留）。扩展 Fake DOM 交付详情测试，Node 测试仍为 **58 passed / 0 failed**。
- 桌面壳重建 3m05s，最新部署包 25,602,329 字节，SHA-256 `7f6763b74a7ce3fad228b14a907e1729fcb2d9a15bdb83e153175803187bf461`。

## 补记：任务中心 JobResult 详情

- 任务行新增“查看结果详情/收起结果详情”，接入 Host `get_job_result`：显示真实 job_result.artifacts 数及 artifacts 的 artifact_id/kind/media_type/byte_len/content_hash 前 12 位，以及是否存在 import_report；加载/失败有本地化状态。新增桥接与 Fake DOM JobResult 测试，Node 测试合计 **59 passed / 0 failed**。
- 素材/任务/交付页面标题下新增“当前项目：{真实项目名}”，避免跨项目引用/任务/交付范围歧义；修复 page 分支提前引用 project 的 TDZ 问题。Node 测试仍为 **59 passed / 0 failed**。
- 桌面壳重建 5m04s，最新部署包 25,603,380 字节，SHA-256 `c28ce28160874091bf6e1e9b337158e9b5123879a4d165322b3786bcaf3596eb`。

## 补记：场景时长驱动的 transport 时间码/scrub

- transport 根据真实 Composition scenes 的 fixed duration 求和生成 `current / total` 时间码与 range scrub（aria-label 本地化）；input 更新 EditorContext.playheadMs（setPlayheadContext）并即时更新时间码，不因拖动重渲染抢走文本焦点；Auto/无时长场景不显示伪造 scrub。扩展 Fake DOM playhead 断言，Node 测试仍为 **59 passed / 0 failed**。
- 桌面壳重建 4m03s，最新部署包 25,603,864 字节，SHA-256 `9a0b9c26c5863df7fe2ff4773018ac15e1447df83e9aeec676cf8c37b75600d6`。

## 补记：transport 上一场景/下一场景

- transport 新增 ◀/▶ 场景导航按钮（本地化 aria-label），按真实 Composition scenes 顺序更新稳定 scene 选区；首/尾场景与空列表正确禁用。新增 Fake DOM 导航测试，Node 测试合计 **60 passed / 0 failed**。
- 桌面壳重建 3m37s，最新部署包 25,604,321 字节，SHA-256 `0b66a508a3aed8262089927da0ed6a3224c73563a060537e44d2a0147d14a1c4`。

## 补记：左侧真实场景列表

- 左侧面板在草稿后新增真实 Composition 场景列表（aria-pressed），点击按稳定 sceneId 更新选区，联动中间故事板/画布/右侧属性；无场景显示本地化空态。Node 测试仍为 **60 passed / 0 failed**。
- 桌面壳重建 4m33s，最新部署包 25,604,784 字节，SHA-256 `cce786b59c61af053f6f0083dfd24b37873db063dd4240ea245e074005c6dffb`。

## 补记：本地播放/暂停 playhead

- transport 新增播放/暂停按钮：按真实固定场景总时长与 playheadMs 每 250ms 推进，直接更新时间码/scrub 的 DOM 值而不逐帧整页重渲染；到末尾自动停止，暂停/切项目/destroy 清理 interval；无 fixed 时长时按钮禁用。扩展 Fake DOM Play/Pause 控件断言，Node 测试仍为 **60 passed / 0 failed**（仅为本地会话 playhead，非真实视频渲染）。
- 桌面壳重建 3m15s，最新部署包 25,604,956 字节，SHA-256 `da6e971f8b7b811638ac80af786ea161523ba0768100a12f5e7823b6fa4713c6`。

## 补记：动态画布尺寸/比例

- 清理静态 `16:9` 显示：transport 画布尺寸文案与 `.canvas` aspect-ratio 均读取真实 `revision.composition.canvas.width/height`（缺失时保留 CSS 回退与 — 文案）；Fake DOM 测试断言 1920×1080 与 `aspect-ratio:1920/1080`。Node 测试仍为 **60 passed / 0 failed**。
- 桌面壳重建 4m59s，最新部署包 25,605,212 字节，SHA-256 `e4da95b4a9a1818d31d8b43be8ac155b7a5e2624cb0a00ddc41cde55f92f3e46`。

## 补记：Rect 预览层真实尺寸/颜色/圆角/透明度

- Canvas Rect 预览按真实 LayerContent(width/height/color/corner_radius) 与 layer.opacity 生成 style（按画布比例缩放、rgba 颜色、border-radius）；Text 层在真实 color/font-size 外增加 opacity，Image 层使用真实 opacity。扩展 Fake DOM Rect 断言，Node 测试仍为 **60 passed / 0 failed**。
- 桌面壳重建 5m06s，最新部署包 25,605,330 字节，SHA-256 `60098fb3537339f1ccaefc481d13428e3c9ca9f137b9b7eec7ecff1ab02a99ec`。

## 补记：预览层真实 Transform

- Text/Image/Rect 画布预览层统一应用真实 Layer.transform：translate(x,y)、scale(scale_x,scale_y)、rotate(rotation_deg)；Text 在真实 font_size/color/opacity 外增加 transform，Rect 在真实尺寸/颜色/圆角外增加 transform。扩展 Fake DOM transform 断言，Node 测试仍为 **60 passed / 0 failed**。
- 桌面壳重建 4m56s，最新部署包 25,605,581 字节，SHA-256 `7730d578fb52cebab6091f119c0521f1a06e793545e61fce25a6a9605d3ea0fa`。

## 补记：动画 Inspector 图层 opacity 预演

- 动画编辑视图选中图层后显示 opacity 输入（0–1）与“预演不透明度修改”：通过 Host preview_change 发送 `set_layer_opacity`，显示旧/新 opacity 差异并沿用采用/取消；非法值失败有本地化状态。扩展 Fake DOM opacity 预演断言，Node 测试仍为 **60 passed / 0 failed**。
- 桌面壳重建 4m41s，最新部署包 25,605,737 字节，SHA-256 `5855a78eb7e754568a4b7e5782e42f3af229ae40d5203afc884397bad13eea94`。

## 补记：动画 Inspector Transform 编辑预演

- 动画编辑视图选中图层后新增 x/y/scaleX/scaleY/rotation 输入与“预演变换修改”：通过 Host preview_change 发送 set_layer_transform（真实 scene/layer 与 transform）；显示旧/新变换差异并沿用采用/取消；非法/非正缩放失败处理。扩展 Fake DOM transform 预演断言，Node 测试仍为 **60 passed / 0 failed**。
- 桌面壳重建 3m57s，最新部署包 25,606,621 字节，SHA-256 `14ac612cf3a89d9100bae619feb00416c0e69d087e2ea428e71647ed85659179`。

## 补记：首页/我的项目新建项目

- 首页与我的项目页新增“新建项目”真实表单：输入项目名后调用 Host `create_project`（goal.title 使用真实输入名），成功后刷新项目列表并自动切换到新项目工作台；空名称/创建中/失败有本地化状态；区分新项目名称与改名输入 aria-label。新增桥接与 Fake DOM 创建测试，Node 测试合计 **62 passed / 0 failed**。
- 桌面壳重建 5m22s，最新部署包 25,607,117 字节，SHA-256 `42f3b5bbc9d38c496208cac5072c62de53067f8960e1225030eb67086d720139`。

## 补记：Esc 关闭抽屉/菜单与焦点恢复

- 工作台根节点注册 keydown Escape：优先关闭项目菜单并恢复 project.menu 焦点，其次关闭 AI 助手抽屉并恢复 assistant.open 焦点；不取消候选。FakeElement dispatch 支持事件对象；扩展助手测试断言 Escape 后内容消失且 activeElement 回到 assistant.open。Node 测试仍为 **62 passed / 0 failed**。
- 桌面壳重建 5m19s，最新部署包 25,607,187 字节，SHA-256 `a532eecf67da9dede274a5dd902e3e06b9cff889b6603efdbc9feccd41ec9139`。

## 补记：项目卡片目标与更新时间

- normalizeProject 保留真实 updated_at_ms；首页与我的项目卡片显示真实 project.goal.title 与本地化 updated_at 时间，缺失时不显示假时间/假目标。Node 测试仍为 **62 passed / 0 failed**。
- 桌面壳重建 5m11s，最新部署包 25,607,310 字节，SHA-256 `d43108bab784927526f283f8c71bb6d363f4432bb4b6f2a8d7da5948b4d95fb7`。

## 补记：首页最近项目按真实更新时间排序

- 首页“最近项目”复制项目数组后按真实 `updated_at_ms` 降序排序并取前 6 个；无更新时间时使用 0 保持稳定相对顺序，不依赖 Host 返回顺序或写死排序。Node 测试仍为 **62 passed / 0 failed**。
- 桌面壳重建 5m31s，最新部署包 25,607,395 字节，SHA-256 `2db2b9761b858396f838d48895a6494b34fcbeaede328e9db4238f722ef2e20d`。

## 补记：人工验收审阅操作

- 交付记录展开详情新增审阅备注输入与“接受交付/拒绝交付”按钮：调用 Host `record_acceptance_review`（真实 job_id、decision=accept/reject、actor、可选 note），成功按当前/全部范围重新加载 AcceptanceReport；保存中/接受/拒绝/失败有本地化状态。新增桥接与 Fake DOM 审阅测试，Node 测试合计 **63 passed / 0 failed**。
- 桌面壳重建 2m51s，最新部署包 25,608,446 字节，SHA-256 `7508a020b3d39bf76e8c5fa4fbc827f62956d0dd9dee6bb5df537b829019852f`。

## 补记：任务中心状态筛选

- 任务中心新增基于真实 job.state 的筛选：全部/进行中（queued/running/verifying/reconciling/retry_wait/input_required/cancelling）/已成功/失败/已取消；筛选与当前项目 Job 列表、取消、详情读取联动，空结果沿用本地化空态。Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 2m13s，最新部署包 25,608,544 字节，SHA-256 `2a4e19202b66a26e4c7a818c031d9ab3dcaef9f8e9e87764fca5c0c22b8127ba`。

## 补记：交付状态筛选

- 交付历史新增基于真实 delivery_status 的筛选：全部/已接受/待审阅/阻塞；与“当前项目/全部项目”范围组合过滤；空结果沿用本地化空态，不写死交付状态。Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 4m07s，最新部署包 25,609,001 字节，SHA-256 `0d10a4274d053a2d34cf984d15d04117cf9d72c4b8a9e23ae6398da8a8d78390`。

## 补记：素材可用性筛选

- 素材库新增基于真实 `available` 的筛选：全部/可用/当前不可用；与 Host 搜索 query 及引用/移除动作组合；不可用仍禁止新引用但可移除既有引用。Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 4m51s，最新部署包 25,609,270 字节，SHA-256 `49cb2a01849409cb9d33f5ed4cedb77d3ac47e03f111ac7410cc05c17a833cad`。

## 补记：素材访问范围筛选

- 素材库新增真实 `access_scope.kind` 筛选：全部范围/工作区共享/项目私有；与 Host query、可用性筛选、引用状态组合；不改变不可用素材的新引用保护。Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 4m11s，最新部署包 25,608,951 字节，SHA-256 `f4114867b7eafb25ae4ddf5c731c314f11f8112eb56127f627abd170945b873f`。

## 补记：素材结果数量与清空搜索

- 素材库在 Host 搜索/本地筛选后显示真实结果数量（{count} 个素材）；存在搜索词时显示“清空搜索”，清空 assetQuery 后重新调用 Host search_asset_library，避免保留过期结果。Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 5m00s，最新部署包 25,609,323 字节，SHA-256 `c7d6bf717d8f56b1f91e1cfdff4f6fae3fb6cb0ded1488540524784051c1adab`。

## 补记：素材引用用途选择

- 素材卡新增真实 AssetReferencePurpose 选择（editing/production，本地化标签）；已引用判断按当前 asset_id/content_hash/purpose，attach/detach 请求使用所选 purpose；切换 purpose 后引用状态按钮动态更新。Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 5m12s，最新部署包 25,609,342 字节，SHA-256 `b4dc121d44f1ab0e305166dbd5309119cc3ece86facee0e879d747576f313f74`。

## 补记：我的项目结果数与清空搜索

- 我的项目搜索/状态/有草稿筛选后显示真实结果数量（{count} 个项目）；projectQuery 非空时显示“清空搜索”重置查询并重渲染；Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 4m23s，最新部署包 25,609,362 字节，SHA-256 `4a507ac1ba30457751d08cdf6b0840080bee93b6fdbe57a310a68f16743911fa`。

## 补记：顶部项目栏保存状态徽标

- 项目工具条在已采用 Revision 旁显示当前真实保存状态：saveState=saving 时“保存中…”，saved 时“草稿已存本机·未采用”，failed 时本地化失败提示，有草稿输入但未保存时“有未保存草稿”；与左侧保存详情一致。Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 4m25s，最新部署包 25,609,445 字节，SHA-256 `b6e3d9fc25f9d1143f231bbb0834392a8245c6b354621bb95af8e638fcccdcc2`。

## 补记：项目私有素材所属项目

- project scope 素材卡在访问范围旁显示真实 owner_project_id 对应的项目名（从当前 Host 项目列表解析；找不到时回退显示真实 owner_project_id，不写死项目名）。Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 5m15s，最新部署包 25,609,324 字节，SHA-256 `a3068b81802f1a66222ea2d3b92cdac54349e274aa8c1ca00f50eab2e060cd5a`。

## 补记：素材库一键清除筛选

- 只要 assetQuery、可用性筛选或访问范围筛选任一非默认，就显示“清除筛选”：一次重置搜索词/available/scope 并重新调用 Host search_asset_library，避免逐项清除。Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 2m39s，最新部署包 25,609,446 字节，SHA-256 `1007c6555d17e9489e78082f84111f4f3da205ac13c069b430fe08dca5c35c4e`。

## 补记：任务/交付一键清除筛选

- 任务状态筛选非“全部”时显示“清除任务筛选”；交付范围或状态筛选非默认时显示“清除交付筛选”，一次恢复默认（任务 all；交付 current project + all status）并重新读取当前项目交付。Node 测试仍为 **63 passed / 0 failed**。
- 桌面壳重建 3m19s，最新部署包 25,609,458 字节，SHA-256 `976d7e572b2857d731f3eb9032dae0fd01c71b17b0929d2d45a0a058b0178dee`。

## 补记：检查问题独立定位按钮

- 检查问题行新增“定位”按钮：通过 selectionForCheckTarget 按稳定 scene/layer target 更新 EditorContext 选区，支持直接定位而不必先执行复查；无法映射到编辑器的目标（如 project/asset）显示本地化提示。新增 Fake DOM 定位测试（layer → object selection），Node 测试合计 **64 passed / 0 failed**。
- 桌面壳重建 3m20s，最新部署包 25,609,522 字节，SHA-256 `466e6ae6f8c210cce49375adbf623db44be3a5ecea0ca7490c86d2564cbd9c09`。

## 补记：Revision 变化后重读检查快照

- 候选采用成功重新读取项目/Revision 后，以及导出确认 export_head_changed 后，自动调用 Host list_checks 重新获取当前 head 的检查通过/过期状态，避免旧 Revision 的检查结论继续显示；无 list_checks 的测试桥接时安全跳过，不覆盖导出下一步错误。Node 测试仍为 **64 passed / 0 failed**。
- 桌面壳重建 4m31s，最新部署包 25,609,581 字节，SHA-256 `629f677b8d1af613ce5603fe3a8a48e501b323c230dcf28442ddd127a5621fdd`。

## 补记：顶部检查入口区分 stale

- 顶栏检查入口在 `checks.stale === true` 时显示本地化“视频检查 · 待复查/Video checks · recheck needed”，不再把旧 Revision 快照数量当作当前有效计数；无 checks 或未 stale 时仍显示动态计数。Node 测试仍为 **64 passed / 0 failed**。
- 桌面壳重建 2m19s，最新部署包 25,609,878 字节，SHA-256 `dc3415ec1d2558cb2fdf469a1cb917a8ff903935110fbd83c5d8ef8b31be0084`。

## 补记：设置页本地恢复副本存储状态

- 设置页新增“本地恢复副本”运行时状态：根据工作台实际 storage 实例显示备用存储可用/不可用，并说明它只在 Host 保存确认前兜底；Node 测试仍为 **64 passed / 0 failed**。
- 桌面壳重建 4m44s，最新部署包 25,610,316 字节，SHA-256 `6122ef8471c44d8d04e7140afe30cf19a661d7e89f3265b4af85d806f611c177`。

## 补记：任务结果 Job 元数据

- 任务结果详情新增 JobResult.job 的真实 plan_hash 前 12 位、cancel_requested（本地化是/否）与 updated_at 本地化时间；扩展 Fake DOM 断言，Node 测试仍为 **64 passed / 0 failed**。
- 桌面壳重建 4m37s，最新部署包 25,610,742 字节，SHA-256 `75f1726bb762e49290e3e83dfc4e181cc2b817e202eaab7d846139b572dde5cf`。

## 补记：检查问题证据哈希列表

- 检查问题详情在证据数量下显示真实 evidence_refs 内容：取前 3 条并截断为 12 位后用逗号连接，便于核对来源证据；扩展 Fake DOM 断言 `Evidence: hash-1`。Node 测试仍为 **64 passed / 0 failed**。
- 桌面壳重建 4m45s，最新部署包 25,610,699 字节，SHA-256 `383c35c7d2bd0c45de03a5cca0f1401c0295762c7f922a7171ff3345af12ee4b`。

## 补记：素材 GetAsset 真实详情

- 素材卡新增“查看素材详情/收起素材详情”，调用 Host get_asset：显示 AssetDetail 的 representations（representation_id/kind/media_type/content_hash 截断）、usages（usage_id/purpose/project_id/revision_id）、relations（relation_id/relation_kind/to_asset_id）；加载/失败有本地化状态。新增桥接与 Fake DOM 素材详情测试，Node 测试合计 **65 passed / 0 failed**。
- 桌面壳重建 5m10s，最新部署包 25,613,125 字节，SHA-256 `bf7496780396c05dbc8507244b575360e6f9cd3c8517a9e4fc6d99f42714b853`。

## 补记：我的项目清除筛选

- 项目状态筛选非 all 或“有草稿”筛选开启时显示“清除筛选”，一次恢复全部状态与有草稿关闭，与搜索框清空互补；Node 测试仍为 **65 passed / 0 failed**。
- 桌面壳重建 5m55s，最新部署包 25,612,998 字节，SHA-256 `3eb4a67c1e5281819f7c87cebf499c099d72634b96cab61497a8d4ef8806c0af`。

## 补记：空白项目添加场景候选

- 左侧场景列表新增“添加场景”按钮：通过 Host preview_change 发送 add_scene 命令（真实 scene id 前缀 scene-、5 秒 fixed RationalTime），生成候选后沿用既有采用/取消流程；使新建空白项目可从 UI 生成首个场景，不写死内容。新增 Fake DOM 测试，Node 测试合计 **66 passed / 0 failed**。
- 桌面壳重建 5m57s，最新部署包 25,613,596 字节，SHA-256 `f07d2c209369365972a4a0139a95f71b86c84114905f777a98c79c82081307e5`。

## 补记：添加首个文本层候选

- 左侧场景列表在存在场景时显示新文本层输入与“添加文本层”：通过 Host preview_change 发送 add_layer，生成真实 TextLayer（用户文本、默认字体/字号/颜色/尺寸/透明度/transform）候选并沿用采用/取消；默认文本只作空输入兜底并本地化。新增 Fake DOM 测试，Node 测试合计 **67 passed / 0 failed**。
- 桌面壳重建 6m16s，最新部署包 25,614,395 字节，SHA-256 `883a608d4cb3c328429757065f5c8d1678acde40742a8ef4aae388b5b2f69f0a`。

## 补记：添加 Rect 图层候选

- 场景区新增“添加矩形层”：通过 Host preview_change 发送 add_layer RectLayer（480×270、rgba(90,120,180)、12px 圆角、opacity 1、默认 transform），沿用候选采用/取消；扩展 Fake DOM add_layer 测试，Node 测试仍为 **67 passed / 0 failed**。
- 桌面壳重建 3m08s，最新部署包 25,614,745 字节，SHA-256 `0e03244ad09ac2e45c5fd40b6779466525c7b4410afbbc7968aebfe62feabfde`。

## 补记：删除选中图层候选

- 动画编辑 Inspector 新增“删除选中图层”：通过 Host preview_change 发送 remove_layer（真实 scene_id/layer_id），生成候选并沿用采用/取消，不直接删除已采用图层；扩展 Fake DOM remove_layer 断言，Node 测试仍为 **67 passed / 0 failed**。
- 桌面壳重建 1m57s，最新部署包 25,614,712 字节，SHA-256 `c0d1851aaabfcc57edf6870e02f0455d380ef40e58650d118bba41a4d89cd9fb`。

## 补记：删除场景候选

- 场景区新增“删除选中场景”：通过 Host preview_change 发送 remove_scene（真实 scene_id），生成候选并沿用采用/取消，不直接删除已采用场景；扩展 Fake DOM remove_scene 断言，Node 测试仍为 **67 passed / 0 failed**。
- 桌面壳重建 2m36s，最新部署包 25,614,877 字节，SHA-256 `744ab75638ce4b4b89f4ca4e284b7e40f41f195e9909806ec93b1d672180a04b`。

## 补记：添加 Image 图层候选

- 项目切换时加载真实 project asset references；当存在可用 attached 引用时场景区显示“添加图像层”，通过 Host preview_change 发送 add_layer ImageLayer（真实 asset_id/content_hash、640×360、opacity 1、默认 transform），无引用时不显示假图层入口；扩展 Fake DOM ImageLayer add_layer 断言，Node 测试仍为 **67 passed / 0 failed**。
- 桌面壳重建 2m24s，最新部署包 25,615,121 字节，SHA-256 `69a2760d59de5410681f0b10839c1c1ebb9dec6aa9f09c75f02411973fb62d12`。

## 补记：项目菜单关闭按钮焦点恢复

- 项目菜单“关闭”按钮点击后移除菜单并把焦点恢复到 project.menu 触发按钮，与 Escape 行为一致，避免焦点丢失；Node 测试仍为 **67 passed / 0 failed**。
- 桌面壳重建 1m49s，最新部署包 25,615,129 字节，SHA-256 `d883df8ba95fa5d92eccc2f8b2243441517f3859064d08fc6b8d69272c85f6cf`。

## 补记：详情展开按钮焦点稳定

- 素材详情、任务结果详情、交付详情展开/收起按钮加入稳定 data-focus-key（materials.detail.* / jobs.detail.* / delivery.detail.*），重渲染后可恢复当前键盘焦点；Node 测试仍为 **67 passed / 0 failed**。
- 桌面壳重建 1m46s，最新部署包 25,615,129 字节，SHA-256 `59b5531d73f0373deb428adeb4d9db6ef95ced72d224bc2dfc0e0ce55067cbc0`。

## 补记：故事板场景卡真实时长

- 故事板场景卡在 scene.id 后显示真实图层数 + Composition 场景固定时长（秒，保留 1 位）；自动/无固定时长显示本地化 —，不写死示例时长。Node 测试仍为 **67 passed / 0 failed**。
- 桌面壳重建 5m04s，最新部署包 25,614,998 字节，SHA-256 `66585693ad74effb2347cd2be3c710174b452e222c740cb9488d2888c289e642`。

## 补记：左侧场景列表真实元数据

- 左侧场景列表项在 scene.id 下显示真实图层数与固定时长（与故事板卡片同源，Auto 显示 —），并保留 aria-pressed 选区联动；Node 测试仍为 **67 passed / 0 failed**。
- 桌面壳重建 6m02s，最新部署包 25,615,108 字节，SHA-256 `ed22b898fbe8d83b5fb502ac3e729e33fa2efb704a0861afc947d787b182f58e`。

## 补记：场景与 transport 焦点稳定

- 为左侧 scene.list.{id}、故事板 storyboard.{id}、transport stage.play/stage.prevScene/stage.nextScene/stage.scrub 添加稳定 focus key；点击后重渲染可恢复键盘焦点。Node 测试仍为 **67 passed / 0 failed**。
- 桌面壳重建 5m20s，最新部署包 25,615,102 字节，SHA-256 `5fde3e580d8b8a0a505190cce492f6efa6510f1c65610a4cc1687bf2701e4569`。
- 桌面壳重建 5m21s，最新部署包 25,603,313 字节，SHA-256 `a8d992e0bc4c999e0bd425cfdd6f5e43819e55dfa341affc4fe0494b40561a4b`。
- 桌面壳重建 3m25s，最新部署包 25,601,523 字节，SHA-256 `76435e3ddea01d8afdbf004a1cc056831149455e7bd81f05c12d84fd1f7e64b1`。
- 桌面壳重建 5m23s，最新部署包 25,601,659 字节，SHA-256 `accd72a0561c155437190c6dcfb01fc159df796599e6d0ddb9e6b6f52f9c94fc`。

## 补记：前端分层重构（format + filter-bar）
- 将 RationalTime 秒数、Transform 摘要、内容哈希截断抽到纯模块 apps/workbench/src/format.mjs，app.mjs 不再重复实现。
- 新增可复用 apps/workbench/src/components/filter-bar.mjs，项目/任务/交付/素材筛选共用；只生成 DOM，由调用方拥有筛选状态。
- 新增 docs/architecture/workbench-ui-layers.md 记录 Host contract → bridge/adapter → session state → pure helpers → reusable components → DOM 的分层与候选闭环。
- 新增 format-components 测试，Node 测试合计 69 passed / 0 failed。
- 桌面壳重建 5m15s，最新部署包 25,615,952 字节，SHA-256 68f2855d0c496a24e98f048c406d31eb30b47eada97f320f92da8c59bc50129d。

## 补记：设置页 view 模块化
- 设置页从 app.mjs 抽为 pages/settings-page.mjs；仅生成 DOM，workspace/actor/storage/locale 与 onLocaleChange 依赖由工作台注入；Node 测试仍为 69 passed / 0 failed。
- 桌面壳重建 5m15s，最新部署包 25,616,423 字节，SHA-256 61293123147f2baec09a0bf086c30f7881fb37ca8fbfb7bea4e475ea6f5ddfd7。

## 补记：首页/新建项目表单模块化与旧代码删除
- 首页与新建项目表单分别抽为 pages/home-page.mjs 与 components/new-project-form.mjs；app.mjs 删除旧 appendNewProjectForm，i18n 删除未使用的 stage.ready/stage.ratio；新增两个模块测试，Node 测试合计 71 passed / 0 failed。
- 桌面壳重建 5m16s，最新部署包 25,617,848 字节，SHA-256 f50fb20c8c718278e91c6422d2ef84b89678e86ff1d8b818dc670208375d1657。

## 补记：我的项目 view 模块化
- 我的项目从 app.mjs 抽为 pages/projects-page.mjs；页面仅接收项目摘要、筛选值与操作回调，搜索/新建/改名/复制/状态切换/备份等仍经工作台调用 Host；删除旧内联渲染代码；新增项目 view 单测，Node 测试合计 72 passed / 0 failed。
- 桌面壳重建 6m00s，最新部署包 25,618,634 字节，SHA-256 b055d246bf1ce9eaae88e4242edf9837017242bc11ee7dd28dae42c2d0683936。

## 补记：交付 view 模块化
- 交付历史从 app.mjs 抽为 pages/delivery-page.mjs；只接收真实 AcceptanceReport、范围/状态筛选与详情渲染回调，人工验收写入仍由工作台调用 Host；删除旧内联渲染代码；新增交付 view 单测，Node 测试合计 73 passed / 0 failed。
- 桌面壳重建 5m37s，最新部署包 25,619,630 字节，SHA-256 765078880015a4595ece97b917fed94d3325deab87247897709e75548c2394fb。

## 补记：任务 view 模块化
- 任务中心从 app.mjs 抽为 pages/jobs-page.mjs；只接收真实 ProjectJob/JobResult 状态与取消/详情回调，取消与结果读取仍由工作台调用 Host；删除旧内联渲染代码；新增任务 view 单测，Node 测试合计 74 passed / 0 failed。
- 桌面壳重建 6m21s，最新部署包 25,621,192 字节，SHA-256 ab42560e9caa263a8789d0dfbdbbc39c889e006b90bdd7f34f0dc2572687079a。

## 补记：素材 view 与 asset-card 组件模块化
- 素材库从 app.mjs 抽为 pages/materials-page.mjs，素材卡抽为 components/asset-card.mjs；只接收真实 AssetLibraryEntry、project references、筛选值与回调，搜索/attach-detach/GetAsset 详情仍由工作台调用 Host；删除旧内联渲染代码；新增素材 view 单测，Node 测试合计 75 passed / 0 failed。
- 桌面壳重建 6m38s，最新部署包 25,622,048 字节，SHA-256 92ab6c082e6aeecda6d4e5798f81e4f450b74b4bc5f062471e5713daf3ddbb6e。

## 补记：验收详情与人工复核组件模块化
- 验收报告详情与人工复核控件从 app.mjs 抽为 components/delivery-detail.mjs；reviewState/notes 与写入回调由工作台注入，view 不直接调用 Host；删除旧 appendDeliveryDetail 函数体；Node 测试仍为 75 passed / 0 failed。
- 桌面壳重建 5m41s，最新部署包 25,622,770 字节，SHA-256 b8de401c2938334a074638d47d4c249f0581d6657cc9b84b02b2c4e39cb9dbdc。

## 补记：项目菜单组件模块化
- 项目菜单从 app.mjs 抽为 components/project-menu.mjs；命名版本、交付摘要、备份 JSON 与关闭按钮均由组件渲染，版本/备份/交付 Host 状态与动作仍由工作台回调注入；删除旧内联菜单代码；新增项目菜单组件单测，Node 测试合计 76 passed / 0 failed。
- 桌面壳重建 6m23s，最新部署包 25,623,434 字节，SHA-256 3dcc55059d725a2a9a0f8b03ef76a45c704462fd4bac84069f5fee527a7b7888。

## 补记：故事板/时间轴组件模块化
- 故事板与时间轴从 app.mjs 抽为 components/storyboard.mjs 与 components/timeline.mjs；组件只消费真实 scenes/layers/selection，场景/图层选择通过 onSelectScene/onSelectLayer 回调交回工作台；删除旧内联 DOM 构建；新增组件单测，Node 测试合计 77 passed / 0 failed。
- 桌面壳重建 6m53s，最新部署包 25,624,908 字节，SHA-256 535c3fd74aa7443ea4d8a37f4cb963512a4e79c5eab8ab973dcf0d7abb3da01a。

## 补记：stage 预览组件模块化
- 预览工具条与 canvas 从 app.mjs 抽为 components/stage-canvas.mjs；真实 Text/Rect/Image 属性生成 DOM 样式，图层选择通过 onSelectLayer 回调；删除旧内联 canvas 构建；新增 stage 组件单测，Node 测试合计 78 passed / 0 failed。
- 桌面壳重建 4m59s，最新部署包 25,625,795 字节，SHA-256 8324431d6c37464bccf44c0160cd214053d3880f27b33c54caaae6e68751df68。

## 补记：transport 组件模块化
- 播放/上一/下一/scrub/timecode 从 app.mjs 抽为 components/transport.mjs；组件只更新本地 timecode 文本并转发播放/寻址回调，真实计时器与 playhead 归工作台；删除旧内联代码；新增 transport 单测，Node 测试合计 79 passed / 0 failed。
- 桌面壳重建 5m47s，最新部署包 25,626,595 字节，SHA-256 8e93f5223266f2cf36ebb7086855c30a4db1e2738061ed374c1cb48fe429bf8c。

## 补记：Brief/Timeline Inspector 组件模块化
- Brief 只读面板与 Timeline 只读面板从 app.mjs 抽为 components/brief-inspector.mjs、components/timeline-inspector.mjs；由真实 Project goal 与 Composition primary track/placement/tracks 生成；删除旧内联代码；新增组件单测，Node 测试合计 80 passed / 0 failed。
- 桌面壳重建 4m13s，最新部署包 25,628,477 字节，SHA-256 2222e37d3f184860f56defcdb84aa2df8d572881e6c24efc2c71dd808ed97a5a。

## 补记：Animation Inspector 组件模块化
- 动画 Inspector 从 app.mjs 抽为 components/animation-inspector.mjs；受控 opacity/transform 候选值与 preview/remove_layer 回调注入，组件不直接调用 Host；删除旧内联代码；新增组件单测，Node 测试合计 81 passed / 0 failed。
- 桌面壳重建 5m19s，最新部署包 25,630,231 字节，SHA-256 5ec1b392156b3c05adeedc9e526122f75be8c82d6e857254e655246227424f33。

## 补记：Scene Duration/Text Inspector 组件模块化
- 场景时长与文本改写 Inspector 从 app.mjs 抽为 components/scene-duration-inspector.mjs、components/text-inspector.mjs；受控输入、差异与 preview/selection 回调注入，真实候选状态归工作台；删除旧内联代码；新增组件单测，Node 测试合计 82 passed / 0 failed。
- 桌面壳重建 5m16s，最新部署包 25,631,659 字节，SHA-256 96bef4ad93d640a108580f5f146a922b2b0144225ea5d214450d2c457e93581f。

## 补记：候选命令面板组件模块化
- 高级候选命令 JSON、preview/采用/取消与候选状态从 app.mjs 抽为 components/candidate-panel.mjs；组件只渲染并转发命令编辑/preview/adopt/cancel 意图，Host 调用仍归工作台；删除旧内联代码；新增组件单测，Node 测试合计 83 passed / 0 failed。
- 桌面壳重建 5m31s，最新部署包 25,631,814 字节，SHA-256 e6feb004726a3a3f8b5d23a4c9ee064c197f05d46603c25f2c8b0128ef961870。

## 补记：视频检查面板组件模块化
- 视频检查面板从 app.mjs 抽为 components/checks-inspector.mjs；真实 CheckSnapshot/issues/evidence 注入，refresh/locate/revalidate 通过回调交回工作台；删除旧内联代码与 app 不再使用的 targetIdentity 导入；新增组件单测，Node 测试合计 84 passed / 0 failed。
- 桌面壳重建 5m24s，最新部署包 25,632,667 字节，SHA-256 77ad5d1983f34612a579fe3f85ec5d193f8b70a512aeb42b2582307152fcfb60。

## 补记：导出/助手边界面板模块化
- 导出预检面板与助手边界抽屉从 app.mjs 抽为 components/export-panel.mjs、components/assistant-drawer.mjs；prepare/continue/reviewDrafts 及 manual/close 通过回调交回工作台，模型未接入边界保持明确；删除旧内联代码；新增组件单测，Node 测试合计 85 passed / 0 failed。
- 桌面壳重建 5m45s，最新部署包 25,633,326 字节，SHA-256 48f1f421ffcfed587d2b5f3582a032e7d3a42bd79b3c54bffc24cb1e8f44b48d。

## 补记：工作台左栏组件模块化
- 草稿/恢复提示/场景列表/场景与图层创建入口从 app.mjs 抽为 components/workbench-left-pane.mjs；草稿输入仍写入短期恢复副本并更新候选，场景选择与 preview_change 通过回调交回工作台；删除旧内联代码；新增左栏组件单测，Node 测试合计 86 passed / 0 failed。
- 桌面壳重建 4m05s，最新部署包 25,634,559 字节，SHA-256 999b8561ff82a296e6341571ca4b744efff6f8264fd42ecfb8bc4f803d7a543e。

## 补记：工作台项目头组件模块化
- 项目选择、菜单触发、Revision/保存徽标、四视图 tabs、检查与助手入口从 app.mjs 抽为 components/workbench-project-bar.mjs；导航与动作通过回调交回工作台，选中项目仍走真实 switchProject；删除旧内联构建；新增组件单测，Node 测试合计 87 passed / 0 failed。
- 桌面壳重建 1m50s，最新部署包 25,634,817 字节，SHA-256 39db5769e22d76e35f3f766a74aee0bd147c62a28a8aacc8d33e90a77ec81dce。

## 补记：共享 app shell 组件模块化
- 品牌 header/语言选择与 rail 导航从 app.mjs 抽为 components/app-shell.mjs；locale/activePage 注入，导航/语言通过回调交回工作台；删除旧内联外壳与废弃 rail.notImplemented i18n；新增组件单测，Node 测试合计 88 passed / 0 failed。
- 桌面壳重建 6m00s，最新部署包 25,635,649 字节，SHA-256 a262fca08690be462d7935de75bd1ca7c26fa1d43faecbe609ed606cca981ed7。

## 补记：共享 DOM element 工厂去重
- 新增 apps/workbench/src/dom.mjs 共享 element(document, tag, text) 工厂，app 与全部 components/pages 改为统一依赖；删除 27 份重复本地实现（源码内本地 helper 计数 0）；Node 测试仍为 88 passed / 0 failed。
- 桌面壳重建 3m08s，最新部署包 25,634,996 字节，SHA-256 fe8f8b71ff63f91c3a7572b20dac70e159e4ef0ebbd19f270e6b2b3616035e02。

## 补记：架构漂移守卫与未使用导入清理
- 新增 tests/architecture-boundaries.test.mjs：断言 components/pages 无 Host bridge/Tauri invoke 直连，DOM element 工厂只在共享 dom.mjs 定义；同步清理 app.mjs 未使用的 transformSummary/createFilterBar 导入；Node 测试合计 90 passed / 0 failed。
- 桌面壳重建 6m08s，最新部署包 25,635,411 字节，SHA-256 45550232e364be2a2591bd1fd0f1dd5b8aabe631f244d1fb745b6ea0a00f991d。

## 补记：Inspector 默认值同步纯模块
- 从 app.mjs render 中抽出 inspector-defaults.mjs，集中同步选中对象的 opacity/transform/duration/text 候选默认值；相同对象保留已编辑候选值，选中对象变化才重新初始化；删除分散逻辑；新增 pure module 单测，Node 测试合计 91 passed / 0 failed。
- 桌面壳重建 6m00s，最新部署包 25,636,849 字节，SHA-256 1c4e65d40acb4ba2b67a73180eab132814e035c61bb41224d4c639c2826a5361。

## 补记：Host preview_change 请求构造纯模块
- 从 app.mjs 抽出 preview-requests.mjs：add_scene/add_layer(Text/Rect/Image)/remove_layer/remove_scene/set_layer_text/set_scene_duration/set_layer_opacity/set_layer_transform/高级 commands 的请求构造与输入校验；UI 意图映射为真实 Command，不调用 Host；删除内联负载；新增 builders 校验单测，Node 测试合计 93 passed / 0 failed。
- 桌面壳重建 5m40s，最新部署包 25,638,262 字节，SHA-256 e213b32c01fe3b45f460dd8a69ece10a7df3ffc1fa00a7c07000c0b5f108afc5。

## 补记：playback action/state 功能切片与旧代码清理
- 新增 playback-controller.mjs，拥有 timer/isPlaying/refs；playhead 读/写与 render/copy 通过依赖注入，切换项目用 reset、销毁用 destroy；删除 app.mjs 旧 isPlaying/playbackTimer/playbackRefs 与 stopPlayback/togglePlayback；新增 fake timer 单测（tick/timecode/scrub/end-stop/restart/reset），Node 测试合计 94 passed / 0 failed。
- 清理无用 i18n 中英文键 app.subtitle、candidates.title、export.failed、export.confirmFailed、export.cancel；删除未使用的 shortHash helper 与对应断言。
- 桌面壳重建 5m07s，最新部署包 25,639,469 字节，SHA-256 bc5d786cd5f3f6828cc29e06408f094d3c6045b64ecf3da051ab241c69721453。

## 补记：素材详情 action/state 功能切片
- 新增 asset-detail-controller.mjs：拥有 id/data/state、toggle 展开/收起、reset；通过注入 bridge.getAsset 加载，切换/关闭后忽略迟到响应；删除 app.mjs 中 assetDetailId/assetDetail/assetDetailState 与 toggleAssetDetail；新增延迟响应测试，Node 测试合计 95 passed / 0 failed。
- 桌面壳重建 5m31s，最新部署包 25,640,136 字节，SHA-256 184d43faa2565c3626f93983cb5d1982b00408645c5d8b6b3a1918c176da4a51。

## 补记：交付人工复核 action/state 功能切片
- 新增 delivery-review-controller.mjs：拥有 notes/state/acceptanceId，review 调用 recordAcceptanceReview 并按 scope 注入 loader 刷新，失败标 failed，reset 清空；删除 app.mjs 旧状态与 reviewDelivery；新增单测验证备注 trimming、accept/reject、scope reload 与 failure，Node 测试合计 96 passed / 0 failed。
- 桌面壳重建 5m47s，最新部署包 25,640,862 字节，SHA-256 7b212e7e6da0367a6397a62ee02b2891e5ddf908815bd233a0016ed2ce0ed0d7。

## 补记：任务中心 action/state 功能切片
- 新增 jobs-controller.mjs：拥有 jobs/state/filter/cancel/detail 状态，load/cancel/toggleDetail 通过注入 bridge/context/isCurrentResponse 调用 Host，reset 清理；删除 app.mjs 旧状态与旧函数；公开 loadJobs/cancelJobAction/toggleJobDetail API 变为 controller 薄包装；新增 controller 单测，Node 测试合计 97 passed / 0 failed。
- 桌面壳重建 6m32s，最新部署包 25,642,648 字节，SHA-256 629d92fc2a663cb4d359c123ea3e44e80d68fade739d2be2317b37025003930f。

## 补记：素材库/项目引用 action/state 功能切片
- 新增 assets-controller.mjs：拥有素材库查询/筛选/purpose/projectAssets/action 状态，搜索、加载引用、attach/detach 通过注入 bridge/context/requestNonce 调用 Host，reset 清理；删除 app.mjs 旧状态与旧函数，公开 API 变薄包装；新增 controller 单测，Node 测试合计 98 passed / 0 failed。
- 桌面壳重建 6m09s，最新部署包 25,644,500 字节，SHA-256 2aa7f15b10b743c425fc4b63e43150374b42749dfc91522b40f24ac2a530f4c8。

## 补记：交付历史 action/state 功能切片
- 新增 deliveries-controller.mjs：拥有当前/全部报告、scope/filter、详情展开 id；loadCurrent/loadAll 经注入 bridge/context/isCurrentResponse 读取 Host，toggleScope/clearFilters/toggleDetails/reset 保持一致行为；删除 app.mjs 旧状态与 loadDeliveries/loadAllDeliveries，公开 API 变薄包装；新增单测验证 scope/详情/过滤/重置，Node 测试合计 99 passed / 0 failed。
- 桌面壳重建 6m05s，最新部署包 25,647,147 字节，SHA-256 046fc7cead41f96c2bc3097b41f48b172f387d95cd1a7daa5b24b4810383ea13。

## 补记：项目菜单/命名版本/备份 action/state 功能切片
- 新增 project-menu-controller.mjs：拥有 menuOpen/versions/versionLabel/versionActionState/backupJson/backupState；命名版本、恢复副本、备份创建/恢复与菜单切换通过注入 bridge/reloadProjects/reloadDeliveries 完成，reset 清理；删除 app.mjs 旧状态与旧函数，公开 API 变薄包装；新增单测验证版本/备份/菜单切换/reset，Node 测试合计 100 passed / 0 failed。
- 桌面壳重建 4m43s，最新部署包 25,648,649 字节，SHA-256 4a494ba33dc691aa9bcd882424df83df828355ccb8c82fcda68e9de1b696aa8e。

## 补记：项目操作 action/state 功能切片
- 新增 project-operations-controller.mjs：拥有列表搜索/状态/草稿筛选、新项目输入、内联改名状态与操作结果状态；create/rename/fork/set_state 经注入 bridge 调用 Host，onCreated/reloadProjects 由工作台提供；删除 app.mjs 旧状态与旧函数，公开 API 变薄包装；新增 controller 单测，Node 测试合计 101 passed / 0 failed。
- 桌面壳重建 5m50s，最新部署包 25,649,744 字节，SHA-256 b15ea8c20abc8d7c514ff4b234abc063795805c8009682a50ecffa736e5ed5d9。

## 补记：候选编辑 action/state 功能切片
- 新增 candidate-controller.mjs：拥有 commandsJson/preview/previewKind/state、text/replacement、duration、opacity、transform 与默认值同步；全部 preview_*、replaceInspectorSelection、adoptCandidate、dismissCandidate 通过注入 bridge/context/reloadProjects/afterAdopt 完成；删除 app.mjs 13 个候选状态与 14 个旧函数，公开 API 保持薄包装；新增两则 controller 单测，Node 测试合计 103 passed / 0 failed。
- 桌面壳重建 5m00s，最新部署包 25,651,995 字节，SHA-256 f5bc1521680c6dee983293761e00ec6ac429b02c1f0dd7ad1b670551ca454b25。

## 补记：草稿保存/恢复 action/state 功能切片
- 新增 drafts-controller.mjs：拥有 drafts/text/saveState/recoveredNotice/draftStale；load 回填 Host 或本机恢复副本并标记旧 base，input 写入短期恢复副本，save 按 expectedSeq/baseRevisionId/requestKey 保存成功后清理，失败保留输入与副本，discardRecovery/reset 保持一致；删除 app.mjs 旧状态与旧函数，公开 API 变薄包装；新增两则 controller 单测，Node 测试合计 105 passed / 0 failed。
- 桌面壳重建 5m27s，最新部署包 25,653,824 字节，SHA-256 fcb2621742ec702e9c34d9fb6d30609c483349deb8a918cbed8e450ec8aebdd9。

## 补记：检查/导出/反馈 action/state 功能切片与旧 helper 清理
- 新增 checks-controller.mjs（checks/checkDetail、load/revalidate/reset，revalidate 选区与 stale 隔离）、export-controller.mjs（prepared/bound、prepare/confirm、export_head_changed reload）、interaction-feedback.mjs（共享瞬态 message）；删除 app.mjs 对应旧状态与 loadChecks/revalidateIssue/prepareExport/confirmExport；新增两则 controller 单测，Node 测试合计 107 passed / 0 failed。
- 清理未引用导出 beginRequest，并移除 normalizeProject/isSupportedLocale/invokeHost 的多余 export（仍为模块内部 helper）；再次 i18n 扫描后剩余未静态引用的 key 均为动态模板 key，无额外可删项。
- 桌面壳重建 4m52s，最新部署包 25,655,813 字节，SHA-256 94005916ae7e27c72253a6654f357d0c5b5be93958251bb9bc1453c0034be42d。

## 补记：工作台 UI 开关与 Revision 状态功能切片
- 新增 workspace-ui-controller.mjs（activePage/assistantOpen/newLayerText、toggleAssistant/resetForProjectSwitch）与 revision-controller.mjs（revision、loadRevision、reset）；删除 app.mjs 旧状态与 loadRevision，公开 API 保持薄包装；新增两则 controller 单测，Node 测试合计 109 passed / 0 failed。
- 再次 i18n/未使用导出扫描：i18n 未静态引用项均为动态模板 key，没有确定可删残余；未发现新的未使用导出。
- 桌面壳重建 4m16s，最新部署包 25,657,183 字节，SHA-256 76f712b5e4a363188b47e42c28d9935529f87ce344223f566ac03a784c517e21。

## 第 3 项能力核验（2026-12-20）
- 媒体：HostRequest 无媒体字节读取/解码/流式预览合同；GetAsset 仅返回元数据/representations/usages/relations，GetJobResult 的 ArtifactView 只有本地 path，Tauri CSP img-src 仅 'self' data: blob: 且未启用 asset protocol。真实图片/视频读取与渲染需要先定义安全受控的媒体字节/临时 URL 合同与授权范围，本轮未擅自扩大权限或伪造渲染。
- AI：contracts 中无模型/推理服务合同，桌面 bridge 无 AI 方法；助手继续明确模型未接入，只提供手工预演入口，本轮不伪造推理结果。
- 真实 GUI 验收：已按要求读取 computer-use 能力并尝试定位运行中的 Autov；CUA listApps 能发现 autov-desktop，但 getApp 审批超时（APP_ACCESS_TIMED_OUT），未获准访问窗口。按工具规则停止重试，真实 GUI 操作/截图/读屏验收仍未完成，需要用户批准 CUA 访问或人工反馈。

## 补记：工作区 projects/status 投影功能切片
- 新增 workspace-projects-controller.mjs：拥有 projects/status，load 首次加载并处理 hostMissing/loadFailed，reloadProjects 按上下文刷新 projects 并更新 revisionId/revisionNumber；context/generation 读写与 isCurrentResponse/loadProjects/validateBridge 均由工作台注入；删除 app.mjs 旧 projects/status 与 load/reloadProjects，公开 API 保持薄包装；新增 controller 单测，Node 测试合计 110 passed / 0 failed。
- 桌面壳重建 5m54s，最新部署包 25,658,012 字节，SHA-256 b153cca8c8e016ad428649eb12eeced7b92bd0dc80b18a4fa5e3df8891a1a5e9。

## 补记：未使用导入清理
- 清理 app.mjs 中迁移到 candidate-controller 后残留的 11 个未使用 request-* 导入；全量扫描 workbench 源文件的未使用本地 import 无残余；Node 测试仍为 110 passed / 0 failed。
- 桌面壳重建 6m15s，最新部署包 25,658,187 字节，SHA-256 a034b305b1a8e23dfc65b187bfce4df97a5909cb4f65e2b8710fb9b25501c1ea。

## 补记：检查覆盖元数据 UI 与局部闭环
- 检查面板新增真实 CheckSnapshot 的规则集版本、输入摘要、complete、逐 scope coverage/reason/issue_count 与 draft_counts 展示；补充 coverage/scope 中英文 i18n；扩展组件测试，Node 测试仍为 110 passed / 0 failed。
- 说明：Host 当前没有 analysis 记录/模型合同，analysis scope 显示真实的 NotApplicable（原因来自 Host）而不是伪造已执行。
- 桌面壳重建 6m19s，最新部署包 25,658,530 字节，SHA-256 067a52234a7715d488c989a4c77c63b8a9356a63a865b1441684ae88e0560098。

## 补记：导出预检真实元数据 UI
- 导出面板新增 PreparedExport 的 revision 号、场景数、时长、empty 警告展示；确认导出后展示 ExportBinding 已忽略草稿数量；新增中英文 export.summary/export.empty/export.boundMeta；扩展组件测试，Node 测试仍为 110 passed / 0 failed。
- GUI 通道核验：本轮按技能解析 Orca CLI，环境变量 ORCA_CLI_COMMAND/ORCA_DEV_REPO_ROOT/ORCA_TERMINAL_HANDLE 均未设置且 PATH 无 orca 可执行文件；按技能规则未改用其他可执行文件，真实 GUI 验收仍阻塞。
- 桌面壳重建 5m28s，最新部署包 25,659,016 字节，SHA-256 d0256b3b8800c290dac7cc4f2541461292dc49ffc61483b50c3ff03c08ec19e6。

## 补记：交付验收详情真实依据 UI
- delivery-detail 新增真实 RequiredOutput 逐项状态/产物数、losses、warnings、evidence_refs、ReviewRecord 决策/actor/复核时间/备注展示与中英文文案；新增组件测试，Node 测试合计 111 passed / 0 failed。
- 桌面壳重建 5m32s，最新部署包 25,659,657 字节，SHA-256 683006438ee5096274ce75b513be2a522469d6d7c77e3380af281c52529c36ae。

## 补记：受控媒体只读协议与本地 AI Provider 合同（用户批准范围）
- 媒体：新增 Tauri media_protocol.rs 仅提供 <workspace>/.autov/blobs/<64位小写hash> 只读 GET/HEAD，canonical 根前缀校验，文件魔数白名单 PNG/JPEG/GIF/WebP/MP4/WebM（拒绝 SVG/HTML），图片≤16MiB、视频≤512MiB、单块≤8MiB，支持单 Range/206/416；CSP img-src/media-src 仅新增 autov-media: 与 http://autov-media.localhost。工作台新增 content-hash URL 转换与 media-preview 组件，接入资产详情 representations 与任务产物 artifacts。桌面 Rust media_protocol 2 passed；真实 GUI 解码/播放未实测。
- AI：新增 local-ai-provider.mjs（loopback HTTP only，POST <baseUrl>/chat/completions，stream:false，超时/错误/空响应显式错误）与 ai-settings-controller.mjs（默认关闭，仅保存 enabled/baseUrl/model，非密钥；无内置远程/密钥/自动调用/模型下载）；设置页展示本地端点配置与状态，CSP connect-src 仅新增 127.0.0.1 与 localhost HTTP。用真实本地 Node HTTP 服务器验证请求契约；未提供可用本地模型，因此真实模型推理/质量/延迟证据仍为 not_run，不宣称接入完成。
- 契约/架构：新增 docs/adr/V09-ADR10.md 与 openspec/changes/build-base-v092/specs/local-media-adapters/spec.md；Node 测试 115 passed / 0 failed；桌面 Rust 单测 2 passed；部署包与哈希见二进制发布报告补记。

## 补记：本地 AI 助手建议闭环
- 新增 assistant-controller.mjs：显式点击生成才调用已配置 Provider，结果先建议、再次显式采用才写入候选文本；迟到响应 token 隔离；空源、超时、网络、HTTP、无效响应错误映射；项目切换 reset；不直接写 Revision；新增 3 则单测，Node 测试合计 118 passed / 0 failed。
- 设置页仍默认关闭；无内置远程/密钥/自动调用/模型下载。未提供真实本地模型，本轮仅验证调用/建议/采用契约，真实模型输出质量/延迟仍为 not_run。
- 桌面壳重建 5m59s，最新部署包 25,689,768 字节，SHA-256 662c73e4908ef937a36cf01ed693cdec44622893b4495dc60e5c3e2756273e53。

## 补记：R4 Phase 1 草稿自动保存与 flush
- drafts-controller 增加 350ms 防抖自动保存；输入即标记 saving，回执成功才 saved；同一时间仅一个保存请求，in-flight 期间输入变化会使旧回执失效并继续保存最新文本；成功后保留编辑区文本但清恢复副本；失败保留输入/恢复副本并显示失败。
- 切镜头/上下镜头、页面导航、切项目、pagehide/beforeunload 会 flush；切项目保存失败时阻止切换并显示 drafts.saveFailedSwitch；成功后才切换项目。
- 新增 3 则草稿/集成测试（防抖合并、in-flight 过期回执、切项目失败阻断与重试成功），Node 测试合计 121 passed / 0 failed。
- 桌面壳重建 5m56s，最新部署包 25,690,900 字节，SHA-256 ad79cc88957331675233c67d589c1ef210225be4671001b2e751f4ef2390677b。

## 补记：R4 Phase 1 右侧唯一 Inspector 与互斥工具抽屉
- 右栏不再堆叠候选/检查/导出：brief 只显示视频设置；storyboard 显示文本 Inspector 或场景时长，未选中显示选目标提示；animation 显示对象属性或场景设置；timeline 只显示轨道属性。
- 新增 component tool-drawer.mjs，检查/导出/候选由 project bar 顶部入口打开；同时仅一个工具抽屉；打开工具时关闭助手，打开助手时关闭工具；toolPanel 随项目切换重置；检查保留定位/复查/刷新；导出查看草稿后关闭抽屉并聚焦草稿输入。
- 更新 app 测试为显式打开工具抽屉验证；workspace-ui 测试覆盖 toolPanel 单开/关闭/重置；Node 测试 121 passed / 0 failed。
- 桌面壳重建 5m39s，最新部署包 25,692,284 字节，SHA-256 f5c843886de9149f40130795ede49484ed85326889113c4f910d7c070050081d。

## 补记：R4 Phase 1 重启恢复编辑位置与上次项目
- 新增 workspace-session.mjs：localStorage key 按 workspace+actor 隔离；仅存 lastProjectId 与 per-project sanitized {view, selection 稳定 ID, playheadMs}，不存 revision/草稿/领域事实；对损坏 JSON、非法 view、非法或不完整 selection、原型污染 id 做防护。
- 工作台在 changeView/select/场景/图层/播放头/切换项目/离页时记住位置；加载后自动恢复 lastProjectId 对应项目的 view/selection/playhead；切换项目恢复各自位置，重启后恢复上次项目与位置；未加载草稿不影响；对象失效后回所属镜头提示仍待补。
- 新增 workspace-session 2 则单测与应用级重启/跨项目恢复测试；Node 测试合计 124 passed / 0 failed。
- 桌面壳重建 6m01s，最新部署包 25,694,708 字节，SHA-256 cb081db06e4c9923e909660f5f77246f7669c7337a8ff66e27910e637544e3c7。

## 补记：R4 Phase 1 对象失效回退与提示
- 新增 selection-recovery.mjs 纯 helper：稳定 selection 在最新 Composition 中失效时 object 回到所属 scene（scene 不存在则首个可用 scene，空 Composition 则 none），clip 回 none；不复用列表序号；返回 changed/noticeKey。
- revision-controller 加载成功后回调 onRevisionLoaded，工作台校验当前选区、同步回退位置记忆并显示 editor.targetMissing；切视图/用户 select 清瞬态提示；新增 pure 3 则 + 应用级 1 则测试，Node 测试合计 128 passed / 0 failed。
- 桌面壳重建 6m21s，最新部署包 25,696,208 字节，SHA-256 f9dee59a75db2cfb0764ecb07a0a6c08b7509f22ac6c993a826bc100fec063fd。

## 补记：R4 Phase 1 失败风险差异化与首页上次编辑
- drafts-controller 新增 saveErrorKey：draft_conflict/idempotency_conflict → drafts.errorConflict；io/database 或 full/disk/space/locked/busy/存储/磁盘 → drafts.errorStorage；project_busy/project_read_only → drafts.errorBusy；其他 → drafts.errorGeneric。所有失败保留当前输入与恢复副本，不覆盖 Host 草稿；左栏在通用失败提示后追加具体风险/下一步；输入重试时清除错误。新增 1 则冲突/存储分类测试。
- 首页项目卡片根据 workspace session lastProjectId 显示 home.lastEdited 标记；样式 .last-edited-badge；扩展格式组件测试；Node 测试 129 passed / 0 failed。
- 桌面壳重建 6m14s，最新部署包 25,696,697 字节，SHA-256 7c653bf3e017bc15e36c706a422f337022d6a797e842a34a9096275a62b18340。

## 补记：R4 Phase 2 脚本分镜真实数据深度
- storyboard 分镜卡新增首个 text 图层口播摘要（>80 字截断）、无口播提示、文本/图片/矩形图层数与动画数量；新增 check-issue-index.mjs 仅把已采用 issues 中 target.scene_id 匹配该 scene 的 scene/layer 问题计数，忽略 draft_issues/项目级 issue，按 error>warning>info 取 worstSeverity，渲染 scene-issue-badge。
- 新增 check-issue-index 纯测试与 storyboard 结构测试，Node 测试合计 131 passed / 0 failed。创作方案可编辑核对结果：VideoGoalSpec 仅 title/description/target_fps/target_width/target_height，无更新 Goal 的 Command，R4 的受众/风格/目标时长/旁白/字幕字段不存在；需核心 ADR/规格变更，不能在前端伪造。
- 桌面壳重建 6m16s，最新部署包 25,697,908 字节，SHA-256 58d2c569d53f7286d26ad2766e518f68dacb66c06a29e0349cb788d8bacf7715。

## 补记：R4 Phase 2 时间轴真实多轨投影
- 新增 timeline-model.mjs：按 Composition.primary_scene_track 的 sequential ordered_refs + Gap constraints 或 free explicit_placements 计算 visual clips 的 stable ID/start/duration 秒；按 tracks z_order 投影 overlay/audio/caption 的真实 items、source label、start/duration；不构造未返回的轨道内容。
- timeline.mjs 重写为只读多轨视图：视觉镜头 clip 可点击选 scene（onSelectScene），当前 scene 高亮；其余真实 track clips 只按 current clip selection 高亮；缺失 audio/caption 轨显示 unbound 提示与待补来源；旧“把当前场景 layers 当 visual/audio/caption 三轨”的伪投影已删除。
- 新增 timeline-model 2 则测试 + timeline 结构断言；Node 测试合计 133 passed / 0 failed。时间轴片段/轨道编辑仍需 Host Resolved Timeline 合同能力，未伪造。
- 桌面壳重建 6m04s，最新部署包 25,702,303 字节，SHA-256 50fe484f40ea2dbaaffcdc45f4a0c8d6a08d03e99cdb389235682dd389a401e0。

## 补记：R4 Phase 2 脚本分镜脚本行与动画入口
- storyboard.mjs 新增 script-list：每个真实 text 图层一行，显示场景+文本摘要（>60 截断），按 selection（object sceneId/objectId）显示 aria-pressed；点击调用 onSelectTextLayer(sceneId, layerId)。新增 storyboard-actions 按场景 openAnimation(sceneId)。
- app 接线：onSelectTextLayer 先 flush 草稿、清提示、selectContext object、rememberCurrentPosition、render；onOpenAnimation 选中 scene、switchViewContext animation、rememberCurrentPosition、render。未写 Revision。
- 扩展 storyboard 组件测试（脚本行选中态与两回调），Node 测试 133 passed / 0 failed。
- 桌面壳重建 5m39s，最新部署包 25,702,894 字节，SHA-256 dcbf6e9996f67c9c7de6f0a1b6c825e0378b48652c66976eb55bbbad14074d7f。

## 补记：R4 Phase 2 动画/轨道 Inspector 读取真实数据
- animation-inspector 新增当前 scene.animations 按 target_id 匹配 selectedLayer 的动画列表：property、关键帧数量、每个 keyframe time 秒与 value；无动画显示“该图层尚无动画”；未新增动画写操作。
- timeline-inspector 在每个 track 计数下逐个显示真实 track items：稳定 id、scene/asset 来源、start/duration 秒；新增中英文 inspector.animationsTitle/noAnimations/animationItem/keyframeItem/trackItemDetail。
- 扩展格式组件测试断言真实动画与轨道明细；Node 测试 133 passed / 0 failed。真实动画添加/关键帧编辑仍需按命令与预览合同补写路径与验收。
- 桌面壳重建 4m58s，最新部署包 25,703,322 字节，SHA-256 20aea94f14caad0fef91fdbcbcf1be955692e66b01be4d9f73f5a34392b09f91。

## 补记：R4 Phase 2 动画候选预览
- preview-requests 新增 requestAddAnimation：支持 opacity/x/y/scale_x/scale_y/rotation_deg，秒转 1000 分数 RationalTime，生成 0→结束秒的关键帧（当前值→候选值），校验正时间、数值、opacity 0..1、scale>0；输出 Host add_animation 命令。
- candidate-controller 新增 animationProperty/animationSeconds/animationValue 与 previewAddAnimation(sceneId, layer)：根据 layer 当前属性值生成起始 keyframe，动画 ID 由 requestNonce 生成，走既有 preview_change 与 adopt/dismiss 流程，不直接写 Revision。
- animation-inspector 新增属性 select、结束秒 input、结束值 input、预览按钮和 layer-animation 差异文案；app 注入候选状态与回调；新增中英文文案。
- 新增 preview builder 测试，扩展 animation Inspector 测试（预览回调、差异文案）；Node 测试合计 134 passed / 0 failed。
- 桌面壳重建 6m26s，最新部署包 25,704,798 字节，SHA-256 b7410f775a7c6c9cd93e382e075ca7c2894e0e6628f1b41192ef77d962e83b38。

## 补记：R4 Phase 2 RemoveAnimation 候选预览
- preview-requests 新增 requestRemoveAnimation：校验 animation id 非空，输出 {command:"remove_animation",scene_id,animation_id}。
- candidate-controller 新增 previewRemoveAnimation(sceneId, animationId)：走既有 runPreview/preview_change 流程，previewKind=remove-animation；不直接删除动画。
- animation-inspector 每个真实 animation 条目增加“预览移除此动画”按钮（使用稳定 animation.id），kind=remove-animation 时显示 remove diff 文案；app 注入回调。
- 新增 builder 测试及动画 Inspector 移除预览回调测试；Node 测试合计 135 passed / 0 failed。
- 桌面壳重建 5m50s，最新部署包 25,705,063 字节，SHA-256 3fc89194e5e7a46f504ca47acd56af4b424cebafd6078146a175e512582d03b9。

## 补记：AI 助手建议的目标绑定与共享预览路径
- assistant-controller 新增 getTarget/isTargetCurrent/onApplied 注入：generate 前要求真实 text 图层目标（否则 empty + assistant.error.targetRequired），生成时记录 stable {sceneId,layerId,revisionId} 与源文本快照；apply 前核对目标、源文本与 Revision，变化则 state=stale + assistant.error.targetChanged，不调用 applyText/onApplied。
- app 的 assistantTextTarget 仅当当前 selection 的 layer 是真实 text 内容时返回目标；采用后 applyText 写候选文本并 onApplied 触发现有 candidate.previewTextRewrite → Host preview_change，不直接写 Revision；仍不宣称持久 CreationProposal 记录完成。
- assistant-drawer 增加 empty 的 targetRequired 文案与 stale 错误显示；新增 assistant-controller 目标绑定/版本变化/源文本陈旧测试，Node 测试合计 136 passed / 0 failed。
- 桌面壳重建 4m10s，最新部署包 25,706,113 字节，SHA-256 847491092fca4b40f4f658adfe1c30e409413b3cff8c97d2aba86e1c6d7000a7。

## 补记：R4 Phase 3 AI 口播快捷动作
- assistant-controller 支持 generate(action=rewrite|colloquial|concise|expand)，四组受控 system prompt；action 与目标/源文本/Revision 一起绑定，未知 action 回落 rewrite；apply 前校验仍生效；不更改模型配置/外发范围。
- assistant-drawer 在已配置时显示“通俗化/精简/扩写”快捷按钮与说明；主生成按钮传递 rewrite，快捷按钮传递对应 action；app onGenerate 接 action。新增 i18n assistant.quickActionsLabel 与 assistant.action.*。
- 新增快捷动作提示词/状态/未知 action 回落测试，扩展抽屉回调测试；Node 测试合计 137 passed / 0 failed。
- 桌面壳重建 4m01s，最新部署包 25,706,728 字节，SHA-256 9e0a213e40b1bdbf54f16257d6949720cc57de94f79ee626322efb75a6494cd5。

## 补记：R4 工具抽屉 Escape/焦点回归
- projectbar 的 check/candidate/export 顶部按钮标记稳定 focus key tool.checks/tool.candidate/tool.export；app 新增 toolFocusKey/closeActiveToolPanel，工具抽屉关闭按钮与 root Escape 优先处理 toolPanel 并 restoreFocus 到对应触发按钮；Escape 优先级 project menu > tool drawer > assistant。
- 关闭工具抽屉仅改变 toolPanel 并 render，不清 candidate preview/state；导出“查看草稿”路径仍单独关闭并聚焦草稿输入。
- 新增应用级测试：打开候选抽屉、预览后 Escape 关闭，断言候选标题消失、焦点回到 tool.candidate，再次打开仍显示 Adopt candidate；Node 测试合计 138 passed / 0 failed。
- 桌面壳重建 5m10s，最新部署包 25,706,662 字节，SHA-256 ce18d18b735168e106ba42ff910071a456929a74a2be563459b0e8c147fa70dd。

## 补记：R4 Phase 3 Proposal 目标范围收紧
- preview-requests 的 base 支持 targets 参数；文本/场景时长/添加图层/移除图层与场景/透明度/变换/增加动画/移除动画共 11 个 scene-scoped builder 改为 targets=[{kind:"scene",scene_id}]；add_scene 与 requestCommandsPreview 保持 project_root。
- 核对 Host proposal.rs：PreviewChangeResult 与 ProposalRecord 已持久化 Targets、base_revision_id、commands、command_digest、changed_objects、affected_scene_ids、warnings、missing_requirements、disposition、adopted_revision_id；validate_target_scope 对 Scene 目标约束命令范围，故收紧后 AI/手工 preview 都记录真实场景目标，不是前端自造 CreationProposal；AI 建议采用后触发的 previewTextRewrite 即写该 ProposalRecord，仍未新增独立 AI 元数据字段/审批动作表。
- 新增 preview-requests 测试验证 8 类 scene-scoped commands targets 与 project_root 命令对照；Node 测试合计 139 passed / 0 failed。
- 桌面壳重建 3m59s，最新部署包 25,706,713 字节，SHA-256 efd19a5489e849b291d5fadf6c0974cc59fd858c5458b00f63601a648a187e05。

## 补记：R4 Phase 3 AI 选区级改写
- candidate-controller 新增 textSelectionStart/textSelectionEnd、setTextSelection、replaceTextRange；syncDefaults 在 text 目标变化时重置选区；text-inspector 监听 select/keyup/mouseup 通过 onTextSelectionChange 上报选区，app 写入候选选区状态。
- assistant app 接线：assistantTextTarget 带 selectionStart/End；getSourceText 有选区取 candidate.text.slice(start,end)，否则整段；isTargetCurrent 比较选区范围；applyText(value,target) 有选区用 replaceTextRange、否则 setText；onApplied 仍走 previewTextRewrite → Host preview_change；选区/文本/Revision 变化均 stale。
- 修正上一轮 app 误把 candidateAnimationProperty/Seconds/Value 注入 text-inspector 而非 animation-inspector 的接线错误；现动画候选值真实传入 animation Inspector。
- 新增 assistant 选区源文本/stale 测试与 candidate selection/replaceTextRange 测试；Node 测试合计 141 passed / 0 failed。
- 桌面壳重建 4m33s，最新部署包 25,707,649 字节，SHA-256 0cbfaeed3b5741cedd50018883bd2b9f5a47b94cf3a235c883c9ec6308ee3ca0。

## 补记：R4 Phase 2 场景顺序调整预览
- preview-requests 新增 requestSetPrimaryPlacement（sequential/free 结构校验，project_root target，输出 set_primary_placement 命令）。
- candidate-controller 新增 previewMoveScene(sceneId, direction)：仅在 sequential placement、目标存在且非边界时交换相邻稳定 scene id，保留 constraints，走既有 runPreview/preview_change，previewKind=placement，adopt/dismiss 由统一候选处理；free 模式/缺目标/边界不产生请求。
- storyboard 新增 storyboard-order-actions：仅 scenes>1 且 placementMode=sequential 显示每场景前移/后移按钮（边界 disabled），点击 onMoveScene(sceneId,"earlier"|"later")；app 注入回调清提示并调用 candidate.previewMoveScene。
- 新增 builder、candidate 顺序/约束保留与 storyboard 按钮测试；Node 测试合计 143 passed / 0 failed。时间轴轨道/片段编辑仍需 Host Resolved Timeline。
- 桌面壳重建 5m24s，最新部署包 25,709,001 字节，SHA-256 5d847725fb3ab53e744d26c82c286274e6d2544df1cc89d2eadb0879bbc8cfe6。

## 补记：R4 Phase 2 舞台真实 Image 图层画面
- stage-canvas 新增 mediaUrl 注入；Image 图层从 layer.content.asset.content_hash 生成受控 URL，在图层 button 内渲染真实 img（src/alt/aria-label），保留 opacity/transform 样式；无 mediaUrl、不支持类型或无效 hash 回退原 asset id 文案占位，不伪造预览。
- app 将既有 createMediaUrl(convertFileSrc) 传入 renderStageCanvas；新增 stage.imageLayerAlt 中英文文案与 .stage-image 样式；测试新增 image layer img src/alt 断言。
- Node 测试 143 passed / 0 failed。真实 Tauri GUI 图片解码仍待设备验收。
- 桌面壳重建 4m05s，最新部署包 25,709,306 字节，SHA-256 0556d5484af4dd717f3352fca6f07321b5ba1ab057787009946e734550174777。

## 补记：R4 Phase 2 时间轴真实 Track Clip 选择
- timeline.mjs 将 overlay/audio/caption 真实 TrackItem 节点从 div 改为 button（type=button），点击 onSelectClip(trackId, clipId)；aria-pressed 按 selection.kind=clip、trackId 匹配并支持 clipId 精确匹配；视觉 scene clip 行为不变。
- app 接线 onSelectClip：flush 草稿、清提示、selectContext({kind:"clip",trackId,clipId})、rememberCurrentPosition、render；仍只写 EditorContext，不写时间事实。
- timeline-inspector 接收 selection（app 传 context.selection），当 kind=clip 显示所选 track/clip/来源；新增 inspector.selectedClip 中英文文案。
- 扩展 format-component 测试：真实 audio clip click 返回 [trackId, clipId]；timeline inspector selection 显示 selectedClip；Node 测试 143 passed / 0 failed。轨道/片段内容编辑仍缺 Host Resolved Timeline 合同。
- 桌面壳重建 4m55s，最新部署包 25,709,485 字节，SHA-256 70377823b1e411d73e22ca9968786233865fdd3cad2bf7b99b9a5764ea765158。

## 补记：动画/调序 UI 到 Host preview 的应用级集成回归
- 新增 app.test 用例：真实装配 createWorkbench + 真实 revision；animation 视图选中 layer 后，UI 输入动画结束秒/值并点击预览，断言 previewChange 发出 add_animation（target layer-1、property opacity、values [1,0.25]）；点击预览移除断言 remove_animation（anim-1）；切 storyboard 点击后移按钮断言 set_primary_placement（ordered_refs 交换 scene-1/scene-2）。
- 该用例验证上一轮修正后的 animation props 接线和 storyboard reorder props 真正到达正确 Inspector/回调；Node 测试合计 144 passed / 0 failed。本轮仅测试/文档变更，未改变运行时代码，最新部署包仍为上一条记录 25,709,485 字节。

## 补记：R4 Phase 1 Host Resume Position 权威接入
- tauri-bridge 新增 saveResumePosition/getResumePosition：构造 save_resume_position/get_resume_position HostRequest，EditorSelection 与 Host kind snake 结构互转（none↔project_root、scene/object/segment/clip stable ID），playheadMs↔RationalTime(1/1000)互转，response resume_position 归一化 {revisionId,view,selection,playheadMs,updatedAtMs}；requireActor/Project/workspaceId 注入保持。
- app 的 rememberCurrentPosition：本地仍写 workspace-session 回退，同时 250ms 防抖调用 Host saveResumePosition；切换项目前/离页立即 flush（immediate）；switchProject 在设置上下文并应用本地缓存后，若 bridge.getResumePosition 可用则读取 Host，revisionId 与当前匹配且 context generation/project 未变时覆盖 view/selection/playhead 并写回本地缓存；Host 缺失或失败回退本地，不阻塞切换。
- 新增 tauri-bridge 映射测试（workspace/actor/revision/selection/playhead 与归一化）及 app 测试（预置本地 storyboard，Host 返回 timeline+playheadMs 500 覆盖，随后 changeView animation 防抖保存 view animation）；Node 测试合计 146 passed / 0 failed。
- 桌面壳重建 3m02s，最新部署包 25,710,891 字节，SHA-256 40be29384d24ce94ca4c30c76c943d08f8fa3fcb346f9e52cbaafaf0d04d8446。

## 补记：R4 Host ProjectCard resume_position 消费
- host-adapter normalizeProject 将 record.resume_position 归一化为 {revisionId,view,selection（clip/scene/object/segment stable ID）,playheadMs(RationalTime→ms),updatedAtMs}；draftSummary 保持原字段；新增 host-adapter 映射测试。
- loadWorkspace 启动恢复优先选 workspaceProjects.projects 中 resumePosition.updatedAtMs 最新项目；无 Host resume 时回退 workspace-session lastProjectId；选项目后仍由 switchProject 读取 Host getResumePosition 覆盖本地位置。
- projects-page 卡片新增 projects.resumeView “上次位置：{view}” 文案（中英文），使用真实 Host resumePosition.view；保留 draftSummary 草稿数量。
- 新增应用测试：两个 Host 项目卡分别有不同 updated_at_ms 的 resume_position，断言加载自动进入最新 p2、view animation、selection scene-2、playheadMs 250；Node 测试合计 147 passed / 0 failed。
- 桌面壳重建 5m10s，最新部署包 25,711,376 字节，SHA-256 a552102e52005e4bba09ae3a1fa7ec2b44b1354c58f273cdea481d1abab3f022。

## 补记：R4 AI 建议主动 stale
- assistant-controller 新增 checkStale()：仅对 state ready/applied 的 pending suggestion 检查 getTarget/current target/isTargetCurrent/source snapshot；任一变化即 state=stale、errorKey=assistant.error.targetChanged，返回 true；app render 开头调用 assistant.checkStale()（非渲染型，不递归）。旧结果因 state 不在 ready/applied 不再显示，apply 前校验仍保留。
- 新增 assistant 测试：生成 ready 后改源文本，checkStale 返回 true/状态 stale/apply false；重新生成后改 target revision 也立即 stale。Node 测试合计 148 passed / 0 failed。
- 桌面壳重建 3m53s，最新部署包 25,711,777 字节，SHA-256 dccdf68f0813caf5d0d7189132b31d4e6eea2bed419e4060126f91716c4043e7。

## 补记：R4 真实 GUI 验收（用户 2026-12-21 批准 CUA）
- 实测通过：新建验收项目（修 project_create 标签后）、添加场景→采用候选 Revision2、添加文本层→采用候选 Revision3、草稿自动保存（draft-4b7432…序号1，已保存/草稿已存本机·未采用）、重启恢复项目/Revision3/选中文本对象/草稿、脚本行选择真实文本且右栏唯一文本 Inspector、导出准备显示真实预检与未采用草稿、继续导出显示“已绑定 Revision 3/本次导出已忽略草稿 1 份”、Esc 关闭工具抽屉并回焦导出按钮、修复后添加场景进入 sequential 主轨（Revision4、总时长10.0秒、时间轴画面出现新场景片段）。
- 真实 GUI 发现并修复：bridge project_create 请求标签与 HostRequest serde 不一致（新增 method↔HostRequest 枚举对账测试）；drafts 保存回执被选区 generation 变化丢弃导致“保存中…”卡住（改 controller epoch+projectId，无变化 flush 不重发）；revision 加载同类风险（改 epoch+projectId+revisionId）；Escape keydown 从 #app 改挂 document；add_scene 预览追加 set_primary_placement 进入主轨（保留 constraints）。Node 测试 154 passed / 0 failed。
- 限制：当前模型不支持图片输入，本轮未取得新截图，证据为真实窗口可访问性树/Document 文本与控件 focused 状态；完整 Tab 键盘/读屏、两窗口并发、存储满、真实模型/媒体播放仍未测；R4/Base 整体仍未完成。

## 补记：R4 真实 GUI 追加验收（动画/设置/助手边界）
- 真实窗口追加验证：动画编辑右栏唯一 Inspector；动画结束 2 秒/结束值 0.25 预览显示 动画 opacity：1→0.25（2秒）/影响1对象，采用后 Revision5、animation-…·opacity·2关键帧（0.00s→1, 2.00s→0.25）；移除预览采用后 Revision6 动画清空。设置页本地 AI 默认关闭说明与远程 URL 校验显示“设置无效…”；未配置 AI 助手显示“模型推理尚未接入/打开选中文本预演”。本轮无运行时代码变更，Node 测试 154 passed，部署包不变。

## 补记：R4 真实 GUI 命名版本/检查面板验收与状态文案修复
- 真实 GUI 打开项目菜单（ExpandCollapse.Expand）→ 保存命名版本 送审前-验收-20261221 · rev-a8fc2c4f5ffd-6（提示已保存命名版本）→ 恢复为副本（提示已恢复为独立副本）；项目页 3 个项目，原项目仍 1 份草稿且上次位置动画编辑，副本无草稿。
- 视频检查面板真实显示规则集 v096-check-v1、输入 2fd6e174e90c、覆盖不完整和逐 scope coverage；草稿预检 draft.base_stale 消息与建议；点击复查显示“复查结果：问题仍存在”。
- 发现并修复：passed=false 且 blocking=0/complete=false 时原一律显示“发现阻断问题”。checks-inspector 现按 blocking>0→checks.blocked、complete===false→checks.incompleteStatus（“检查覆盖不完整，尚未全部验证；请查看未覆盖范围。”）、否则 checks.issuesFound；“checks.countsDetail”在未通过且非 stale 时始终显示。新增 i18n checks.incompleteStatus/checks.issuesFound 与组件测试（incomplete 不显示 blocked；blocking 才显示 blocked+countsDetail）。Node 测试 155 passed / 0 failed。
- 桌面壳重建 3m23s，最新部署包 25,712,825 字节，SHA-256 05b09867efe89a61fca205c344cde411a3ce70a466b302c7ca7da73f0ee1b153。

## 补记：R4 项目作用域回执判定与真实 GUI 时间轴/备份验收
- 同类根因修复：app 新增 isCurrentProjectResponse（只按当前 projectId 判定）注入 workspaceProjects/deliveriesController/projectMenu/checksController/jobsController/assetsController 的加载/动作回执；candidate-controller 新增 isProjectCurrent（app 传项目作用域）用于 adopt/dismiss 写回执；preview 仍用严格 generation 隔离。新增 app 测试（loadChecks 期间 select 改变 generation 仍应用→Video checks · 1）与 candidate 测试（adopt 期间 generation 变化仍 adopted），Node 测试 157 passed / 0 failed。
- 真实 GUI 追加验证：时间轴视图右栏显示 时间轴与轨道/主场景轨 primary-scene-track/顺序放置 1 个场景；真实镜头 clip 点击后 aria-pressed true；项目菜单“生成项目备份”真实返回备份 JSON 填充文本域（format_version 1/workspace_id/source_project_id/source_head_revision_id/name/goal 等）；未执行从 JSON 恢复。重建后真实 GUI 重启恢复现有 Revision6 并打开视频检查面板显示正确覆盖/草稿预检/复查状态。
- 桌面壳重建 4m52s，最新部署包 25,713,042 字节，SHA-256 093ce0f3699054605d26661f49c3dfcca93660fd6cce0422dec82187ae764d11。

## 补记：R4 本地 AI 全链路真实验收（传输桩）与两处 UI 缺陷修复
- 真实 GUI 用本机 OpenAI 兼容传输桩（http://127.0.0.1:17891/v1，stub-model，固定响应，非实际模型）走通：设置启用→保存→助手显示本地模型已配置→选真实文本图层点通俗化→显示本地模型建议→采用为候选文本→候选抽屉显示影响1个对象/采用候选→采用候选 Revision6→7，故事板/场景口播更新为改写文本。stub 日志显示预检 OPTIONS + POST（Origin http://tauri.localhost，model stub-model，stream false，system=通俗化 prompt）。验收后已取消启用并清空 Base URL/模型名，stub 服务已停止。
- 真实 GUI 发现并修复：1) applied 后 checkStale 仍对比旧源文本快照导致刚采用即显示“原选中的文本、目标或版本已变化，此建议已失效”；修复为 checkStale 仅对 ready 生效，新增 applied 后源文本变化的测试；2) 设置页启用后同时显示“本地 AI 未启用”与“本地 AI 已启用”；修复为 configured 时只显示 aiReady，新增 renderSettingsPage 测试；3) 明确 CORS 预检要求：settings.aiScope 说明端点需允许来自 http://tauri.localhost 的 CORS 预检与 POST，assistant.error.network 同步提示。Node 测试 159 passed / 0 failed。
- 桌面壳重建 5m14s，最新部署包 25,713,231 字节，SHA-256 27ccc7ad134df9a73cc167eb87a3d6af7f168970dc6f864e108a5c41a3080917。

## 补记：R4 真实 GUI 手工文本编辑与 Tab 焦点抽查
- 手工文本编辑真实 GUI：选中文本图层 → 脚本分镜唯一文本 Inspector → 改“选中文本内容”为“手工改编后的口播文本”→“预演文本修改”显示预演差异（已采用旧文本 / 候选新文本）→候选抽屉“影响1个对象/采用候选”→采用后 Revision 7→8，场景与故事板口播更新；无运行时代码改动。
- 真实键盘 Tab 连续 5 次焦点依次：语言 ComboBox → 首页 → 项目 → 工作台 → 素材（来自真实窗口 accessibility tree focused 状态）；完整 Tab 环/读屏语义仍未全面验收。

## 补记：死导出与旧 i18n 清理
- 扫描发现 localChatCompletionsUrl（local-ai-provider）、AUTOV_MEDIA_PROTOCOL（media-url）、writeWorkspaceSession（workspace-session）仅模块内部使用，export 收紧为内部；时间轴重写后遗留的 timeline.audio、timeline.caption 中英文 4 键无引用，删除；i18n 计数 526→524，未使用导出扫描 none。Node 测试 159 passed / 0 failed；桌面壳重建 5m57s，最新部署包 25,713,254 字节，SHA-256 eec4cacc5de0f623f8617a7c9089e92f62f0adf7e2a105c40f885b5120553eb7。

## 补记：恢复命名版本副本独立命名
- 真实 GUI 发现恢复为副本后与原件同名。Host RestoreNamedVersionRequest.name 已有，bridge 未传；现 tauri-bridge.restoreNamedVersion 支持可选 name（非空才发送），project-menu-controller.restoreVersion 以注入 copy 生成 menu.versionCopyName（zh {label}（副本）/en {label} (copy)），app 传 copy。真实 GUI 验证恢复后项目页显示“送审前-验收-20261221（副本）”，共 4 个项目（原项目仍 1 份草稿、副本无草稿）。Node 测试 159 passed；桌面壳重建 4m45s，最新部署包 25,713,227 字节，SHA-256 6029a7c17532672b0824a0ab83e94bf15901a50582ce58b4b76c1530ed1535f9。

## 补记：R4 P3-03 导出版本固定真实验收
- Revision 8（2 场景 · 10.0 秒）准备导出显示草稿警告，继续导出已采用版显示“已绑定 Revision 8 / 本次导出已忽略草稿 1 份”。随后手工文本编辑“固定版本后的再次编辑”并采用候选到 Revision 9；再次打开导出抽屉仍显示“已绑定 Revision 8 / 本次导出已忽略草稿 1 份”，后续编辑不改变已绑定交付。未改运行时代码。

## 补记：R4 P4-02 Esc 优先级与焦点回退验收 + 草稿目标定位
- 真实 GUI：Esc 关检查抽屉回焦视频检查·0；Esc 关 AI 助手回焦 AI 助手；Esc 关项目菜单回焦项目菜单按钮；助手打开时点导出抽屉→助手关闭；Esc 关导出抽屉回焦导出按钮。草稿类检查目标点“定位”显示“该检查目标无法映射到当前编辑器选区”且选区不变。未改运行时代码。

## 补记：i18n 静态引用缺键自动化测试
- 审计 zh-CN 与 en 各 525 个键、键集一致、源码所有静态 copy/t 引用无缺失。将缺键检查新增为 apps/workbench/tests/i18n.test.mjs 第 3 项测试（保留原有 locale 键一致与插值/fallback 测试）；Node 测试 160 passed / 0 failed。测试-only 变更，无需重建部署包。

## 补记：真实 ffprobe 探针成功；本地素材导入受 trusted approval 阻塞
- 给 demo Host 加 AUTOV_FFMPEG/AUTOV_FFPROBE 环境后，真实 PNG fixture 探针成功：job-4ffd088ea5e5cb29c2e889b0 succeeded，产出 media_probe artifact artifact-f7ba982495f65bbee1e80a46（1280×720 / 40ms / 25fps / video_codec png / has_audio false，content_hash 864239c9…）。未做桌面真实播放验证。
- 试图 CreateLocalImportPlan 导入 PNG 被拒 authorization_required（trusted local approval/import channel）；autov-approve.exe import-file 必须在真实交互终端手输 CONFIRM 确认访问/使用权，未绕过。因此真实 image layer 及可定位 asset.production_representation issue 仍未构造（not_run）。
- 误用默认 workspace 创建的仓库根 .autov 与额外 Host/worker 已停止并删除；demo Host 10904 / desktop 24276 恢复运行。测试保持 160 passed；无运行时代码改动，部署包未重建。

## 补记：R4 取消候选保留草稿 + 四视图切换不写 Revision 真实验收
- 真实 GUI：文本 Inspector 改文本→预演文本修改→候选抽屉“影响1个对象/采用候选/取消候选”→取消候选后显示“候选已取消，草稿保留”，Revision 9 不变、已采用文本不变、草稿保留且已保存、候选抽屉无采用候选。随后切换创作方案/动画编辑/时间轴/脚本分镜四视图，头部均为 Revision 9。未改运行时代码。

## 补记：播放不抢文本焦点 app 级测试（P4-02）
- 新增 app.test：playback transport ticks keep focus in the selected text editor。通过真实 app render：聚焦文本 Inspector textarea（data-focus-key=inspector.text）→点击播放（aria-label=Play）触发 toggle render→调用 interval tick→document.activeElement 仍为该 textarea 且焦点键未变。依赖既有 playback-controller 断言：tick 不调用 render（rendered 仍为 1），只更新 timecode 文本/scrub 值。
- 真实 GUI 尝试用 UIA Invoke 播放会本身把焦点移到播放/暂停按钮，因此不能以此判定；真机“播放不抢文本焦点”仍为 not_run，需用真实鼠标点击或人工验证。Node 测试 161 passed / 0 failed。

## 更正与补记：播放不抢文本焦点真实 GUI 通过（P4-02）
- 上一轮已记录 app 级自动化测试（161 passed）。随后完成真实 GUI 验证：UIA 激活播放后状态为暂停/播放中，立即 setValue 聚焦文本 Inspector textarea，读取 `Edit focused 选中文本内容`；800ms（~3 ticks）后 focused 仍为同一 Edit 且仍播放中（暂停按钮仍存在）；随后暂停后 focused 仍在该 Edit。真机“播放不抢文本焦点”通过；此前 UIA Invoke 会聚焦播放按钮的观察不用于判定。无运行时代码改动，部署包未重建。

## 补记：草稿回执丢失对账（15.6 故障注入）
- drafts-controller：saveDraft/listEditingDrafts 抛错后，尽力再 listEditingDrafts；若 Host 已有同 payload.text + 同 base_revision_id 的 project_root script 草稿，按回执丢失恢复 saved、清除恢复副本并同步 drafts；若当前文本已更新则继续补存；否则维持原 failed 分类。
- 新增测试：drafts controller reconciles a lost receipt when Host persisted the same draft（Host 已落库但响应丢失 → saveState saved、draft 列表同步、恢复副本清除）；全量 Node 测试 162 passed / 0 failed。
- 重建（桌面壳 5m50s）后真实 GUI 冒烟：草稿文案改为“回执对账重建后的草稿保存正常”，自动保存后草稿序号 2→3，状态“已保存 / 草稿已存本机·未采用”。最新 zip 25,714,786 字节，SHA-256 689986a497fdd1afe15349d1f637319f9afddee76818fb267546a8f636147f98。

## 补记：在途草稿保存与切项目竞争 app 级测试（15.6）
- 新增 app.test：switching projects waits for an in-flight draft save to finish。p1 草稿输入→saveDraftNow 返回挂起 Promise→switchProject(p2) 等待中（context.projectId 仍 p1）→resolve 保存→switchProject 完成后 context 为 p2，保存请求仍属 p1 且只有 1 次。与既有“保存失败阻断切换并提示”测试互补。Node 测试 163 passed / 0 failed。

## 补记：P4-02 完整 Tab 焦点环真机抽查
- 脚本分镜视图自“保存草稿”连续 Tab 44 步回到同一按钮闭环。焦点依次覆盖保存草稿、场景/图层添加删除、文本按钮、播放/下一场景/播放位置 Slider、故事板场景/脚本行/动画入口/顺序调整、时间轴 clip、文本 Inspector 四控件、语言、主导航、项目 ComboBox、项目菜单、四视图、视频检查/候选/导出/AI 助手、草稿内容。所有 focused 控件均有可访问名称，无空名、无跳出工作台。读屏语义逐控件核对仍待补充。未改运行时代码。

## 补记：真实 GUI i18n 中英文切换往返
- 键盘聚焦语言 ComboBox：Down+Enter 切 en，Document 渲染为 Yingxu Workbench/Home/Projects/Workbench.../Brief/Storyboard/Animation/Timeline/Video checks/Candidates/Export/AI assistant/Draft saved locally·not adopted/Saved；Tab 43 步到 Language ComboBox，Up+Enter 切回 zh-CN 恢复中文界面。UIA SetValue 对 ComboBox 不生效，使用真实键盘。未改运行时代码。

## 补记：双窗口草稿冲突与“刷新草稿”恢复（15.6 / 两窗口并发）
- 真实两窗口（同一 Host/workspace）并发：两窗初始草稿 seq5；A 保存→seq6；B 旧 seq5 保存→真实 draft_conflict 提示“序号冲突…未静默覆盖…请复制内容并刷新草稿后再保存”，输入保留。发现缺口：错误文案要求刷新草稿但 UI 无入口。修复 workbench-left-pane 在 saveErrorKey=drafts.errorConflict 时渲染“刷新草稿”按钮（onRefreshDrafts→draftsController.load；i18n drafts.refresh），保留输入刷新 seq。重建后真实 GUI：B 刷新草稿→seq 6、输入保留、冲突消失→再保存成功 seq7/已保存。新增 controller 与 left-pane 2 项测试，Node 测试 165 passed / 0 failed。
- 桌面壳重建 5m23s，最新 zip 25,715,916 字节，SHA-256 c311536d796fa971b7f15783c24c64baa8726601567a63029387e7be245cd7e8。

## 补记：AI 助手“打开选中文本预演”焦点转移真机验证
- 未配置模型时 AI 助手显示手工预演路径与当前选区对象；点击“打开选中文本预演”后助手关闭，focused 控件变为文本 Inspector 的“选中文本内容”textarea（selection [10,0]），验证从助手到手工编辑的焦点衔接。未改运行时代码。

## 补记：导出 head-change 错误提示不再被 reloadChecks 清空
- 真实 GUI 发现：Revision10 准备导出→改稿采用到 Revision11→确认旧 prepared 导出时，“版本已变化，请重新选择导出版本”被 reloadChecks 的 feedback.clear 很快抹掉，用户看不到错误下一步。修复 export-controller：先 await reloadProjects/reloadChecks 再 feedback.set(message)；测试将 reloadChecks 改为 feedback.clear 以触发回归。重建后真实 GUI 重验提示持续显示（2s 后仍在），再点准备导出显示 Revision11·2场景·10.0秒→继续导出→已绑定 Revision 11/忽略草稿1份。Node 测试 165 passed。桌面壳重建 5m03s，最新 zip 25,716,162 字节，SHA-256 e80ef33eda6140782c2dcb165b0e00bebbb78db04323e3175b917563ff191f0b。

## 补记：V096-T01～T08 证据矩阵
- 新增 reports/S1-2026-12-21-v096-r4-acceptance-status.md，逐项列出 T01–T08 已验证的真实 GUI/CLI 证据、仅单测/契约证据、not_run 项与阻塞；明确当前全部未整体通过，未改 OpenSpec 勾选。

## 补记：项目生命周期真实验收与 forkProject bug 修复
- 真实 GUI：副本改名→项目已改名；复制先失败“项目操作失败”（forkProject 解构中 projectId 键重复导致 newProjectId 等同源 id）→修复为独立 newProjectId 参数并补 bridge 测试→重建后复制成功（4→5 项目，生命周期验收-20261222 副本/已创建项目副本）；归档/还原/筛选均正常（已归档1个→还原→全量5个进行中）；原验收项目与草稿未受影响。Node 测试 165 passed。桌面壳重建 4m09s，最新 zip 25,716,231 字节，SHA-256 ffd89fe344d03718a304a2c8ea9fa50f01e981f76407adf073e583d4ff0316f5。

## 2026-12-22 实现：R4-UI-01/02 四视图真实版式 + 左栏折叠
- 新增 `components/brief-workspace.mjs`：创作方案主内容面（真实 Goal title/description/fps/尺寸；受众/风格/目标时长/旁白/字幕标为待 Host 合同，不提供假输入）。
- 新增 `components/script-workspace.mjs` 替换删除的 `storyboard.mjs`：script index + script detail 双栏；真实 scene id/时长/图层类别/动画数/口播摘要/问题角标；保留按稳定 id 选中口播行、进入动画编辑、顺序前移/后移预演。
- app 按 context.view 渲染不同中间内容：brief→creative surface（无 stage）；storyboard→script workspace（无 stage/transport/timeline）；animation→stage+transport（无 storyboard/timeline）；timeline→stage+transport+timeline；右栏标题改为 视频设置/镜头编辑/对象属性/轨道属性，移除 brief/animation 内重复 h3。
- workspace-ui-controller 增 closedLeftViews（storyboard 默认收起、其它默认展开、按视图 toggle、切项目重置）；workbench-project-bar 增 left.toggle（aria-expanded/aria-controls）；app 仅挂载打开的左栏（项目菜单打开时强制显示以保证菜单可达）。
- 真实 GUI 验证：brief 无画布预览、显示创作方案+待接入；脚本分镜显示镜头索引/详情、默认左栏收起（expanded=false 显示左栏）；animation 有画布预览无故事板/时间轴且左栏展开；timeline 有舞台+时间轴、右栏轨道属性；左栏按钮 ExpandCollapse.Collapse/Expand 切换成功、焦点留在按钮。新增 3 项测试（brief workspace、script workspace 结构适配、left pane 状态与 view-specific layout），Node 测试 168 passed / 0 failed。
- 桌面壳重建 5m44s，最新 zip 25,719,928 字节，SHA-256 baad660d93cb16cdcaf4e6a791cfc8f8c7eb7f79c8757da58dde58f895bf6278。

## 2026-12-22 实现：R4-UI-03 项目条分组重构
- `workbench-project-bar.mjs` 重构：移除重复的项目 `<select>`（原同时存在项目下拉和名称 ▾）；新增“返回我的项目”按钮（aria-label editor.backToProjects、focus key project.back）；唯一项目名 ▾ 菜单入口保持在 `projectcrumb` 顶部，Revision/保存状态收进 `projectcrumb-meta` 分组（保存状态带 role=status）；四视图 tabs；left.toggle；工具按钮收进 `.projectbar-actions` 右侧组。新增 CSS：projectcrumb 纵向两行、菜单按钮 16px/ellipsis、project-back 32px、窄屏 wrap。
- app 移除 onSelectProject，改注入 onOpenProjects（flush 草稿 + activePage=projects + render）。新增 i18n editor.backToProjects（返回我的项目 / Back to projects）。
- 组件测试断言工作台无项目 select、projectcrumb/meta 内含 revision-badge 与 save-badge、返回/切视图/检查/助手回调；新增 app 级回归测试：在带草稿项目 Revision11 点击返回进入 My projects、active project 不变、再点 Workbench 回原项目仍 Revision7/11。真实 GUI：项目 ComboBox 0 个、唯一 “R4真实验收-20261221 ▾” 菜单、返回我的项目→5 项目页、继续编辑原带草稿项目→Revision11、Expand 项目菜单后 Esc 回焦“打开项目菜单 R4真实验收-20261221”。Node 测试 169 passed / 0 failed。
- 桌面壳重建 6m02s，最新 zip 25,720,340 字节，SHA-256 15ad96373d8565aabf653e3cc2160da9be718764214acd47dc020afbe27d600b。

## 2026-12-22 实现：R4-UI-04/05 细化
- `brief-workspace.mjs`：加 `briefWorkspace.readOnly`（只读 · 来自 Core Host）；goal 内始终显示“目标描述/画幅/帧率”三格，缺值显示 briefWorkspace.notSet（未设置）；新增 onOpenStoryboard 回调与“查看脚本分镜”按钮（app 注入 changeView("storyboard")）；新增 i18n 键 readOnly/description/notSet/openStoryboard 并移除不再使用的 noDescription。
- `script-workspace.mjs`：索引每张镜头卡增加 scriptWorkspace.sequence（镜头 N）；详情动画入口只针对当前 selectedScene（一个按钮、class primary），顺序调整只显示当前 selectedScene 的前移/后移（边界禁用）；不再为所有镜头堆入口；app 的 brief 调用传入 onOpenStoryboard。
- 新增测试：brief 未设置字段/无 noDescription/openStoryboard 回调；script 仅一个 scene-animation-action、含 sequence；app 里 brief 点击 Open storyboard 后进入 script-workspace。全量 Node 测试 170 passed / 0 failed。
- 真实 GUI：brief 显示“只读 · 来自 Core Host / 目标描述 未设置 / 画幅 未设置 / 帧率 未设置 / 待接入的创作设置 / 查看脚本分镜”；点击进入“脚本分镜”，索引显示“镜头 1 / 镜头 2”，详情只剩 1 个当前镜头动画入口和 1 对前移/后移按钮。
- 桌面壳重建 5m50s，最新 zip 25,721,337 字节，SHA-256 b776d2303eedf93ffa4f155ad5ba12be3eb640916e477a8263b429fa9c566d2b。

## 2026-12-22 实现：R4-UI-06/07 时间轴视觉层与动画 Inspector 分组
- 时间轴（`components/timeline.mjs`）：新增真实标尺（五等分显示 0.0s/2.5s/5.0s/7.5s/10.0s 于 10 秒示例）、按 duration 等比例的 clip（inline style left/width 百分比）、playhead 指示及 `timeline.playbackRefs`（playheads/playheadSpanMs）、`timeline.setPlayhead(ms)`；行高 28px、空轨提示；app 修复 `onSelectClip` 接线并传入 playheadMs/totalMs；播放 tick 通过 refs 同步 playhead 不触发 render；拖动时同步 setPlayhead。
- 动画 Inspector：拆成 `inspector-section` 分区——对象摘要、不透明度、变换参数、图层动画、危险操作；新增 i18n 键 opacityTitle/dangerZone/dangerHint。
- 候选面板：高级命令 JSON 改为原生 `<details class="candidate-advanced">`（summary “高级：命令 JSON”，默认折叠），展开后显示文本域和预览按钮。
- 测试：时间轴 4s/6s→40%/60% 宽度与 10s 刻度/playhead refs；playback-controller tick 移动 playhead 不 render；app-level audio track clip 点击产生 kind=clip 选区。全量 Node 测试 173 passed / 0 failed。
- 真实 GUI：时间轴显示“时间 0.0s 2.5s 5.0s 7.5s 10.0s”、5.0s 镜头 clip、旁白/字幕未绑定；动画视图显示 对象属性/不透明度/变换参数/图层动画/危险操作；候选抽屉“高级：命令 JSON”默认折叠（expanded=false），Expand 后出现“候选命令 JSON”文本域与“预览改动”。
- 桌面壳重建 6m03s，最新 zip 25,723,285 字节，SHA-256 517349b287c1997e770ce21025fd0cefe3bd5c94f0f36cf0b5f5449f7a0a979f。

## 2026-12-22 实现：R4-UI-09 反馈系统分层
- 新增 `components/status-bar.mjs`：常驻 footer.statusbar（role=contentinfo），左显示 工作区/用户，右显示 项目名 · Revision · 当前页/视图；页面和工作台两个 render 分支都挂载。
- 新增 `components/feedback-toast.mjs`：全局 feedback toast，role=status aria-live=polite aria-atomic，展示 feedback.message 文案并带“关闭提示”（onDismiss 清空并重渲染）。已从中央内容内联移除 feedback，改挂 root 末尾（fixed 底部）。
- shell grid 改为 4 行（最后一行状态栏）；新增 statusbar/feedback-toast CSS；新增 i18n statusbar.label/statusbar.workspace/feedback.dismiss。
- 新增 app 级测试：状态栏 role/文案/常驻；checks 加载失败在 root 显示 feedback-toast 且 parent=root；dismiss 后 toast 移除、状态栏保留。全量 Node 测试 174 passed。
- 真机：显示“工作区 default · 用户 local-user / R4真实验收-20261221 · Revision 11 · 动画编辑”；检查面板“定位”草稿问题触发 toast“该检查目标无法映射到当前编辑器选区”并带“关闭提示”；点击关闭后 toast 消失、状态栏仍在。
- 桌面壳重建 5m27s，最新 zip 25,725,061 字节，SHA-256 6b537aad99a36833b3575818c949327cda5b2a866fe63f0d211b9cfeb8ba67b4。

## 2026-12-22 实现：R4-UI-11 助手布局/固定
- `workspace-ui-controller` 增 `assistantPinned` 状态与 `toggleAssistantPinned`；`setAssistantOpen(false)`、`toggleAssistant()` 关闭分支、`resetForProjectSwitch` 均清除 pinned。
- `assistant-drawer` 增固定/取消固定按钮（i18n assistant.pin/unpin；aria-pressed；focus key assistant.pin；pinned 类）；无模型状态与手工/关闭回调保持不变。
- app 在 assistant 打开且 pinned 时给 editorbody 加 `assistant-pinned`，助手作为第四列静态侧栏（290|1fr|350|320；左栏收起时 1fr|350|320；≤1350/≤1100/≤900 有栅格回退）；未固定仍为右下角 fixed overlay。固定可在宽屏压缩画布而不是遮挡。
- 测试：workspace UI pinned 重置；drawer pinned class/aria-pressed/pin 回调；app 级点击 pin 后 drawer=assistant-drawer pinned、editorbody.className 含 assistant-pinned，关闭后 pin 清零。Node 测试 177 passed。
- 真机验证：打开 AI 助手点“固定到右侧”（Toggle）→ 按钮变“取消固定”=true，助手仍在；固定时 Text“画布预览” bounds x=1126、播放滑块 width=181；取消固定后 x=1486、width=308（压缩画布非覆盖）；固定后 Esc 关闭并回焦“AI 助手”按钮，重开显示“固定到右侧”=false（pinned 已重置）。
- 桌面壳重建 4m54s，最新 zip 25,725,851 字节，SHA-256 91191cdb19041fc2466fdfc353a1abcab4b16bc2a9a9088d523979d1cbba15d8。

## 2026-12-22 实现：R4-UI-12/13/14 公共页面密度 / 图标 / 响应式
- `.page-content` 统一 padding 30px 42px 44px；直接子元素 max-width 1370px 居中；h1 29px/行高1.25，h2 24px；project-grid gap 14、project-card min-height 124/padding 16/圆角10/hover 阴影；asset-grid gap 10；delivery-table max-width 960。
- rail 按钮加 `data-icon` token（7 项），CSS `::before` 使用 data:image/svg+xml mask 显示原型的 monoline 图标（home/projects/workbench/materials/jobs/delivery/settings path）；未改按钮文本/可访问名。
- 新增 1360/1100/950 断点：page padding、h1 27、brand 副标题隐藏、editorbody 230/310、200/285、project-grid minmax200、<=950 page 无 max-width。
- 新增 app shell data-icon 断言。真机首页呈现“本地优先 · 从创意到可编辑视频 / 你今天想创作什么视频？ / 新建项目 / 最近项目卡片 / 查看全部项目”；项目页仍 5 个项目和筛选/继续编辑操作。Node 测试 177 passed。
- 桌面壳重建 5m23s，最新 zip 25,726,641 字节，SHA-256 40cba85c6d59edcfcef8dff979c9c2a139e2a03d73c855781fffd10c65eccf1c。

## 2026-12-22 实现：R4-UI-15 VideoGoalSpec 可编辑 / UpdateProjectGoal metadata CAS
- 合同（协议 12→13）：VideoGoalSpec 可选字段 target_duration/audience/style/narration_enabled/subtitle_enabled；UpdateProjectGoalRequest {project_id, expected_metadata_version, goal, actor}；HostRequest::UpdateProjectGoal；ProjectRepository.update_goal_cas（仅 goal_json/metadata_version/updated_at_ms）；core update_project_goal 校验 actor、goal、metadata CAS、项目可写；service dispatch 返回 Project。不创建 Revision、不改变 head/aggregate_version。
- 前端：project-operations-controller 增加 goalDraft/goalState/goalErrorKey、syncGoal/setGoalField/saveGoal（秒→1000 timebase、fps→rational、可选字段 null/trim、CAS 读取 project.metadataVersion、reloadProjects）；brief-workspace 重写为可编辑表单（标题/描述/fps/画幅/目标时长/受众/风格/旁白/字幕 + 保存视频目标 + dirty/saving/saved/invalid/failed + focus key + 脚本分镜入口）；新增 i18n 字段标签/保存状态，errors.mjs 映射 project_metadata_conflict。
- 测试：Rust 新增 update_project_goal_uses_metadata_cas_without_touching_revision（version 1→2、aggregate/head 不变、stale conflict、零时长 validation）；Node 新增 bridge 映射、controller 编辑保存/非法阻断、app 级表单保存刷新、errors 映射；Node 全量 180 passed / 0 failed，Rust 全量 382 passed / 2 ignored / 0 failed。
- 真机：brief 显示真实可编辑字段；修改标题为“R4真实验收-20261221 · 目标更新”，30fps、1920×1080、45s、受众 R4 验收受众、风格 技术教程、旁白/字幕 true，点击保存显示“视频目标已保存”；CLI 核对 project-1797821123512 metadata_version 1→2、aggregate_version 11、head rev-a8fc2c4f5ffd-11/Revision 11 未变、goal 全部字段持久化。
- 构建：desktop release 18m01s；补重建 autov-app --bins 15m18s 解决旧 protocol-12 Host 导致握手失败（早期误用旧 dist Host 显示项目数据读取失败）；最终 zip 25,734,652 字节，SHA-256 ab7ecb8b25d9ba2aa973cc4e41e5f808ede5a7fe6ba8932045d7397f32a33726。
- ResolvedTimeline 仍为 Proposed/未实现；CLI 尚未加 goal 更新子命令；多宽度/读屏/并发等未专项通过。

## 2026-12-22 实现：ResolvedTimeline 只读合同与前端口径迁移
- 合同：新增 contracts/timeline.rs：ResolveTimelineRequest（workspace_id/project_id/actor_id/revision_id?）、ResolvedTimelineView（revision_id/total_duration/primary_scene_track[id,muted,locked,placements,gaps]/tracks[id,kind,z_order,muted,locked,clips[id,source,start,end,duration,source_range]]）；HostRequest::ResolveTimeline 与 HostResponse::ResolvedTimeline（协议保持 13）。
- Core：timeline::resolve_timeline 校验 workspace/actor/revision 归属，复用 composition.resolve_primary_timeline()，显式生成 gaps，返回真实 track clips；total_duration = primary 与所有 track clip end 最大值；不写 Revision。
- 前端：bridge.resolveTimeline（校验 ResolvedTimeline 形状）；新增 timeline-controller（按 projectId:revisionId 缓存、ensure/reload/reset、迟到 epoch 隔离、errorKey）；app timeline 视图 ensure，span 只取 Host total_duration；loading/error+重试；项目切 reset；timeline-model 改为 buildTimelineRowsFromResolved 只做显示格式化（不再本地解析 placement/gap）；timeline 组件改用 resolvedTimeline。
- 测试：Rust 新增 resolved_timeline_projects_primary_gaps_and_track_clips（placements 0–4/6–12、2s gap、audio clip 10–14、total 14、显式 revision、workspace mismatch）；Node 新增 timeline-controller 状态/迟到/重试/reset 与 bridge resolved 映射，更新 timeline-model/timeline/app fixtures。Node 全量 182 passed / 0 failed；Rust 全量 383 passed / 2 ignored / 0 failed；OpenSpec 8 passed。
- 真机：首次实现错误地用 max(scene 总和=10s, resolved.total=5s) 导致 span 仍 10s；修正为 timeline 视图只用 Host total。重建 desktop 2m22s 后真机显示 `0.0 秒 / 5.0 秒`，刻度 0.0/1.3/2.5/3.8/5.0s，scene clip 0.0s 起 5.0s，旁白/字幕未绑定提示，无 loading/error。ResolvedTimeline 可写编辑仍未实现。
- 最终构建：先重建 app bins（15m20s，含 resolve_timeline Host）、desktop 13m38s；span 修正后 desktop 重建 2m22s。最终 zip 25,884,311 字节 SHA-256 a472fdf7b399fae019bfc58504c805029c5f52e6ee6fb76dfd220c37e01a043e；Host 55724 / desktop 22368。

## 2026-12-22 实现：R4-UI-18 助手自定义指令 composer / 候选影响摘要
- assistant-controller：instruction/setInstruction/generate("custom")；custom prompt 在既有 Provider messages 的 system 中注入“改写要求”，user 仍只含源文本；保留 stable target/source/Revision 绑定、迟到隔离、显式 apply 才进入候选；空指令与 >1200 字符在本地拒绝且不调用 Provider；reset 清空 instruction。
- assistant-drawer：configured 时渲染 composer textarea（aria-label 自定义改写指令、focus key assistant.instruction、generating disabled）与“按指令改写”按钮、说明；保留原三快捷动作、建议采用与手工入口。
- candidate-panel：影响摘要由仅对象数扩展为真实 changed_objects / affected_scene_ids / warnings 三项计数（缺失按 0），不猜测影响范围。
- i18n：assistant.composerLabel/composerPlaceholder/composerGenerate/composerHint、assistant.error.instructionRequired/TooLong、candidates.impact（zh-CN/en）；测试新增 assistant-controller/drawer composer 与 candidate impact 断言；Node 184 passed / 0 failed。
- 真机（仅回环 OpenAI 兼容 stub，127.0.0.1:17893 / stub-model，非真实模型）：设置页启用保存显示“本地 AI 已启用”→助手出现自定义改写指令输入与“按指令改写”→输入“改得更口语化，保留原事实”生成“更自然的口播（自定义指令建议）”→stub 日志 model=stub-model/stream=false/messages=2/system 含指令/user=“导出前二次改稿”→采用为候选文本→候选面板显示“影响 1 个对象 · 1 个场景 · 0 条警告”→取消候选并恢复本地 AI 未启用、清空端点。
- desktop 重建 5m18s；最新 zip 25,886,912 字节 SHA-256 d9496388de2a9e66cce44ae90215bcf5864f0c9e1832b861a0c9eacc80aa6c38；Host 38532/desktop 43128。

## 2026-12-22 实现：R4-UI-16a 时间轴 track clip 时点调整（可写最小切片）
- 合同/核心：CompositionCommand 新增 SetTrackItemTiming {track_id,item_id,start,duration}；apply 校验时间与 duration>0、拒绝 locked track/缺失 track/item（not_found），只写 item.start/duration 与 changed_objects(track_item)；proposal target scope 归为 project_root-only；协议 13→14。
- 前端：preview-requests.requestSetTrackItemTiming（秒→1/1000 timebase，非负 start/正 duration 校验）；candidate-controller 新增 clip timing 草稿（syncClipTiming/setClipStart/setClipDuration/previewTrackItemTiming，previewKind track-timing）；timeline-inspector 选中 clip 提供“起始秒/时长（秒）/预览时间调整”与 from→to diff；app 选中 clip 时注入 timing 状态/回调。
- 测试：core commands_contract 成功更新/锁轨拒绝/零时长拒绝/旧 composition 不变；Node preview builder、candidate controller、timeline inspector、app clip-timing preview、i18n 均新增断言；Node 188 passed / 0 failed；Rust 384 passed / 2 ignored / 0 failed。
- 真机：用 core seeding 生成验收副本项目 r4-timeline-timing-acceptance rev1（从原项目 head 复制并添加 audio track acceptance-audio / acceptance-clip 0–2s）；桌面选 clip 后显示起始 0、时长 2，设置 1.5/2.25 预览显示 diff 且仍 Revision 1；候选显示“影响 1 个对象 · 2 个场景 · 0 条警告”，采用后 Revision 1→2，时间轴显示“1.5s 起 · 2.3s”，详情显示“1.50s 起 · 2.25s”；CLI 核对 rev1 仍0/2s、rev2 1500/2250 timebase 1/1000、source_range 未改，head/aggregate=2。
- 构建：app bins 14m55s、desktop 14m55s；最新 zip 25,926,835 字节 SHA-256 2693fd9728aaf6f52a789ca2c0368d38564ad01b6fc43aeb42e0842cc2d021f4；Host 57112/desktop 39736。
- 边界：仅已有 track item 的时间调整；不含旁白/字幕绑定、source_range 媒体裁切、拖拽移动、primary scene clip 时间编辑。

## 2026-12-22 实现：R4-UI-16b 时间轴 clip source_range 裁切（半开区间）
- 合同/core（协议 14→15）：新增 CompositionCommand::SetTrackItemSourceRange {track_id,item_id,source_range:Option<TimeInterval>}；Some 用 TimeInterval::new 校验半开区间，None 清除；与 SetTrackItemTiming 同轨锁/缺失校验，只改 source_range、不改 start/duration；project_root-only classify。
- 前端：preview-requests.requestSetTrackItemSourceRange：start/end 秒→1000 timebase；双空 -> null 清除，一端空/负值/end≤start 拒绝；candidate-controller 增 clipSourceStart/clipSourceEnd、setClipSourceStart/setClipSourceEnd、previewTrackItemSourceRange（track-source-range）；timeline-inspector 增素材入点/出点字段、提示、预览按钮与 range diff；app 注入 timing.sourceStart/sourceEnd 状态/回调。
- 测试：core source range 设置/清除/锁轨/空区间/旧 composition 不变；Node preview builder、candidate controller、timeline inspector、app source-range preview 扩展；Node 191 passed / 0 failed；Rust 全量待最终确认（新增 1 个 source range 命令测试）。
- 真机：验收副本 r4-timeline-timing-acceptance Rev2（clip start1.5s duration2.25s）选 clip→素材入点0.25/出点1.75→预览显示“素材范围：— → 0.25 秒 · — → 1.75 秒”，仍 Rev2→候选影响1对象·2场景·0警告→采用→Rev3；CLI 核对 rev3 source_range start250/1/1000 end1750/1/1000，rev2 source_range 未设置、rev2/rev3 start/duration 未变，head/aggregate=3。
- 构建：app bins 11m59s、desktop 13m49s；zip 25,969,669 字节 SHA-256 8bc3563bde945e29f891e0960ef0e7d11530a66c6b7ac7b6f63ec37eb5d62c8d；Host 35848 / desktop 42496。
- 边界：仅 source_range 元数据（TimeInterval）调整；不含实际媒体解码裁切、旁白/字幕资产绑定、拖拽移动、primary scene clip 时间编辑。

## 2026-12-22 实现：R4-UI-16c 时间轴轨道静音/锁定 flags
- 合同/core（协议 15→16）：新增 CompositionCommand::SetTrackFlags{track_id,muted,locked}；支持 primary 或普通 track；不因 locked 拒绝（保证可解锁）；只改 flags、不动 items；project_root-only classify。
- 前端：requestSetTrackFlags boolean 校验；candidate-controller clipTrackMuted/clipTrackLocked + setter + previewTrackFlags（track-flags）；syncClipTiming 从 selected track 读 flags；timeline-inspector 静音/锁定 CheckBox、预览轨道属性按钮、flags diff；app timing 注入 flags 与回调；i18n 中英钥匙。
- 测试：core SetTrackFlags toggles mute/lock without item change（含锁定可解锁和 primary）；Node builder/candidate/inspector/app 新增 flags preview 断言；Node 194 passed / 0 failed。
- 真机：验收副本 rev3（flags false）→勾选静音/锁定→预览 diff“轨道属性：静音 关 → 开 · 锁定 关 → 开”→候选影响1对象·2场景·0警告→采用→Rev4（CLI muted=true locked=true，start=1500 dur=2250 source_range=250..1750 未变）→取消锁定→预览 diff“静音 开 → 开 · 锁定 开 → 关”→采用→Rev5（CLI muted=true locked=false，items 未变，head/aggregate=5）。
- 构建：app bins 13m12s、desktop 14m02s；zip 25,993,014 字节 SHA-256 3fe1a0fe37f095305cc4d817fbf772b8ba2f9135cdec72e3057b4cf7a1224b57；Host 37044 / desktop 26340。
- 边界：demo workspace 的 assets/project assets 均为空，所以旁白/字幕资产绑定仍未实现；本轮只 track 静音/锁定 flags。

## 2026-12-22 实现：R4-UI-16d 时间轴轨道增删（空的 audio/caption 轨道）
- 合同/core（协议 16→17）：新增 CompositionCommand::AddTrack{track} 与 RemoveTrack{track_id}；Add 拒绝重复 id（AlreadyExists），Remove 拒绝 missing/locked；只改 tracks，旧 Revision 不变；project_root-only。
- 前端：preview-requests.requestAddTrack（audio|caption、空 items、boolean flags、整数 z_order）及 requestRemoveTrack；candidate-controller previewAddTrack（requestNonce 稳定 track-id、z_order=max+1）与 previewRemoveTrack（previewKind add-track/remove-track）；timeline-inspector 缺失 audio/caption 时显示添加按钮，每条 track 显示“删除轨道 {id}”（locked disabled）；app 注入回调；i18n。
- 测试：core AddTrack/RemoveTrack（成功、重复、删除、缺失、锁轨拒绝、旧 comp 不变）；Node builder/candidate/inspector + app 级 add_track/remove_track preview 断言；Node 197 passed / 0 failed；Rust 387 passed / 2 ignored / 0 failed。
- 真机：验收副本 Rev5（只有 audio track）→添加字幕轨→候选采用→Rev6（CLI tracks=2: audio,caption；时间轴字幕轨“该轨暂无片段”）；点击删除轨道→候选采用→Rev7（CLI tracks=1 audio；字幕提示恢复），audio flags muted=true locked=false、start/duration/source_range 未变。
- 构建：app bins 日志 67m31s（系统休眠/时钟跳跃）、desktop16m31s；zip 26,048,080 字节 SHA-256 a6ad38d1e6bd353bc15634039ba52c8fbb202c1684191d0f50fa7d97b51726ce；Host 45040 / desktop 41820。
- 边界：仅增删空轨道，不含旁白/字幕 asset 绑定或轨道项新增；workspace assets/project_assets 仍为空。

## 2026-12-22 实现：R4-UI-16e AddTrackItem 素材绑定合同与时间轴绑定 UI
- 合同/core（协议17→18）：新增 CompositionCommand::AddTrackItem{track_id,item}；仅向现有非 primary track 添加，缺失 NotFound、锁轨 ValidationFailed、重复 item id AlreadyExists、duration>0/start 校验；AssetRef 仍由既有 validate_composition_asset_usability 校验权限；project_root-only；command_asset_refs 增 AddTrack/AddTrackItem 资产引用采集。
- 前端：requestAddTrackItem 校验 track/item/source/start/duration；candidate-controller previewBindTrackItem(trackId,asset) 生成 requestNonce clip-id、AssetRef source、0–5s 默认片段，previewKind add-track-item；app 在 changeView/switchProject 时若 libraryState idle 则 loadLibrary，按 projectAssets refs ∩ library 过滤 audio/* 与 text/* 等 caption assets；timeline-inspector 为现有 audio/caption track 显示“绑定旁白素材/字幕素材”与真实候选按钮，无候选显示空态。
- 测试：core AddTrackItem（asset 绑定、command_asset_refs、重复、缺失、锁轨、零时长）；Node request builder、candidate previewBindTrackItem、inspector 绑定/空态、app 级 library→Bind narration.wav→add_track_item preview；Node 201 passed / 0 failed；Rust 388 passed / 2 ignored / 0 failed。
- 真机：验收副本 Rev7 时间轴显示“绑定旁白素材 / 将添加为 0–5 秒片段… / 暂无可绑定的旁白/音频素材；请先在素材库导入并授权。”，没有可点击假候选（workspace assets/project_assets 均为空）。真实素材绑定 GUI 流程无法执行，等待素材导入/授权后补验。
- 构建：app bins15m59s、desktop16m23s；zip 26,080,044 字节 SHA-256 d39951c71c5d9588c114d52da8ffa24471d1fa705ebe04e86131f06e128aae62；Host 54252 / desktop 19480。

## 2026-12-22 实现：R4-UI-16f RemoveTrackItem
- 合同/core（协议18→19）：新增 CompositionCommand::RemoveTrackItem{track_id,item_id}；缺失 track/item NotFound、锁轨 ValidationFailed；仅移除非 primary 轨道中指定 item，其他 items/旧 Revision 不变；project_root-only。
- 前端：requestRemoveTrackItem、candidate previewRemoveTrackItem（remove-track-item）、timeline-inspector 选中 clip 时“移除所选片段”按钮，app 注入回调；i18n。
- 测试：core remove 成功/旧 comp/缺失 item/track/锁轨；Node builder/candidate/inspector/app remove_track_item preview。Node 204 passed / 0 failed；Rust 389 passed / 2 ignored / 0 failed。
- 真机：CLI fork 原验收副本 Rev7 为 r4-timeline-remove-acceptance Rev1（含 acceptance-clip）；真机选 clip→移除所选片段→候选采用→Rev2，轨道 audio 仍 1 条 items=0，时间轴“该轨暂无片段”，选中恢复未选择；CLI 核对 fork Rev1 items1、Rev2 items0、原 Rev7 仍 items1。
- 构建：app bins15m12s、desktop16m29s；zip 26,098,345 字节 SHA-256 9d7c32cb79dad7b8d2b6a93495e77dc1e65ff5d7f0d03e9ef6bbacc3eaf1a20b；Host 48124 / desktop 23396。

## 2026-12-22 实现：R4-UI-16g clip 拖拽移动（草稿 → Preview timing → 采用）
- timeline.mjs：draftClip 覆盖渲染位置；pointerdown 读取 lane 宽度，pointermove 按 dx/width*span 秒换算、clamp 0..(span-duration)，仅更新本地节点位置；pointerup 才 onMoveClip，pointercancel 回退；拖动后 suppress 后续 click，避免覆盖 drag draft。
- app：传入 draftClip（基于 candidate.clipStart 与 clip 选区）及 onMoveClip（选中 clip→syncClipTiming→setClipStart→render，不直接写 Revision）；i18n 拖动 helpText；CSS cursor grab/touch-action none。
- 测试：timeline 拖动单测（400px lane/5s span/dx120→1.5s，draftClip 左 30%）；app timing 测试（500px/dx150→1.5s，草稿输入/标签/位置更新，Preview timing 仍发 set_track_item_timing）。Node 205 passed / 0 failed；Rust 无改动（上轮全量 389 passed / 2 ignored）。
- 真机：fork r4-timeline-drag-acceptance Rev1（start 1500）；ScrollIntoView 后窗口 relative 拖拽 +81px 约+0.5s→起始秒 1.5→2、clip 标签 2.0s 起、仍 Revision1；预览显示“时间调整：起始 1.5 → 2 秒 · 时长 2.25 → 2.25 秒”；采用→Rev2；CLI start=2000，duration/source_range/flags 未变，原 Rev7 仍 start=1500。
- 构建：app bins0.68s（无 Rust 重编）、desktop5m09s；zip 26,100,315 字节 SHA-256 06a14e816169804815f87eb3ad8f3046131253c3ed2c9315ec75a2d163efe438；Host 54560 / desktop 11156。
- 仍属草稿交互：拖拽松手后不自动提交，必须 Preview timing→候选采用；无键盘拖动替代。

## 2026-12-22 实现：R4-UI-16h 时间轴 clip 键盘微调（←/→）
- timeline clip 加 markFocusable（data-focus-key=timeline.clip.{track}.{clip}）、aria-keyshortcuts；ArrowLeft/Right 以 0.1s（Shift 0.5s）修改草稿 start，按 span-duration clamp 后调用同一 onMoveClip；app 传 markFocusable 保持重渲染后 focus。
- 测试：timeline 键盘单测（focus key、shortcuts、0.1/0.5、clamp 不派发、其他键忽略）+ app 拖拽后 Right→1.6 focus 保持→Left→1.5 集成；Node 206 passed / 0 failed；Rust 无改动 389 passed / 2 ignored。
- 真机：fork r4-timeline-drag-acceptance Rev2 start=2000；ScrollIntoView→click 聚焦 clip→Right→2.1（Button focused 保持）→Shift+Right→2.6→Left→2.5→预览“起始 2 → 2.5 秒”→采用→Rev3；CLI start=2500，duration=2250/source_range=250..1750/flags 未变；Rev2 与原 Rev7 未变。
- 构建：app bins0.26s（无 Rust 重编）、desktop5m13s；zip 26,101,101 字节 SHA-256 05abefd89a24b558772cbd67152887c5913e61a3e02924f25c6dfaf7bc4e6649；Host 56052 / desktop 49676。

## 2026-12-22 实现：R4-UI-19a 时间轴逆命令栈 Undo / Redo（会话内）
- history-commands.mjs：inverseTimelineCommands 覆盖 set_track_item_timing、set_track_item_source_range、set_track_flags、add_track、remove_track、add_track_item、remove_track_item；仅单命令且原目标存在才生成逆命令。
- candidate-controller：保存 preview request/逆命令；adopt 成功维护 session-only undo/redo 栈（普通 adopt 清 redo、不可逆 adopt 清双栈、afterRevisionId 不匹配禁用、切项目清栈）；undoLast/redoLast 通过 requestCommandsPreview→previewChange→adoptProposal 创建新 Revision。
- projectbar：顶部 ↶/↷ 按钮（aria-label 撤销/重做、disabled/title 提示）；app 传 candidate.canUndo/canRedo/onUndo/onRedo。
- 修复：Undo/Redo 后 Spinner 草稿滞后一拍；syncClipTiming 增加 revisionId，app 传已加载 revisionController.revision.revision_id（而非先变但内容未 reload 的 context.revisionId），新 revision 加载后重同步。
- 测试：history-commands 3；candidate undo→redo、不可逆 adopt 清栈、revision-aware sync；projectbar 按钮。Node 213 passed / 0 failed；Rust 389 passed / 2 ignored（未改 Rust）。
- 真机：Rev4 2.6→Undo Rev5 2.5→Redo Rev6 2.6；修复 sync 后重启 Rev8 2.6→Right2.7→Rev9→Undo Rev10（Spinner/标签2.6）→Redo Rev11（2.7）；CLI Rev9 2700/Rev10 2600/Rev11 2700，其余时点/片源范围/flags 未变，head=aggregate=11。
- 最终 build：app bins0.76s、desktop6m10s；zip 26,103,668 字节 SHA-256 57c5faec4b9770a8debb4e1cde295649c59ed8398fb6a730bf6d02465a6a7d28；Host 51488 / desktop 48756。
- 边界：栈仅客户端会话内，重启清空；仅7类时间轴命令；无 Ctrl+Z 快捷键；undo/redo 仍写新 Revision、不删除历史；不属于完整 R4-UI-19。

## 2026-12-23 扩展：R4-UI-19b 场景/图层/动画 Undo/Redo（共16类可逆命令）
- history-commands：新增 9 类逆命令：set_layer_text、set_scene_duration(fixed)、add_layer、remove_layer、set_layer_opacity、set_layer_transform、add_animation、remove_animation、set_primary_placement；auto duration/缺失目标/多命令/未知仍返回 null 并清栈。
- 修复同类滞后：syncDefaults 接 revisionId（loaded revision）；inspector-defaults 增 revisionChanged 强制重读同 scene/layer 的 duration/opacity/transform/text；app 传 revisionController.revision.revision_id；切项目重置 inspectorRevisionId。
- 测试：history-commands 新2项、inspector-defaults revisionChanged；Node 216 passed / 0 failed；Rust 无改动 389 passed / 2 ignored。
- 真机：fork r4-timeline-drag-acceptance Rev11，动画编辑 scene1 duration=5→输入6→预演 diff `时长差异：5 秒 → 6 秒`→采用 Rev12→Undo Rev13（Spinner/列表 5）→Redo Rev14（Spinner 6）；CLI 核对 Rev11 5、Rev12 6、Rev13 5、Rev14 6，scene2/track items 未变，head=14。
- 最终 build：app bins0.47s、desktop2m58s；zip 26,104,782 字节 SHA-256 c2edeea0145f3b80c35d025056acffd6b56b525012531d267e77bce04f216f4b；Host 24660 / desktop 52392。
- 仍限会话内栈、无键盘 Undo 快捷键；不支持 add_scene/remove_scene 等复杂命令。

## 2026-12-23 收尾：R4-UI-19c Undo/Redo 快捷键、add_scene 逆命令与多步栈修复
- app keydown：Ctrl/Cmd+Z Undo，Ctrl/Cmd+Shift+Z 与 Ctrl+Y Redo；input/textarea/select/contenteditable 内不拦截原生文本撤销；projectbar 按钮 aria-keyshortcuts。
- history-commands：add_scene（含 sequential placement 双命令批）→remove_scene，单 add_scene→remove_scene；空 fixed remove_scene→add_scene+set_primary_placement；有图层/动画返回 null。
- 多步 Undo/Redo 修复：每次 undo/redo 成功后同步更新 undoStack 与 redoStack 栈顶 afterRevisionId 为新 Revision，连续撤销/重做不被旧 Revision 期望阻断。
- 测试：candidate undo 扩展多步（2.5→undo2.0→undo1.5→redo2.0→redo2.5）；app 快捷键（input 不触发、Ctrl+Z/Ctrl+Y/Ctrl+Z/Ctrl+Shift+Z）；history add_scene/remove_scene。Node 218 passed / 0 failed；Rust 无改动 389 passed / 2 ignored。
- 真机：Rev15→Ctrl+Z Rev16 duration6→Ctrl+Y Rev17 7→Ctrl+Z Rev18 6→Ctrl+Shift+Z Rev19 7；Spinner focused 时 Ctrl+Z 被忽略（Rev21 不变）。Rev22 add scene→Ctrl+Z Rev23 移除；修多步 bug 后 Rev23→24 duration8→25 添加 scene→Ctrl+Z Rev26（3→2 scenes，撤销仍 enabled）→Ctrl+Z Rev27（duration8→7）。CLI 确认，head=27。
- 最终 build：app bins0.11s、desktop3m50s；zip 26,105,283 字节 SHA-256 c4d7e3c6bec29e064b095e978f40dfae7b3c350d7e3d81886868c76a391014a1；Host 55164 / desktop 2564。
- 仍为会话内栈；非空 remove_scene 以及场景/图层/动画之外命令未覆盖。

## 2026-12-23 收尾：R4-UI-19d remove_scene（含 layers/animations）完整恢复
- history-commands：remove_scene(fixed) 逆命令由“仅空 scene”扩展为完整恢复批次：add_scene(原 duration)→add_layer 原顺序→add_animation→set_primary_placement 原 placement。RemoveScene 已被锁/组件/轨道引用阻止，无需复原这些。
- 测试：history-commands 覆盖非空 scene 的完整逆命令列表（layer/animation/placement），Node 218 passed / 0 failed；Rust 无改动 389 passed / 2 ignored。
- 真机 protocol19 fork r4-remove-scene-undo-acceptance（复制自 Rev27）：删除原 scene1 被“被 audio track item 引用”保护拒绝（正确）；新建 untracked scene `scene-1797970225951-1`（Rev2）→添加文本层（Rev3，layer-1797970237899-3，文本“新文本”）→删除选中场景（Rev4，3→2 scenes）→顶部 Undo（Rev5，2→3 scenes）。CLI 对照 Rev3/Rev5 的 scene JSON 完全相同、placement 相同，layer 内容恢复；head rev-c2ec35622c31-5，aggregate 5。
- 最终 build：app bins0.42s、desktop4m32s；zip 26,105,133 字节 SHA-256 be8a28b2839b74a8c2e0678a1cce38a247f9b80b5c85a1c8e519e170041f0c95；Host 23460 / desktop 34924。
- 仍为 session-only undo/redo 栈，非全部 CompositionCommand 覆盖。

## 2026-12-23 实现：R4-UI-19e Undo/Redo 本地持久化与重启 hydration
- 新增 edit-history-session.mjs：按 workspace/actor/project 存 version1 `{undo,redo}` 栈（最多20，命令数组形状校验，损坏数据返回空）；仍是非权威客户端提示，所有回放走 Host preview_change/adopt_proposal。
- candidate：loadHistory/saveHistory 注入；adopt/undo/redo 后持久化；hydrateHistory(projectId,revisionId) 仅在两栈非空栈顶 afterRevisionId 均等于当前 Revision 时恢复，不匹配写回空栈；切项目清 hydration 标记；app render 调用并在候选控制器注入读写。
- 测试：edit-history-session 2；candidate persist/hydrate；app 跨重启 hydration。Node 222 passed / 0 failed；Rust 无改动 389 passed / 2 ignored。
- 真机两次重启：fork r4-remove-scene-undo-acceptance Rev5 dur7→dur8 采用 Rev6→Undo enabled→停止 Host/desktop 同 workspace 重启→恢复 Rev6 后 Undo 自动 enabled→Undo Rev7/dur7→再次重启→Redo 自动 enabled→Redo Rev8/dur8；CLI 验证 head/aggregate=8，Rev5 7/Rev6 8/Rev7 7/Rev8 8。
- 最终 build：app bins1.03s、desktop3m23s；zip 26,107,086 字节 SHA-256 76b9f5651bd2a3b572d999c62e997a33c84a741ea6a4c7fbdc610d287021fecf；Host 39084 / desktop 52820。

## 2026-12-23 收尾：R4-UI-19f 剩余非组件命令逆覆盖
- history-commands 新增 4 类逆命令：set_canvas←原 canvas；set_layer_asset←原 image layer asset；add_manual_lock↔remove_manual_lock（原 lock 匹配）。至此所有 22 类非组件 CompositionCommand 都有逆命令生成；组件实例类命令仍未覆盖并清栈。
- 测试：history-commands 新增 1 个测试含 4 类逆命令与 missing lock null；Node 223 passed / 0 failed；Rust 无改动 389 passed / 2 ignored。
- 真机：protocol19 fork r4-remove-scene-undo-acceptance 候选高级命令 JSON 设 set_canvas 1280×720→预览改动（影响1对象·3场景·0警告）→采用 Rev9（画面规格1280×720）→Undo Rev10（1920×1080）→Redo Rev11（1280×720）；CLI 确认 Rev8/9/10/11 canvas、scenes=3、tracks=1 未变，head=11。
- 最终 build：app bins0.61s、desktop3m02s；zip 26,107,088 字节 SHA-256 90b67d51af780bedfcc3749a91a82e8f8beb2524c3ac601d45702fc64cc3d774；Host 38352 / desktop 4740。
- set_layer_asset / manual lock 没有既有 UI 入口，仅单元/逆命令测试；组件实例命令仍不支持。

## 2026-12-23 收尾：R4-UI-19g 组件属性命令逆覆盖
- history-commands 新增 8 类：set_component_slot（仅旧值存在时回 set）、set_component_data_ref（旧 AssetRef/null）、set_component_override/clear_component_override、set/clear_component_style_override、set/clear_component_animation_intent（按旧值逆为 set 或 clear）；InstantiateComponent/DetachComponent 无安全逆，返回 null。
- 测试：history-commands 组件 slot/data/override/style/intent 逆命令、缺失旧值返回 null；Node 224 passed / 0 failed；Rust 无改动 389 passed / 2 ignored。组件命令暂无 UI 入口，只做单测。
- 最终 build：app bins0.31s、desktop2m42s；zip 26,108,132 字节 SHA-256 1de40f72f6fd393919a26e4118a0cf7a0a5df30a12bfad639fb7e945265c1e92；Host 52860 / desktop 49308。

## 2026-12-23 收尾：R4-UI-19h RemoveComponentInstance / InstantiateComponent 逆命令
- 合同/core（协议19→20）：新增 CompositionCommand::RemoveComponentInstance{instance_id}；仅移除已有组件实例，缺失 NotFound、被 manual lock 引用 ValidationFailed；target 允许 project_root／instance／其 scene；旧 Revision 不变。
- history-commands：instantiate_component 逆为 remove_component_instance；DetachComponent 仍无安全逆 null。至此除 DetachComponent 外 CompositionCommand 都有逆命令或旧值逆映射。
- 测试：core roundtrip/missing/locked；history instantiate 逆命令断言。Node 224 passed / 0 failed；Rust 390 passed / 2 ignored / 0 failed。
- 真机只读：protocol20 info/desktop 正常加载 Rev11，无协议错误。组件命令无工作台 UI 入口，未做组件 GUI 操作。
- 最终 build：app bins6m54s、desktop18m34s；zip 26,131,267 字节 SHA-256 fad2215d83fea78bf362f3ae62ceb781bf96d23a394315ebf22f05ff60dc0a26；Host 37388 / desktop 42748。

## 2026-12-23 收尾：R4-UI-19i Undo/Redo 成功反馈
- app：undoWithFeedback/redoWithFeedback，顶部按钮与 Ctrl/Cmd+Z、Ctrl+Y、Ctrl/Cmd+Shift+Z 共用；成功后 feedback.set("history.undone"/"history.redone")；i18n 中英补文案。
- 修复真机 toast 不显示：checksController.load 成功后原无条件 feedback.clear；现仅在 feedback.message 为 checks.notRun/checks.detailFailed 时清除自己的错误，保留无关 toast。
- 测试：checks controller feedback 回归（保留 history.undone、清 checks.notRun）；app 快捷键测试断言 undone/redone toast。Node 225 passed / 0 failed；Rust 无改动 390 passed / 2 ignored。
- 真机 protocol20：fork r4-remove-scene-undo-acceptance Rev14 点击 Undo→Rev15，1 秒后仍显示“已撤销一步；已生成新版本。”；点击 Redo→Rev16，1 秒后显示“已重做一步；已生成新版本。”；CLI head=16，Rev14/15/16 canvas1920×1080 scenes3。
- 最终 build：app bins0.56s、desktop4m57s；zip 26,131,555 字节 SHA-256 f957ea35f2ce62400e6338233f2c8d89c0356552357188dc709426c0483a4179；Host 47932 / desktop 30836。

## 2026-12-23 R4-UI-17b 导出前的真实渲染阻塞警告
- 现象：含 audio track 的 fork Rev16 执行 autov render 被 M0 2D renderer 拒绝（只支持 primary scene track）。
- export-panel 增 trackCount（app 从当前 revision.composition.tracks.length 传入）；>0 时显示“当前 M0 2D renderer 尚不支持旁白/字幕/叠加等非 primary 轨道（此 Revision 有 {count} 条）。直接导出会在渲染阶段失败；请移除轨道后再导出或等待 renderer 支持。”；i18n 中英。
- 测试：export-panel `trackCount=2` 出警告并带 count，`0` 不出；Node 226 passed / 0 failed；Rust 无改动 390 passed / 2 ignored。
- 真机 protocol20 fork r4-remove-scene-undo-acceptance Rev16 顶部“导出”打开抽屉后显示该警告，计数1，与 render smoke terminal_reason 一致。
- 最终 build：app bins0.60s、desktop5m38s；zip 26,132,393 字节 SHA-256 e5fe69b35faa81e364156b15ab7f544f4c004ff50ea253df67c91fa78e5da935；Host 22760 / desktop 3612。

## 2026-12-23 V096-T05 视图切换指纹测试
- app.test 复用 view-switch 测试：读取 Host revision composition 的 canonical JSON（JSON.stringify）SHA-256；四视图切换与选区变化后对比哈希一致，getRevision 只多一次主动复核读取，previewChange/adoptProposal 零调用，revisionId 仍 r7。仅自动化证据，不宣称 T05 全量通过。

## 2026-12-23 R4-UI-17c 允许 muted audio / 空轨道渲染
- renderer validate_spec：空轨道和 muted Audio 轨道不阻塞；active unsupported tracks = 有 items 且非（Audio && muted）；overlay/caption 与非静音 audio 仍 UnsupportedOperation。error details 增 unsupported_track_count。
- Skia 集成测试：muted audio 渲染成功、rect 像素正确；改成未静音必须拒绝。工作台 countUnsupportedRenderTracks helper + 测试：muted audio/空轨道不计，未静音 audio/caption 计；export-panel 警告改用 helper 计数，i18n 文案改“叠加/字幕/未静音音频”。
- 真实渲染：fork r4-remove-scene-undo-acceptance Rev16（2 个 Microsoft YaHei 文本层 + muted audio）autov render --fps30 --font Microsoft YaHei=msyh.ttc --key r4-muted-audio-render-v2 → job-76d1f28c7eb6dc1d88423053 succeeded 2/2，artifact-416c71862e89370f323f188c video/mp4 16104 bytes hash 845f34120dd90503a43d891d56a547cc029df71bd37061f7a251cbc5c56ec99b；ffprobe h264 1920x1080 30/1 10.000s 300 frames，无音频流；文件 hash 一致。
- 真机 protocol20 Rev16 打开“导出”：旧 non-primary track 警告不再出现，准备导出可见。
- 测试：Node 227 passed / 0 failed；Rust 391 passed / 2 ignored / 0 failed；OpenSpec 8 passed。最终 app bins5m43s、desktop6m53s；zip 26,133,554 字节 SHA-256 e4c442759edc18f829476f1c0e742dced164b7b306df01066e559bb08692c29f；Host 53680 / desktop 39328。

## 2026-12-23 V096-T05 四视图×layer 失效矩阵测试
- 新增测试遍历 brief/storyboard/animation/timeline：选中 layer-1→加载删除该 layer 的 r2→四视图均回退 scene-1、提示 target missing、view 不变、previewChange/adoptProposal 零调用。Node 228 passed；其他失效类型仅 selection-recovery 单测，不宣称 T05 全量通过。

## 2026-12-23 V096-T05 全矩阵通过、15.3 勾选
- 新增 app 测试四视图×{scene 缺失、object 所属 scene 缺失、clip 缺失、none}：回退、提示、view 保持、零写调用；与指纹不变量/迟到隔离/既有真实 GUI 证据合并，T05 通过，15.3 勾选。Node 229 passed / 0 failed；其他 T01–T04、T06–T08 未整体通过。

## 2026-12-23 交付审阅授权错误提示
- delivery-review-controller 捕获 `authorization_required` → state `approvalRequired`；delivery-detail/i18n 显示 trusted local approval 指引（`autov-approve acceptance-review --job … --actor … --decision accept|reject`，终端 CONFIRM）。测试覆盖该错误分类。真机点击“接受交付”显示新提示，报告仍 pending。
- 真实 E2E：Rev16 export prepare/confirm 成功 binding-ce72…；真实 job-76d1… acceptance create → technical passed、delivery ready_for_review。工作台不能代替批准；T08 未整体通过。
- 最终 app bins1m39s、desktop4m36s；zip 26,134,191 字节 SHA-256 a969bc5c14dc9d00602e6f718ec05ccdd70c4cfe39041e342021df2531bf4b2f；Host 35548 / desktop 7196。

## 2026-12-23 R4-UI-20a 壳层/尺寸 token
- root workbench-mode；新增 shell 变量与视口锁定规则；三栏 216/326，1450→180/300，1120→160/280；<900 旧路径不变。
- app tests 增公共页/工作台 root class 断言。Node 229 passed / Rust 391。真实 UIA bounds：CSS1280×820 下 brand50/rail66/status28/左180/右300；1086→左160；960×640 仍贴底但顶栏换行（20b）。desktop4m37s，zip 26,134,916 bytes SHA-256 a6608448e3eaaaefc2a9c43f01cff2911795c7cbe6d9740d34ccfa16a700eda0；Host36696/desktop46568。

## 2026-12-23 R4-UI-20b 顶栏 mode-pills 与紧凑图标按钮
- view-tabs 改圆角 mode-pills（保留 class/aria）；projectbar nowrap；actions 分组；checks/candidates/export/assistant/left-toggle 加 data-icon+aria-label+title+CSS mask；≤1360 只显示 32×32 图标。Node 229/OpenSpec8. 实测1280 CSS 0 action 48px physical，960 CSS 顶栏单行且最右右界1466<1490；恢复窗口。desktop5m11s，zip 26,135,597 bytes SHA-256 3ed135cc573cb44cf4cc79a7780a86db6ec71179d0bbd6765a294432d53cad5b；Host35520/desktop55644。

## 2026-12-23 R4-UI-20c 左栏信息架构
- workspaceUi leftTab；左栏 header 结构/草稿 tabs + 折叠；真实 scene→layer 树（类型/选中/issue 徽标）；草稿 textarea 移入草稿 tab；projectbar 仅在收起时显示“显示左栏”。Node 230 passed；真实 CUA 验证 tabs/层树/折叠恢复。desktop5m03s zip 26,137,890 bytes SHA-256 7ca8de3500bd1cadf662e91e92f766bc0042f979f088b562ec815f8b326ddf6c；Host53644/desktop50148。

## 2026-12-23 R4-UI-20d 舞台/预览状态
- revisionController state idle/loading/ready/failed；stage preview-status（approx/loading/failed/noScene/unsupportedTracks），loading/failed overlay，unsupported 非阻塞 warning，保留选区编辑；container-type:size + 980px 画布自适应。Node231 passed。真机 Rev16 显示“已采用版本 · 编辑近似预览”。desktop4m25s zip 26,138,396 bytes SHA-256 aed87e368c130b604ef441887118e66d2c20eb9eeb0148429c6f4cc95f079246；Host55512/desktop45856。

## 2026-12-23 R4-UI-20e 分镜16:9 shot cards
- script-workspace 用真实 layer 数据生成 scene-shot-thumb 16:9 预视；卡片含镜头编号/时长/图层/口播/问题徽标；布局上方网格下方详情；修复 flex align-items 后 1280 CSS 3列、279 CSS 卡宽。Node232 passed，真机镜头2点选选中。desktop5m08s zip 26,139,198 bytes SHA-256 99a37d3505a6e2a7e2999010a9a75f894d0f9493c943447df6176f633b0a253a；Host50500/desktop12152。

## 2026-12-23 R4-UI-20f Inspector 统一视觉语法
- 右栏 inspector-head（kicker 当前编辑、panel.view、当前选区摘要）+ inspector-body 独立滚动；section 间距/summary 双列/字段/主操作统一。Node232 passed；真机 Rev16 显示“当前编辑 / 镜头编辑”，body 原镜头详情仍在。desktop4m48s zip 26,139,758 bytes SHA-256 90d88403bda985a6c80cbbe0104e6f3b59c01669719c3378dad4783323f6a66e；Host13916/desktop21028。

## 2026-12-23 R4-UI-20g 时间轴视觉对齐
- timelineCollapsed 状态；折叠按钮/aria-expanded；185px/34px 高度；79px label；type semantic colors；data-track-kind/data-selected。Node233 passed；真机时间轴 Collapse/Expand 验证。desktop6m16s zip 26,140,369 bytes SHA-256 b9f047e11ae29153277065703d4b0848404c0721331240c1ca777e8625bebfb7；Host37048/desktop3736。

## 2026-12-23 R4-UI-20h 公共页面视觉
- home-hero、project-card 首字封面、asset-visual 类型块、page-summary/状态徽标。Node234 passed；真机 hero、交付/任务摘要验证；素材0条仅单测。desktop6m02s zip 26,142,354 bytes SHA-256 d922760c98fdf65518b5e067ff5ea70fffd79cdd8448e094bfe7e1c316d02ebd；Host33096/desktop21092。

## 2026-12-23 R4-UI-20i 设置页密度
- settings-grid 4 cards；语言/隐私/恢复副本/AI 分区；setting-switch；primary保存。Node234 passed；真机设置页 ComboBox/CheckBox/保存可见。desktop5m34s zip 26,143,005 bytes SHA-256 204c81450bc368388a352446d77bbe38d3b5be6045d6367c1395b80f3faf8646；Host23716/desktop50720。

## 2026-12-23 R4-UI-20j 主题/专家模式/浮层
- ui-preferences localStorage；header 主题/专家 toggle；body.light/body.expert；candidate advanced expert-only；tool-drawer sticky；reduced motion。Node237 passed；真机切换/持久化/恢复默认验证。desktop5m54s zip 26,146,720 bytes SHA-256 383f9904bf88e8cf00ece9e9a6274fa531b3f9cc06444d074f76fc0e087e7d2e；Host40892/desktop44196。

## 2026-12-23 D1–D6 UI viewport baseline
- 新增 scripts/capture-ui-baseline.mjs（CDP Desktop/Mobile preset, screenshot+manifest）。在当前 83b82f4 / 工作台时间轴 / dark / standard / Rev16 捕获 D1–D6 PNG；6档全部 overflow.x/y=false。manifest + report: reports/S1-2026-12-23-v096-r4-ui-viewport-baseline.md。仅单视图基线；M预设未跑。

## 2026-12-23 M1–M3 mobile baseline + single-column recovery
- M2/M3 横向溢出552修复：CSS 末尾 ≤900 单列/rails/stack；修复后 overflow.x=false M1/M2/M3；stage760×237/382×206/352×206；desktop2m52s zip26,146,975 SHA-256 3f3a1b6e488dbc621a831d9bb17e12d3d9f7fa0884d14be9a57a942123998a25；Host18980/desktop2556。mobile 基线 reports/ui-baselines/2026-12-23-r4-workbench-mobile。

## 2026-12-23 desktop screenshot matrix
- capture-ui-baseline 支持 --states all；10 状态×D1–D6=60 PNG，0 overflow，dark/standard Rev16；manifest+报告 reports/S1-2026-12-23-v096-r4-ui-desktop-matrix.md。旧 timeline 基线5档字节一致，D4 34像素微差。

## 2026-12-23 supplemental variants
- capture-ui-baseline --states variants：light-timeline/light-home/expert-candidate/assistant-open/focus-theme/hover-project × D1–D6=36 PNG，0 overflow；状态验证与自动恢复。报告 reports/S1-2026-12-23-v096-r4-ui-desktop-variants.md；sourceCommit 04a0e9c + dirty harness。

## 2026-12-23 overlay screenshot states
- harness --states overlays: checks-open/export-open/project-menu-open × D1–D6=18 PNG，0 overflow；checks真实2问题，export drawer，menu Escape关闭，恢复baseline。报告 reports/S1-2026-12-23-v096-r4-ui-desktop-overlays.md。

## 2026-12-23 fault state screenshots
- capture-ui-fault-bridge.js 注入 __AUTOV_HOST__ Proxy，reload 后捕获 项目数据读取失败+重试（D1–D6 6 PNG，0 overflow）；finally removeScript/reload，恢复时间轴。证据 reports/ui-baselines/2026-12-23-r4-desktop-faults/；报告 reports/S1-2026-12-23-v096-r4-ui-desktop-faults.md。

## 2026-12-23 export prepare failure screenshot
- capture-ui-fault-export.mjs 在 callbacks.set 注册 error callback 时立即 reject export.prepare → 真实 feedback-toast “操作失败，请根据错误详情重试”。D1–D6 6 PNG（852,416 bytes），0 overflow；finally reload 恢复时间轴/dark/standard/结构。报告 reports/S1-2026-12-23-v096-r4-ui-desktop-fault-export.md。非 CAS 冲突。

## 2026-12-23 accessibility audit & fixes
- axe-core4.10.2 D4 19: before 18 states/41 violations -> after 0; M2 10 ->0. Fixes role=main/aria labels/aria-level/tool-drawer div/contrast. Incomplete 23/14 pending manual. Build c2cbf78e desktop2m01s zip26,147,672; Host29304/desktop55588. Report reports/S1-2026-12-23-v096-r4-ui-accessibility-audit.md.

## 2026-12-23 post-a11y baseline refresh
- Refreshed after 3b86d79: 135 PNG across 7 sets; 87 changed/48 same/0 missing; manifests sourceCommit 3b86d79 (sourceDirty due rewritten screenshots). See reports/S1-2026-12-23-v096-r4-ui-baseline-refresh.md. Build c2cbf78e/Host29304/desktop55588.

## 2026-12-23 axe incomplete review
- filter-bar role=group fixes aria-prohibited-attr; D4/M2 incomplete 23/14→19/10 (all color-contrast); violations remain0. Build 6fa92df7 desktop4m51s zip26,147,662; Host36740/desktop976. See reports/S1-2026-12-23-v096-r4-ui-accessibility-incomplete-review.md.

## 2026-12-23 manual contrast review
- light storyboard shot-empty 2.42–2.79 → #b0b9c9 7.54–8.68; variants +light-storyboard/light-animation → 8/48; D4 variants axe 0 violations. Build bf51273d desktop5m25s zip26,147,656; Host43680/desktop36416. See reports/S1-2026-12-23-v096-r4-ui-accessibility-manual-contrast.md.

## 2026-12-23 M2 jobs row fix
- delivery-row ≤700 single column; h3 0→180×19, detail 21×136→99×35; M2 axe still 0 violations, incomplete nodes162→157 (unable4/obscured1 jobs gone). Build 3ca1e268 desktop5m33s zip26,147,474 Host51976/desktop43124.

## 2026-12-23 mobile bottom nav
- ≤900 rail fixed bottom 7 equal grid, active top indicator, safe-area, shell padding62, toast bottom72. M2 rail382×57, top787 bottom844, no x overflow; M1–M3 axe 0 violations. M1–M3 baseline refreshed. Build bd8871d1 desktop5m11s zip26,147,693 Host35984/desktop47972. See reports/S1-2026-12-23-v096-r4-ui-mobile-bottom-nav.md.

## 2026-12-23 D6 desktop short-height stage density
- ≤700px height & ≥901 width: hide nonessential stage.note; D6 timeline174→215, animation359→400; D1–D5 unchanged; all0 overflow. Build786e68de desktop4m55s zip26,147,358 Host19724/desktop48264. All desktop baselines refreshed. See reports/S1-2026-12-23-v096-r4-ui-desktop-d6-density.md.

## 2026-12-23 R4-UI-24 projects list/card toggle
- projectOps viewMode grid/list; accessible toggle role=group + aria-pressed + focus keys; same project card data. D4 11 projects switch / nav persist / no overflow; D6 list 11 no overflow; list axe 0 violations. Node238, build b6b67e73 desktop4m13s zip26,148,191 Host38328/desktop41036. Baselines re-captured at Rev21 (adopt events at 17:12). Report reports/S1-2026-12-23-v096-r4-ui-24-projects-view-toggle.md.

## 2026-12-23 R4-UI-25 job progress bars
- jobs-page native progress (max/value real total/completed_nodes; indeterminate value-less text+aria); i18n progressBarLabel; job-row fixed columns for equal 274px (D4)/240px (D6) bars. Axe0 violations, D4/D6 no overflow. Node239. Build5e864dd9 desktop5m24s zip26,149,018 Host39888/desktop46960. Matrix jobs6 substantive changes +13 small drift, state same Rev21. See reports/S1-2026-12-23-v096-r4-ui-25-jobs-progress.md.

## 2026-12-23 R4-UI-26 home goal/import entries
- home-entry-grid desktop cards: goal-first newProjectForm (custom title/label/placeholder/action, switchProject→brief) + import unavailable note/badge and only real “查看素材库” → materials. D4 no overflow, axe0 violations/1 incomplete; D6 838×140 no overflow. Node240. Variants48 axe0 violations/48 incomplete(441nodes). Build85731d63 desktop3m12s zip26,150,853 Host35048/desktop23924. matrix13/variants21 hashes changed (home substantive; non-home max diff≤4). See reports/S1-2026-12-23-v096-r4-ui-26-home-entry.md.

## 2026-12-23 R4-UI-27 contextual left pane v1
- view-specific primary tab labels/titles: brief 资料/项目资料 (goal + assets), storyboard 镜头/镜头导航 (default closed), animation 结构/场景列表 + summary(3 scenes/2 layers/0 media), timeline 轨道/轨道导航 (3 scenes,1 audio track). app passes view/tracks/projectAssets. Node241. Build d4746df1 desktop3m10s zip26,151,931 Host53172/desktop28152. All refs overflow false. axe all60 0/60rules/514nodes; variants48 0/48/441. See reports/S1-2026-12-23-v096-r4-ui-27-left-context.md.

## 2026-12-23 R4-UI-28 candidate preview card
- preview-summary builds before/after for 18 command types from preview commands + current composition; candidate cards show pending state, target, before→candidate, impact, warnings/missing, adopt/cancel/later. Later closes drawer and keeps preview, focus returns. Real storyboard text preview: 新文本→R4 UI28 预演文本; Revision21 unchanged. Node243. Axe card 0 violations/1 incomplete. Build8913abda desktop4m29s zip26,154,862 Host39216/desktop52220. Clean-restart baseline correction for storyboard left default closed. See reports/S1-2026-12-23-v096-r4-ui-28-candidate-preview.md.

## 2026-12-23 R4-UI-29 shared confirmation modal
- renderConfirmDialog: labelled role=dialog aria-modal, backdrop, cancel/confirm focus keys; remove scene opens confirmation first, preview only after confirm; inert+aria-hidden background, Tab trap, Esc precedence over candidate drawer, focus restore scene.remove; cancel/backdrop no preview; confirmed remove_scene candidate remains unadopted Revision21. Node244. D4/D6 no overflow, axe 0 violations/1 incomplete. Build d4d140b6 desktop5m23s zip26,156,939 Host10660/desktop47752. No modal-free baseline state diff. See reports/S1-2026-12-23-v096-r4-ui-29-confirm-modal.md.

## 2026-12-23 R4-UI-30 axe incomplete
- found real selected `.layer-tree-kind` contrast 4.36→6.84 (color var--sub); final all60 0 violations/60 rules/526 nodes; D4 10/78; variants48 0/48/453. decorative mark/arrow aria-hidden (screen-reader semantics; no axe count reduction). Manual gradients ratios and 5-point textarea point tests recorded; not WCAG pass. Node244. Build0910f2cf desktop6m18s zip26,157,153 Host46824/desktop19788. Matrix/variants baseline refreshed. See reports/S1-2026-12-23-v096-r4-ui-30-axe-incomplete.md.

## 2026-12-23 R4-UI-31 keyboard/AX audit
- scripts/audit-keyboard-a11y.mjs: 28 states (D4 all10 dark/light + D6 views dark/light); 906 focusables=906 real Tab stops, unreached0, focusVisibleMissing0, outlineMissing0; 934 AX interactive nodes unnamed0; all 28 have banner/navigation/main/contentinfo. No runtime fix; no rebuild. Not Narrator spoken test. See reports/S1-2026-12-23-v096-r4-ui-31-keyboard-a11y.md.

## 2026-12-23 R4-UI-32 visual diff gate
- check-ui-baseline-diff.py: noiseChannel4, maxSignificantPixels24, missing/extra/state/dimension fail, allowlist requires screenshot+reason, JSON+MD+exitcode. check-ui-visual-diff.ps1 wraps six captures. capture-ui-baseline scroll reset. Final gate 144=119same+25 noise+0 regression. selftest tiny pixel passes, 5x5 block fails, allowlist passes. Baseline refreshed. No runtime source change. See reports/S1-2026-12-23-v096-r4-ui-32-visual-diff.md.

## 2026-12-23 R4-UI-33 state panels
- state-panel shared component (loading role=status aria-busy, error role=alert, empty/info status). Public home/projects/materials/jobs/delivery and app workspace load states unified; materials/jobs no longer use empty text for failures; retry callbacks wired to real controllers. Real D4: materials empty, projects search-empty, jobs Tauri callback fault -> alert panel -> retry recovers 2 jobs. Node246. Axe all60 0viol/60/514, variants48 0/48/441. Gate after recapture current selection: 144=102same+42noise+0 regression. Build cc464b3c desktop4m14s zip26,160,397 Host2600/desktop27972. See reports/S1-2026-12-23-v096-r4-ui-33-state-panels.md.

## 2026-12-23 R4-UI-34 partial: real asset thumbnails
- assetsController loadLibrary → getAsset → representation_kind thumbnail content_hash → thumbnails map with token invalidation; image/video only. asset-card renders real img with alt when mediaUrl resolves, otherwise existing aria-hidden type tile fallback. Node248. Gate144=95same+49noise+0reg. Axe all60 0/60/514, variants48 0/48/441. Demo 0 assets → no live img; renderer scene preview still blocked. Build 5m06s zip26,162,158 SHA b8b5767d… Host25348/desktop7952. See reports/S1-2026-12-23-v096-r4-ui-34-asset-thumbnails.md.

## 2026-12-24 T03 recycle UI
- projects-page: active/archived card gets projects.recycle button -> onStateChange(project,"recycled"); recycled shows restore only; projectOps actionState maps recycled. i18n+controller tests. Node249. Real T:\ws r4-t03-recycle-ui: active->archived->recycle visible in recycle filter->restore->active; status copy correct; archived edit draft save rejected with input kept. T03 still partial (legacy migration/backup E2E not revalidated). Gate 144=110same+34noise+0reg; axe all60 0/60/504 variants48 0/48/411. Build4m56 zip26,162,690 SHA985bed7c… Host40928/desktop56548.

## 2026-12-24 T03 follow-up: read-only vs busy draft error
- drafts-controller now maps project_read_only -> drafts.errorReadOnly (not errorBusy); new zh/en copy tells archived/recycle read-only, input kept, restore/switch before save. project_busy remains errorBusy. tests updated. Node249. Live archived r4-t03-recycle-ui displayed read-only message, input retained, recovery copy shown; restored active. Build 4m53 zip26,162,937 SHA1a426d65…. See T03 recycle UI report.
