# Base 余项与所有者决策清单（2027-01-02）

- 日期：2027-01-02
- 本地进度：**114 / 124**；剩余 **10 项**：6.8、10.1、10.3、10.7、12.2、12.3、12.5、12.6、12.7、13.4。
- 结论：所有不依赖外部设备、真实用户、AI Runtime 或发布评审的实现项已推进完毕；剩余 10 项均需要下表中的所有者决定或外部输入，不能在本地以测试/脚本或 `not_run` 冒充完成。
- 最近全量回归：`cargo test --workspace`，108 个 result set，**693 passed / 0 failed / 2 ignored**；2 个 ignored 分别是需要显式公开网络 URL/网络访问的测试。

## 1. 已关闭的无外部依赖项（本轮及此前）

- 12.4 安全与分发审计：安全扫描、ContentHash 反序列化修复、安装生命周期、许可/SBOM 清单闭环；已勾选。
- 13.1 有限语义目标寻址：固定 revision/pack 版本隔离、多选预演、Compiler/Plan 固定链接与 Base 验收；已勾选。
- 13.2 能力说明与观察：L0/L1/L2、MCP 渐进加载、旧合同重取、紧凑观察、权限复验、观察不替代验收；已勾选。
- 13.3 审核 recipe 前置复用：纯计算前置共享、冷热 hash 不变、真实 MediaProbe 输出一致、前置执行前后 Production Plan hash 不变；已勾选。
- 11.5 三套 ScenarioKit：正式组件包、固定 Recipe、enabled Host Playbook/SBOM、来源/示意审阅、真实样片与参数修改；已勾选。
- 9.5 黄金 B：真实 6s 全链路、120s 长样片、作者字幕、真实 Candidate/Adopt/Reframe/Delivery、真实 MediaOp Cut/Subtitle/Decode 与正式 AcceptanceReport；已勾选。见 [9.5 报告](S1-2027-01-01-v096-analysis-9.5-golden-b-closure.md)。
- 12.1 黄金 A：真实 PPTX/PDF/PNG/MP4 导入、文档内容/损失与来源定位、作者 SRT Cue、Production 旁白音频、2D 交叉淡化、视频 SourceClip、视频帧预览、16:9 带音频成片、真实字幕、技术 AcceptanceReport、PublishKit 来源与 Proxy 负例；统一真实 E2E 闭环；已勾选。见 [12.1 报告](S1-2027-01-02-v096-golden-a-narration-12.1.md) 与 [Production 旁白/视频 ADR](ADR-2027-01-02-v096-production-narration-audio.md)。

## 2. 剩余项的真实阻塞

| 任务 | 状态与已完成部分 | 需要的外部输入/决定 | 当前不能勾选的原因 |
|---|---|---|---|
| 6.8 H0 无独显软件路径 | 编码器 probe、libopenh264 软件回退、Ffmpeg 真实能力探测、软件编码证据已有；本机为双 GPU 开发机 | 提供无独显 H0 目标设备、可用编码器/设备信息与测试窗口 | 未在无独显真机经真实样片验证安装/首片/回退；不能把开发机结果冒充 H0 |
| 10.1 生产 Agent Runtime | AgentRun 状态/模式/预算/取消/失败/恢复合同与宿主机接口测试已有 | 选定并批准安装唯一内置生产 Agent Runtime（含许可、依赖、更新/卸载策略），或修订 Base 范围明确不含 AI Runtime | 当前无真实 Rust 生产 Agent Runtime/LLM 循环与模型调用路径；仅合同和兼容工具接口不能代替真实运行 |
| 10.3 M1 CreativePlanner | Recipe 合同、固定优先序、Slot/缺口与真实编译/绑定部分已有 | 与 10.1 同一 Runtime 批准，并指定至少两种审核 Recipe 的正式内容与审阅 | 没有真实 Agent/M1 提案运行路径，无法验证真实绑定与“已有旁白不触发 TTS”的端到端行为 |
| 10.7 黄金 A Agent/M1 路径 | 结构化 recipe/提案工具链与部分真实 Worker/Skia/FFmpeg E2E 已有 | 生产 Agent Runtime、审核 Recipe/组件/知识内容与 G05 对照运行窗口 | 没有真实 Agent 自主循环与同素材不同目标的正式证据；不能以手工脚本冒充 |
| 12.2 无 LLM 与 Agent 同 IR 对照 | 无 LLM 与部分 Agent 规划/同 IR 测试、真实 MP4 路径已有 | 生产 Agent Runtime/模型配置与正式对照范围 | 缺真实自然语言目标→成片无需手选 Provider 的生产 Agent 路径，无法完成正式两条路径对照 |
| 12.3 H0 离线安装/首次成片/设置恢复 | 安装脚本、打包/校验与软件路径部分证据已有 | 无独显 H0 真机、离线安装介质与测试窗口、预登记阈值 | 未在 H0 目标设备完成离线安装/首次成片/无独显运行/恢复实测 |
| 12.5 Base blocking/E2E 全量执行 | 大量 Host/合同/E2E 与真实媒体测试通过；V096-T08 等局部证据已有 | 真实 Tauri 桌面 + CUA 会话、真实编辑/导出/外发审计环境，及发布级 E 类运行窗口 | 真实桌面/外发日志为零与全部 blocking 用例未在目标环境执行；控制层测试不能替代 |
| 12.6 目标用户任务测试 | 无 | 组织 A/B 各场景至少 5 名真实探索用户、无指导任务、无知识/有知识对照与人工审阅 | 不能用模拟/脚本/开发者自测冒充真实用户研究与失败样本 |
| 12.7 Base 发布评审 | 文档/ADR/SBOM/许可/打包脚本与发布检查证据部分已有 | 在其余 blocking、H0、桌面/用户、Runtime 范围决定齐备后组织最终发布评审 | 任何未通过/未运行项都阻断发布归档；不能提前把 change 标记完成 |
| 13.4 安装与运行资源口径/A-B | 全进程树内存与一次资源基线、冷/热测量脚本部分已有 | 定义 A/B 候选（可控构建对比）、净收益口径、统计次数/波动、H0/GUI/清 OS 缓存冷启动与完整下载/安装测量窗口 | 当前只有开发机采样下界，未完成正式 A/B、GUI/冷启动、H0 与净收益评审 |

## 3. 所有者决策顺序

1. 决定 **Base 是否内置生产 Agent Runtime** 及可批准的 Runtime/模型/许可与安装范围；这同时解锁 10.1、10.3、10.7、12.2。
2. 提供 **无独显 H0 目标设备** 与离线安装/测试窗口；解锁 6.8、12.3 与 13.4 的 H0 部分。
3. 安排 **真实 Tauri 桌面 + CUA 会话** 与桌面/外发审计环境；解锁 12.5（并支撑 13.4 GUI/冷启动）。
4. 组织 **真实用户任务测试**；解锁 12.6。
5. 给出 **13.4 的 A/B 候选与净收益口径**；完成资源口径。
6. 以上齐备后组织 **12.7 最终发布评审**。

## 4. 当前已可复现证据

- 全量回归：`cargo test --workspace` → 108 result sets，693 passed / 0 failed / 2 ignored。
- 黄金 A 定向：`compiler_contract` 16、`golden_a_contract` 2、`worker_process_contract` 13、`media_provider` 25、`skia_render` 12、`acceptance_report_contract` 9、`component_pack_contract golden_b` 3、`preview_frame_e2e` 1。
- 黄金 B：见 [9.5 关闭报告](S1-2027-01-01-v096-analysis-9.5-golden-b-closure.md)。
- 黄金 A：见 [12.1 验收报告](S1-2027-01-02-v096-golden-a-narration-12.1.md)。
- 架构决策：见 [Production 旁白/视频 ADR](ADR-2027-01-02-v096-production-narration-audio.md) 与 [V09-ADR09](../docs/adr/V09-ADR09.md)。
