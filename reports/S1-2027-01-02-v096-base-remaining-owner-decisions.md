# Base 余项与所有者决策清单（2027-01-02 更新）

- 日期：2027-01-02
- 本地进度：**118 / 124**；剩余 **6 项**：6.8、12.3、12.5、12.6、12.7、13.4。
- 本轮已关闭：10.1、10.3、10.7、12.2；它们不再需要 Runtime 范围决定。
- 结论：不依赖外部设备、真实桌面授权、真实用户或最终发布评审的实现项已推进完毕；剩余项需要下表的所有者决定或外部输入，不能在本地以测试/脚本或 `not_run` 冒充完成。
- 最近全量回归：`cargo test --workspace`，109 个 result set，**707 passed / 0 failed / 2 ignored**（含 V093-T01 语义 JSON 契约修复新增的 2 个往返测试）；2 个 ignored 是需要显式公开网络 URL/网络访问的测试。

## 1. 已关闭的无外部依赖项

- **10.1 Rust 原生 Agent Runtime**：环回模型、真实工具循环、模式约束、真实 Token/时间记账、预算/失败阈值、在途取消、会话恢复与 CLI；真实 Qwen/llama.cpp 验证及 Host 主线程栈溢出修复。见 [10.1 报告](S1-2027-01-02-v096-agent-runtime-10.1.md)。
- **10.3 审核 Recipe 与 M1 CreativePlanner**：候选检索、固定优先序/偏好、Slot 默认与缺口、固定拓扑提案、已有旁白分支不触发 TTS；真实 Agent Goal→plan_recipe。见 [10.3 报告](S1-2027-01-02-v096-agent-recipe-planning-10.3.md)。
- **10.7 黄金 A Agent/M1 路径**：真实 Qwen 驱动 plan_recipe、同素材不同目标真实 MP4/预览 PNG、用户修改形成新 Revision、G05 对比。见 [10.7 报告](S1-2027-01-02-v096-agent-m1-golden-a-10.7.md)。
- **12.2 无 LLM 与 Agent 同 IR 对照**：commands/digest/recipe provenance 一致，真实成片、无模型隐藏 AI 入口。见 [12.2 报告](S1-2027-01-02-v096-no-llm-agent-parity-12.2.md)。
- **12.4 安全与分发审计**：安全扫描、ContentHash 反序列化修复、安装生命周期与许可/SBOM 清单闭环；已勾选。
- **13.1 有限语义寻址**：固定 revision/pack 版本隔离、多选预演与 Compiler/Plan 链接；已勾选。
- **13.2 能力说明与观察**：L0/L1/L2、MCP 渐进加载、旧合同重取、紧凑观察与权限复验；已勾选。
- **13.3 审核 Recipe 前置复用**：纯计算前置共享、冷热 hash 不变、真实 MediaProbe 输出一致；已勾选。
- **11.5 三套 ScenarioKit**：正式组件包、固定 Recipe、enabled Host Playbook/SBOM、审阅记录、真实样片与参数修改；已勾选。
- **9.5 黄金 B**：真实长/短样片、作者字幕、Candidate/Adopt/Reframe/Delivery、MediaOp Cut/Subtitle/Decode 与 AcceptanceReport；已勾选。见 [9.5 报告](S1-2027-01-01-v096-analysis-9.5-golden-b-closure.md)。
- **12.1 黄金 A**：真实导入、文档内容/损失、作者 Cue、旁白音频、交叉淡化、视频 SourceClip、字幕、AcceptanceReport、PublishKit 闭环；已勾选。见 [12.1 报告](S1-2027-01-02-v096-golden-a-narration-12.1.md)。

## 2. 剩余 6 项的真实阻塞

| 任务 | 进展与证据 | 需要的外部输入/决定 | 当前不能勾选的原因 |
|---|---|---|---|
| **6.8 H0 无独显软件路径** | 编码器 probe、libopenh264 软件回退、真实能力探测与软件编码证据已有；真实硬件报告显示本机为 Intel Graphics + NVIDIA RTX 5090 Laptop | 提供无独显 H0 目标设备、编码器/设备信息与测试窗口 | 未在无独显真机经真实样片验证；不能把双 GPU 开发机结果冒充 H0 |
| **12.3 H0 离线安装/首次成片/恢复** | 安装脚本/打包校验/生命周期 7/7 与软件路径部分证据已有 | 无独显 H0 真机、离线安装介质与测试窗口、预登记阈值 | 未在 H0 目标设备完成离线安装/首次成片/无独显运行/恢复实测 |
| **12.5 Base blocking/E2E 全量执行** | Host/合同/E2E、真实媒体测试、工作台 Node/Fake DOM 与 V096-T01–T08 后端部分证据已有；CUA 两次访问 `autov-desktop.exe` 均因审批无响应超时；2027-01-02 非 CUA WebView2 CDP 已在真实 Tauri 窗口完成项目创建、镜头/文本候选采用、四视图导航、中文/emoji 文本、真实预览 Job 与本地 MP4，并修复 FPS/emoji 两个缺陷；真实设置页启用本地 Qwen 生成“大家好，映序 🎬”建议、采用候选不改 v3、关闭 AI 后模型请求 3→3；真实桌面用延迟 loopback 夹具（6000ms，非真实模型）验证请求在途时改稿/换项目后旧建议失效、不覆盖不泄露；真实 Qwen 上游+透明观察代理（不注入延迟、不伪造响应）测得 6 次真实耗时 1.538–7.591s，真实在途改稿/换项目竞态通过；真实桌面 T03 生命周期（命名→改稿到 v4 并保存草稿→恢复 v1 副本→归档只读拒绝→还原自动保存→回收/还原）已通过，Host 确认源 v4/副本 v1/交付为空；活动任务阻止回收真实桌面补强：60s Production Job running 时桌面“移入回收站”显示“项目操作失败”、同一 Host 返回 project_busy；取消 Job 后回收成功并还原回 active/v6；真实桌面 T05 补强：属性候选绑定原目标（切选区后仍只改原目标 x=120）、删除候选采用 v6 安全回退/预览刷新/四视图保持、取消候选不写入、播放 tick 焦点保持、两次晚到预览竞态（Host 预演 Job 51/18ms 内取消，B 18 秒采样 0 泄露且只显示自己真实帧）；受控 Worker 失败下真实预览 Job failed、桌面近似回退+重试真实帧、移除阻断后新 Job succeeded/真实帧 38b4a12d…；真实桌面 T07 补强：检查快照 v096-check-v1（覆盖不完整/0 问题/complete&passed=false）、旧 v3/v5 stale、v4 当前 head 新快照、v4 草稿→v5 改稿出现 draft.base_stale（草稿预检 1 条，主计数 0）、草稿目标定位拒绝、v5/v6 重存后检查/重查归零、交付/验收始终 []（不自动接受）；真实桌面 T01 补强：中文/空值/半成品目标保存回执（metadata_version 4）、位置保存、两次强杀重启后已提交内容/位置恢复（v8/动画编辑/选中图层/播放头 2.0s）、B 隔离、未保存输入不恢复；真实桌面 T08 补强：V4/V5+草稿、Host 绑定 V4（head v5/draft ack）、真实 V4 Production/MP4 与 V5 对照、V4 真实 AcceptanceReport 与 V5 delivery=not_generated 不继承、空项目 empty_project 拒绝；真实桌面 T02 补强：同序号草稿仅 CLI seq2 成功、桌面冲突保留输入、刷新后 seq3/取回、同键重放同回执/改参 idempotency_conflict、过期候选采用被拒（技术详情 base v5 vs head v6）、Host v6 无部分提交且草稿保留；双真实桌面窗口共享同一 Host 补强同序号草稿：A seq2 成功、B 旧 seq1 冲突保留输入、刷新后 seq3（Host 始终 1 份）；V093-T02 真实 MCP 补强：49 工具静态目录、L0/L1/L2 披露与旧版本/构建哈希拒绝、真实验收/Job/Issue 紧凑观察（截断保留 domain 状态/refs 0→2）、详情返回 review pending、错误项目/工作区 scope 拒绝、ContextBundle 300 拒/650 成（真实硬约束保留、软项省略 2、未授权排除 1） | CUA 访问授权、真实中文 IME/连续录屏、完整 blocking/E 类运行窗口、生产 Agent Runtime/M1 工具循环助手运行窗口、T03 授权不继承/迁移备份的真实桌面窗口、T05 预览超时/人工与网络抖动竞态、T07 缺资产/撤权阻断生产/layer 目标正向定位、T01 磁盘满/存储失败提示及输入保留、T08 工作台 UI 非 head 版本导出/草稿摘要刷新、T02 锁定/事务中断/真实回执丢失、V093-T01 语义寻址完整运行与 V093-T02 tool schema/capability registry 覆盖 | CUA 点击/输入轨迹、IME、连续录屏、V096-T01–T08 正式逐项记录、V093-T01/T02、E 类、生产 M1 工具循环助手、T03 授权不继承/未知远端阻止误删/旧库迁移与备份恢复/真实交付不变、T05 预览超时/媒体失败/人工与网络抖动竞态、T07 缺资产/撤权阻断生产/layer 目标正向定位、T01 磁盘满/存储失败提示与输入保留、T08 工作台 UI 非 head 版本导出/草稿摘要刷新、T02 锁定/事务中断/真实回执丢失、V093-T01 完整 blocking（真实组件 Pack/Model 换版等）与 V093-T02 剩余仍未完成；真实本地 AI 助手/晚到竞态/项目生命周期/四视图删除回退焦点/检查快照与草稿警告重查/中文输入回执与重启恢复/导出绑定成片与验收不继承/同序号写入冲突（桌面+CLI、双真实桌面窗口）/过期采用/MCP观察与披露/真实 MCP/CLI 语义寻址与 JSON 契约修复/窗口/预览/本地成片已补强，12.5 不勾 |
| **12.6 目标用户任务测试** | 无真实用户数据 | 组织每场景 A/B 至少 5 名真实探索用户、无指导任务、无知识/有知识对照与人工审阅 | 不能用模拟/脚本/开发者自测冒充真实用户研究与失败样本 |
| **12.7 Base 发布评审** | 当前 HEAD `7952d02e` 验证包已重建（7 二进制/17 文件/40,461,901 bytes，SHA-256 `7a7d96c6…`，tracked clean）；资源/打包 Agent/部署生命周期 7/7 已复测；所有者/法务确认开源推进，最终 `THIRD_PARTY_NOTICES.md` 覆盖 Windows normal 248/248、缺失 0，包内哈希与仓库一致；SBOM/供应链门禁通过 | 在其余 blocking、H0、桌面/授权、真实用户与 A/B 净收益齐备后组织最终发布评审 | 仍有 6.8/12.3/12.5/12.6/13.4 未完成；验证包不是最终发布物，不能提前归档 |
| **13.4 安装与运行资源口径/A-B** | 当前验证包已有 install/fresh/warm/restart/probe/render/全进程树与打包 Agent 冒烟数据，见 [桌面修复后验证包报告](S1-2027-01-02-v096-resource-13.4-desktop-fix-package.md) | 定义可控 A/B 候选与净收益口径、统计次数/波动、H0/GUI/清 OS 缓存冷启动与完整下载/安装测量窗口 | 未完成 A/B、净收益评审、H0、真实桌面 GUI 与完整模型/额外运行时/增量 Pack 下载安装口径 |

## 3. 所有者决策顺序

1. 提供 **无独显 H0 目标设备** 与离线安装/测试窗口；解锁 6.8、12.3 与 13.4 的 H0 部分。
2. 在 CUA 弹出 Autov 桌面访问审批时允许，并提供真实 Tauri 桌面/外发审计运行窗口；解锁 12.5（并支撑 13.4 GUI/冷启动）。按 CUA 规则，两次超时后不再自动重试。
3. 组织 **真实用户任务测试**；解锁 12.6。
4. 给出 **13.4 的 A/B 候选与净收益口径** 并完成测量；完成资源口径。
5. 以上齐备后组织 **12.7 最终发布评审**。

## 4. 当前可复现证据

- 全量回归：`cargo test --workspace` → 109 result sets，707 passed / 0 failed / 2 ignored（含 V093-T01 语义 JSON 契约修复后新增 2 个往返测试）。
- 真实 Agent/Recipe：`cargo test -p autov-app --test recipe_real_e2e`（带真实 FFmpeg + 真实 Qwen）→ 6 passed；见 [Agent Goal 证据](evidence/2027-01-02-v096-agent-recipe-goal/agent-goal-e2e.json)。
- 当前验证包：HEAD `91536275`，zip 40,459,954 bytes，SHA-256 `e6ad1456…1c6232`；资源与 Agent 冒烟见 [当前验证包报告](S1-2027-01-02-v096-resource-13.4-agent-runtime-package.md)。
- 发布清单与许可：见 [2027-01-02 发布复核](S1-2027-01-02-v096-release-12.7-base-checklist-recheck.md)、[部署生命周期证据](evidence/2027-01-02-v096-release-12.7-current-package/deployment-lifecycle.json) 与 [剩余阻塞记录](S1-2027-01-02-v096-remaining-blockers.md)。
- 真实 MCP/CLI 语义寻址（V093-T01 补强，含 JSON 契约缺陷修复）：见 [V093-T01 语义寻址报告](S1-2027-01-02-v096-blocking-12.5-v093-t01-semantic.md) 与 [结果 JSON](evidence/2027-01-02-v096-blocking-12.5-v093-t01-semantic/v093-t01-semantic-results.json)。
- 真实 Qwen 高延迟与在途竞态（V096-T06 补强）：见 [T06 报告](S1-2027-01-01-v096-blocking-12.5-v096-t06-assistant.md)、[真实模型证据摘要](evidence/2027-01-02-v096-blocking-12.5-t06-real-model-latency/t06-real-model-summary.json) 与 [在途竞态结果](evidence/2027-01-02-v096-blocking-12.5-t06-real-model-latency/real-model-race.json)。
- 真实桌面活动任务阻止项目回收（V096-T03 补强）：见 [T03 报告](S1-2027-01-01-v096-blocking-12.5-v096-t03-lifecycle.md)、[活动任务证据摘要](evidence/2027-01-02-v096-blocking-12.5-t03-active-job/t03-active-job-summary.json) 与 [Host `project_busy`](evidence/2027-01-02-v096-blocking-12.5-t03-active-job/host-project-busy.json)。
- 真实桌面预览失败与显式重试（V096-T05 补强）：见 [T05 报告](S1-2027-01-01-v096-blocking-12.5-v096-t05-workbench.md) 与 [失败/重试证据摘要](evidence/2027-01-02-v096-blocking-12.5-t05-preview-failure-retry/t05-preview-failure-retry-summary.json)。
- 架构与历史证据：见 [Production 旁白/视频 ADR](ADR-2027-01-02-v096-production-narration-audio.md)、[Agent Runtime ADR](ADR-2027-01-02-v096-agent-runtime-integration.md) 与 V09-ADR 文档。
