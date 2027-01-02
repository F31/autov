# 2027-01-02 剩余任务阻塞与可执行性核对

- 日期：2027-01-02
- 当前 OpenSpec：**118 / 124**（6.8、12.3、12.5、12.6、12.7、13.4 仍未完成）
- 本轮已完成并推送：10.1（`94799e29`）、10.3/10.7/12.2（`664dabf2`）

## 1. H0 无独显（6.8 / 12.3）

实际探测当前设备：

- GPU：`Intel(R) Graphics` 与 `NVIDIA GeForce RTX 5090 Laptop GPU`（HP OMEN MAX Gaming Laptop 16-ah0xxx）；
- 24 个逻辑处理器，约 32 GiB 内存。

当前设备**不是 H0 无独显设备**。6.8 的真实无独显软件路径/硬件编码能力探测，以及 12.3 的 H0 离线安装、首次成片、无独显/无 TTS/ASR/3D/生成包运行、恢复路径与真实设备指标，仍不能用本机冒充。现有验证包/软件渲染证据保留为 partial，不宣称 H0 通过。

## 2. 真实 Tauri 桌面与 CUA（12.5）

已确认：

- `target/release/autov-desktop.exe` 存在（2026-12-31 构建）；
- 桌面会话未锁定；CUA 报告 accessibility/screenRecording 可用、systemInput 可用；
- 通过 CUA 选择 `E:\projects\autov\target\release\autov-desktop.exe` 时，访问审批请求在无用户响应下超时，返回 `APP_ACCESS_TIMED_OUT`，未授权访问；用户要求继续后仅重试一次，第二次仍超时，之后按规则不再重试。

按 CUA 规则，没有绕过 CUA 审批，也没有再次重试 CUA。2027-01-02 后续改用**非 CUA 的真实 WebView2 远程调试（CDP）**，在当前代码重建的 Tauri 窗口上取得真实 DOM/WebView AX 树/截图，并完成：创建项目、添加镜头与中文/emoji 文本层候选并采用、四视图导航版本不变、真实预览 Job（1920×1080 PNG）、手工 Revision 经 Host/CLI 本地生产 5s 1920×1080 30fps H.264 MP4。真实桌面测试发现并修复两个缺陷（FPS 摘要 `[object Object]`、emoji 缺字形 fallback）。随后在真实设置页启用本地 Qwen，选中文本生成“大家好，映序 🎬”建议，采用为候选文本不改 v3；关闭 AI 后助手按钮消失、模型请求计数 3→3。另用真实设置页指向延迟 loopback 夹具（6000ms，确定性夹具而非真实模型）验证：请求在途时改稿→晚到后显示“原选中的文本、目标或版本已变化”且无建议块、改稿与 v3 保持；请求在途时切到另一项目→响应到达期间 150ms 轮询无泄露、两项目 Revision 不变、切回后无旧建议。随后在真实 Qwen 上游前仅加透明观察代理（不注入延迟、不伪造响应）补强 T06：6 次真实“改写”耗时 1.538–7.591s，真实在途改稿（1.835s，改稿后响应才到达）显示失效且无建议、真实在途换项目（2.391s，B 提前 2.277s 打开，33 次采样）0 泄露。另在真实打包桌面验证 **V096-T03 生命周期**：命名 `T03-named-v3`（`rev-fab782828b74-3`）→改稿至 v4 并保存草稿（序号 1）→恢复为 v1 副本（源 v4/命名版本/旧草稿保留；副本仅快照 1 图层、草稿与命名版本为空）→归档只读拒绝写入并保留输入→还原后本机恢复副本自动保存为序号 2→移入回收站、回收站筛选可见、还原后进行中；Host 确认源项目 3 个 Job 均 succeeded、交付/验收为 `[]`。另补强活动任务阻止回收：真实运行中 60s Production Job 下桌面点击“移入回收站”显示“项目操作失败”、卡片仍“进行中”，同一 Host 原始错误 `project_busy`；取消 Job 到 `cancelled` 后回收成功并还原回 active/v6。另补强 **V096-T05 真实桌面**：属性候选绑定原目标（关闭抽屉并把选区切到另一层后采用，Host v5 仅原目标 x=120）；对目标图层删除候选先不写入（v5/2 图层保留），采用到 v6 后仅剩另一层、检查器回退“场景时长”、提示“原选中的目标已失效，已回到可用镜头”，预览帧刷新（`55bbdd…`→`2daacd…`）、四视图 7 次切换保持 v6 且无错误；取消删除候选保持 v6/图层/预览不变；播放 tick 期间草稿框焦点保持；两次真实晚到预览竞态（A 采用后 73/91ms 观测到“正在生成”即同 tick 切到有自己真实舞台的 B，Host 预演 Job 51ms/18ms 内 `cancelled`，B 18 秒/233、238 次采样 0 泄露且只显示自己真实帧 `c96ac80a…`，切回 A 后 v8/x=24 并加载新帧）。另补强预览失败与显式重试：受控 Worker 首次调用被阻断时真实预览 Job failed、桌面显示“真实帧不可用 · 近似预览”和“重试真实帧”；移除阻断后点击重试，新 Job succeeded 并显示真实帧 `38b4a12d…`，head 保持 v8。另补强 **V096-T07 真实桌面**：真实检查快照 `v096-check-v1`（覆盖不完整、0 问题、`complete=false`/`passed=false`）；旧 v3/v5 `--revision` 查询 `stale=true` 且已执行范围 coverage=stale；真实改稿到 v4 后为当前 head 新快照；在 v4 保存草稿后改稿到 v5 出现“草稿预检问题：1 条 / `draft.base_stale`”（主计数仍 0），点“定位”提示“该检查目标无法映射到当前编辑器选区”；v5 重存草稿（seq 2）并检查/重查归零；v6 再改稿时 Host 快照 `draft_counts.warning=1`，v6 重存（seq 3）/重查归零；交付/验收始终 `[]`（检查不自动接受）。另补强 **V096-T01 真实桌面**：中文描述/中文受众、空风格/空目标时长、帧率 24、画布 3840×2160 保存得“视频目标已保存”（Host `metadata_version=4`、goal 中文原样、fps 24/1、空值缺省保存）；A 设为动画编辑+选中 `T05 第二层`+播放头 2.0s，收到回执后切 B 并强杀重启：启动回 B（v3 无 A 目标泄露），打开 A 恢复 v8/动画编辑/选中该图层/播放头 2.0s 与全部已保存表单值；再在 A 表单输入未保存中文（未点保存、无回执）后强杀重启：自动回 A，只恢复上次已提交值、未保存值不存在，Host goal/metadata_version/head 不变。另补强 **V096-T08 真实桌面+Host/CLI/MCP**：真实桌面创建 V4（加文本层 `T08 V4 专用标记`）与 V5（基线文本 X 0→500）并存草稿 `draft-a9e14bef…` seq1(base v5)；Host `export prepare` head v5/draft_count 1/requires_draft_confirmation；CLI `export confirm --revision v4 --expected-head v5 --continue-with-drafts` → 绑定 revision v4/version4/head v5/ignored_draft_ids[draft]/drafts_acknowledged true；绑定后再 prepare 仍 head v5、草稿保留；真实 `render` V4 → `job-74a63f43…` succeeded、`plan-9ee6da3d…` 合约 revision v4（base x=0）+MP4 15,595 bytes `3c0ca12f…`；V5 对照 `job-d22aed01…`/`plan-dd275afc…` 合约 revision v5（base x=500）+MP4 18,364 bytes `e4218ede…`；1.0s 帧对比 max 255、>8 差异 7,879/2,073,600 px，V4 帧 base x=0、V5 对照 x=500；MCP 为 V4 job 建 AcceptanceReport revision v4/technical passed/delivery ready_for_review/review pending；V4 checks（stale）info 1 `delivery.review_pending`，head V5 checks `delivery=not_generated`、issues `[]`、counts 0（不继承）；head 仍 v5、草稿保留；空项目真实 UI 准备显示“当前版本为空，不能导出”、点继续反馈“尚无有效内容，请先编辑并采用”且无绑定，Host confirm `validation_failed/empty_project`，delivery/jobs `[]`。边界：UI 只绑定当前 head、非 head 绑定走真实 CLI 同一 Host；首存草稿后左栏顶部摘要计数未刷新为记录的小问题。另补强 **V096-T02 真实桌面+CLI**：同 Host 两客户端同序号草稿写入仅 CLI seq2 成功（`T02 CLI 竞争稿`），桌面以仍 seq1 预期保存 `T02 桌面竞争稿` 被拒并保留输入、界面“序号冲突…未静默覆盖…刷新草稿”，Host 仅 1 份 seq2/无重复；刷新后保存为 seq3 并切项目取回；同键同参重放返回同一 seq2 回执（同 saved_at_ms/digest）、同键改 payload `idempotency_conflict`；桌面候选 x 500→600(base v5) 在外部 CLI `apply` 推进 head v6（标记层 opacity 0.9）后采用被拒（技术详情 `proposal base revision rev-…-5 is not project head rev-…-6`），徽标仍 v5、候选未采用，Host v6 基线 X=500（x=600 未部分提交）、草稿 seq3 保留；外部 head 变化不自动刷新桌面（重载后显示 v6 与旧 Revision 草稿提示）。双真实桌面窗口（两个独立 WebView2 Profile/CDP 端口、共享同一 Core Host）也补强：A 保存 seq2 成功，B 仍以 seq1 保存被拒（序号冲突、输入保留、Host 始终 1 份 A 稿），B 刷新后保存 seq3 自身文本，head 始终 v5。另补强 **V093-T02 真实 MCP/Host**：真实 autov-mcp 0.1.0 对真实 Host 返回 49 工具（全部 inputSchema object）；MCP `get_capability_disclosure` L0/L1/L2 分别仅 purpose / summary+input/output+reviewed_recipes / full_schema，旧 version/build_hash 返回“refetch the contract”错误；真实 V4 AcceptanceReport 紧凑观察 max evidence refs 0→omitted 2/truncated true/evidence refs [] 但 domain_status=ready_for_review 保留，max 2→omitted 0/evidence 2；job 观察 succeeded/omitted 1；issue 观察 stale/omitted 1；正确 scope 的详情返回完整 review_status=pending 报告与 succeeded job，错误项目 scope → “observation scope does not grant access to this subject project”，错误 workspace → “observation scope targets a different workspace”；ContextBundle 预算 300 因真实硬约束（goal 75 + revision 339 + policy 110 + 候选 10 = 534）被拒“hard constraints exceed token budget and must not be truncated”，预算 650 成功（used 534、truncated true、omitted_authorized 2、excluded_unauthorized 1、hard_constraints_preserved true，含 current-goal/current-revision/repo-policy-summary/候选硬约束）。V093-T01 语义寻址本轮通过真实 MCP/CLI 补强（真实 MCP 首次调用暴露并修复 StableTargetRef/Multiple JSON 契约缺陷；唯一/多选固定 ID、空/歧义/锁定/旧 Revision/越界/上限/Cue/Model 拒绝、显式双 ID 真实预演 2 变更对象、采用 v6、旧 v5 Plan/Revision 不重定向；工作区无已注册组件 Pack/Model 实体，真实换版报告与完整 blocking 仍不勾）；V093-T02 tool schema 因 Host 无 capability registry 快照诚实失败（未调用受信 ProbeCapabilities）；V093-T01 完整 blocking、V093-T02 剩余与 12.5 不勾。

仍未取得 CUA 点击/输入轨迹、真实中文 IME 组合输入、连续桌面录屏、完整 V096-T01–T08 正式 blocking、V093-T01/T02、E 类、生产 Agent Runtime/M1 Recipe 工具循环助手，以及 T03 的副本授权不继承/未知远端阻止误删/旧库迁移与备份恢复/真实交付不变、T05 的预览超时/媒体失败路径与人工/网络抖动晚到竞态、T07 的缺资产/撤权阻断生产与 layer 目标正向定位、T01 的磁盘满/存储失败提示与输入保留、T08 的工作台 UI 非 head 版本导出入口与草稿摘要刷新未修复、T02 的锁定/事务中断/真实回执丢失、V093-T01 完整语义寻址 blocking 与 V093-T02 tool schema/capability registry 覆盖的真实桌面证据；Workbench 目前只做导出绑定，没有界面内 StartProduction 控件。12.5 仍保持未完成，见 [真实桌面 CDP 报告](S1-2027-01-02-v096-blocking-12.5-real-desktop-cdp.md) 与 [V093-T02 MCP 报告](S1-2027-01-02-v096-blocking-12.5-v093-t02-mcp-observations.md)、[V093-T01 语义寻址报告](S1-2027-01-02-v096-blocking-12.5-v093-t01-semantic.md)。若要继续 CUA 路径，仍需用户批准 CUA 访问 Autov 桌面，或由用户本人执行需要前台/系统输入的部分。

## 3. 真实用户任务测试（12.6）

尚无真实目标用户参与（要求每个场景 A/B 至少 5 名探索用户），也没有无知识/有知识对照的真实任务数据。当前不能生成完成率、修订次数、成本、失败样本或结论；不以编码代理自测/自审冒充真实用户研究。

## 4. 资源口径与 A/B 净收益（13.4）

已有 [13.4 当前验证包测量](S1-2027-01-01-v096-resource-13.4-current-package.md)、[全进程树测量](S1-2027-01-01-v096-resource-13.4-full-process-tree.md) 与 [安装/运行时基线](S1-2026-12-31-v096-resource-13.4-install-runtime-baseline.md) 保留为 partial。它们提供当前验证包的安装/启动/probe/render 与进程树数据，但缺少：

- H0 目标设备基线；
- 真实桌面 GUI 启动/空闲/预览/取消/失败与清 OS 缓存冷启动；
- 黄金 A/B 对照、候选减法、净收益评审；
- 模型/额外运行时/增量 Pack 的完整下载与安装量口径。

本轮不重复运行旧验证包冒充当前发布物，也不在缺少 A/B 与 H0 的情况下关闭 13.4。

## 5. 最终发布评审（12.7）

6.8/12.3/12.5/12.6/13.4 仍未完成。当前 HEAD `7952d02e` 的验证包已重新构建（7 个二进制、40,461,901 bytes、SHA-256 `7a7d96c6…`，tracked clean，包内含最新 Agent Runtime 与真实桌面 FPS/emoji 修复），完成了当前包资源测量、打包 Agent 冒烟与部署生命周期 **7/7**（安装/升级/回滚/卸载/拒绝外部目录），见 [桌面修复后验证包报告](S1-2027-01-02-v096-resource-13.4-desktop-fix-package.md)；但它是验证包而非最终发布物。第三方声明已由所有者/法务确认并覆盖 Windows 分发候选 248/248、缺失 0，包内通知文件与仓库哈希一致；SBOM/供应链门禁通过。B01–B10/R4/§39 证据、未安装能力边界与最终发布清单仍需在剩余项完成后复核。当前不能通过最终发布评审，不将 change 标记为完成或归档，详见 [2027-01-02 发布清单复核](S1-2027-01-02-v096-release-12.7-base-checklist-recheck.md)。

## 6. 本轮没有改变的状态

- 没有修改桌面访问权限或系统安全设置；
- 没有伪造 H0、真实桌面、真实用户、A/B 净收益或发布结论；
- 10.1/10.3/10.7/12.2 的代码、测试、证据与推送已完成；剩余状态均保持未勾选并带真实阻塞注记。
