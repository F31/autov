# S0 最终证据汇总与 Base 必要路径判定

- 日期：2027-01-01
- 任务：`build-base-v092#1.9`
- 结论：**S0 通过**。二维、媒体、文档、AI、可靠执行五条 Base 必要路径均至少有一条真实可行的候选/实现路径；未触发“停止 Base 冻结并修订设计”。
- 判定范围：只确认 S0 必要路径可行与失败/未测项已记录；**不表示 Base 124 项全部完成、不表示发布就绪，也不把未测扩展项视为通过**。当前 Base 为 110/124（1.9 勾选后为 111/124），10.1/11.5/9.5/12.1 等及 12.7 发布评审仍在后续任务。

## 1. S0 任务状态

| 任务 | 实验 | 状态/结论 |
|---|---|---|
| 1.1 | S0 Harness 基线 | 已完成；隔离 workspace、报告模板、registry、G01/G02/G03/G05/G06/GLink 计划与边界脚本建立 |
| 1.2 | G01 2D Renderer | passed；rust-skia 冻结为 S0 默认 Renderer |
| 1.3 | G02 媒体/精确帧/音频 Oracle | passed；fixture/oracle 与真实 FFmpeg 探针通过 |
| 1.4 | G03 文档样例集/损失/安全 | passed；16 个合成样例，7 接受/9 拒绝；无批准的页面渲染器 |
| 1.5 | G05 一次性 AI 价值 Harness | 已建立并真实端到端通过（1.5 任务勾选）；G05 实验整体仍 in_progress |
| 1.6 | G06 可靠执行夹具 | passed；Host/IPC/UoW/CAS/取消进程树/Blob-DB 崩溃恢复 |
| 1.7 | GLink 授权直链安全 | passed；本地 loopback 安全与失败语义夹具 |
| 1.8 | G08 Agent Runtime 选型 | passed；选择自研精简 Loop；oi-kit alpha 未选 |
| 1.9 | 本报告 | 通过；S0 必要路径可行，失败/未测项保留 |

证据索引：`experiments/registry.yaml` 记录全部实验状态；1.2–1.8 的任务勾选、失败候选与未测项见 `/openspec/changes/build-base-v092/tasks.md` 对应行。

## 2. 五条 Base 必要路径

| 路径 | 合格候选/真实证据 | 本轮已确认的范围 | 未测/边界 |
|---|---|---|---|
| 二维 | G01：rust-skia（MIT，CPU raster）；[选择报告](../experiments/reports/G01-2026-12-15-selection.md)、[Skia 1080p 探针](../experiments/reports/G01-2026-12-15-skia-1080p10s.md)、[R1 中文/Alpha 探针](../experiments/reports/G01-2026-12-15-skia-r1-text-probe.md) | 同一最小 RenderSpec 三候选对照；中文/换行/fallback/缺字报错、随机 seek 一致、透明 Alpha、1080p 切片；Lumina 与 HyperFrames 不进入默认 | 完整 R1–R5（复杂排版/shaping/字素簇/彩色 emoji/文本关键帧/透明视频）、P95/冷启动/内存、GPU 与正式性能门槛；完整 S1 验收未做 |
| 媒体/时间 | G02：FFmpeg 8.1.3 LGPL 锁定路径 + fixture/oracle；[G02/GLink closeout](../experiments/reports/S0-2026-12-15-g02-glink-closeout.md)、`experiments/g02_media/fixtures/manifest.json` | 8 个固定 fixture/SHA manifest；CFR 裁剪 10..19、音画偏移 0.000ms、VFR 展示映射、Alpha/Rec.709、速度/转场/concat、损坏输入拒绝；17 项测试 | StreamCopy 精确边界、长时间片漂移/完整容器矩阵、高分辨率真 GPU 编码、更多 Alpha/位深/跨设备/异常媒体；不宣称完整媒体交付 |
| 文档 | G03：16 个合成 PPTX/PDF 样例与损失报告；[G03/G06 closeout](../experiments/reports/S0-2026-12-15-g03-g06-closeout.md) | 7 接受（含警告）/9 安全拒绝；正文、标题/大纲、备注、来源定位、缺失字体/外链等损失记录；宏/OLE/zip bomb/路径穿越/DTD/ENT/加密/损坏明确拒绝；21 项测试。后续 Base 4.3 已实现受控正文内容导入 | `approved_page_renderer=null`：本地 PowerPoint COM 仅参考，PDFium 不是可分发通用页面渲染器；不声明完整 PPTX/PDF 页面视觉保真。OCR、SmartArt/动画/音频映射、真实授权样片与像素保真对照未测；真实 ImportAdapter/DocumentIR/ImportReport 及页面视觉不在 S0 结论内 |
| AI | G08：自研精简 Loop 同任务 PoC 通过；[G08 选型报告](../experiments/reports/G08-2027-01-01-agent-runtime-selection.md)；G05：真实 Harness 通过；[G05 Harness 报告](../experiments/reports/G05-2027-01-01-harness.md)、[G05 运行 JSON](../experiments/reports/G05-2027-01-01-harness-run.json)；本地 runtime 输入见 [llama.cpp/Qwen 实测](S1-2027-01-01-v096-s0-llama-runtime-provision.md) | 真实 Qwen2.5-1.5B/llama.cpp：补全、结构化工具调用、取消、权限、预算、JSON 恢复；G05 实际跑通授权 brief→知识检索→分镜→审核 Recipe→真实二维渲染→SAPI 旁白→本地导入→FFmpeg 成片（447 tokens，6s/180 帧，旁白 5.742s） | G05 完整 A/B/C/D 收益、同素材不同目标、更多缺口拒绝、用户研究未完成；G05 记录的真实失败与重试已保留。10.1 生产 AgentRun/ToolGateway 集成、模型来源/许可、时间/费用/重复失败阈值仍未完成；不宣称 AI 自动模式收益或 Base 发布就绪 |
| 可靠执行/授权边界 | G06：Host/IPC/UoW/CAS/取消进程树/Blob-DB 故障注入（38 项测试，实验 workspace 合计 55）；GLink：40 项测试；[G06 closeout](../experiments/reports/S0-2026-12-15-g03-g06-closeout.md)、[GLink closeout](../experiments/reports/S0-2026-12-15-g02-glink-closeout.md) | 单写/epoch/lease fencing、IPC 当前用户与握手、UoW/CAS/幂等、真实 child/grandchild 取消、Blob staging/哈希/恢复；GLink 本地 loopback HTTP/HTTPS、DNS/IP 注入、重定向/SSRF/超限/签名脱敏/失败不登记 ready | 跨用户 ACL、malformed/oversize fuzz、磁盘不足/损坏、远程未知对账、真实公网源/OS 解析/系统信任库/生产持久化集成、生产安全审查；测试夹具不替代生产验收 |

## 3. 失败/淘汰候选记录

### G01 2D Renderer

- **HyperFrames 未选**：Node/Chrome 大型运行时与遥测副作用，GSAP 采用非 Apache/MIT 的 GreenSock Standard License，未证明完全离线/不可信组合隔离；1080p 渲染 wall 约 50–55s、进程资源约 712MB，显著高于 rust-skia；Chrome/GPU/编码器路径未锁定。
- **Lumina 未选**：原生中文 R1 未满足（`max_width` 被忽略、fallback 不生效、缺字仅 tofu 无告警）；Vello 路径在 DX12 软件回落崩溃；334 个依赖、4 个 yanked 项；MP4 需额外 libx264 的 GPL FFmpeg，与仓库锁定 FFmpeg 冲突。
- **rust-skia 选中**：MIT、Rust 可嵌入、无外部浏览器/脚本；但只确认 S0 最小面，未宣称完整 R1–R5/性能/安全/SBOM。

### G05 AI 价值实验

- 真实严格校验失败已保留：按自编 brief 的“两到三句口播”要求，Qwen 两次都只输出一句 22 字问句，Harness 以校验失败退出，没有伪造通过；[失败记录](../experiments/reports/G05-2027-01-01-harness-failed-narration-validation.json)。随后把自编 brief/recipe 调整为 6 秒、一到两句，SAPI Rate 0，新的真实运行通过。
- 既有 A/B/C/D n=1 探索质量不稳定（输出照抄/术语多/空泛等），[abcd-minimal](../experiments/reports/G05-2026-12-24-abcd-minimal.json) 与 [dual-goal-probe](../experiments/reports/G05-2026-12-24-dual-goal-probe.json) 不作为收益或完整 G05 通过证据。
- G05 仍 in_progress；未完成项包括正式 A/B/C/D、同素材不同目标、更多缺口拒绝、用户研究、完整人工修订/再交付。其真实 UI v27→v28 时长修订证据仍保留，见 [duration-change](../experiments/reports/G05-2026-12-24-duration-change.json)。

### G08 Agent Runtime

- **oi-kit 未选**：官方 ngrc 示例锁定 `0.1.0-alpha.15`（crates 最新 `0.1.0-alpha.16` 仍 alpha）；normal 依赖树 340 个唯一包、lock 361 包；release 二进制 23,131,648 bytes、构建约 7m03s；取消后把部分 assistant 文本写成普通消息（usage=0、无 error/cancel 标记）；无内置累计 Token/费用预算；官方测试未在 Windows 运行。
- **选择自研精简 Loop**：真实 7/7 确定性测试与 5 个真实场景通过；仅回环端点、权限在 handler 前拒绝、Token/步数暂停、JSON 恢复、在途取消无部分消息。生产需 Rust 原生实现，不能把 Node PoC 当生产 Runtime；oi-kit 不进入 Base 依赖/SBOM/发布包。

### 文档页面渲染器

- G03 明确 `approved_page_renderer=null`，不使用不可分发的本地 PowerPoint COM 或未经批准的页面渲染路径；Base 文档路径只声明受控内容导入/损失报告，不宣称完整页面视觉或逐步可编辑 PPTX。若未来要求完整页面保真，需单独设计/候选/许可/安全评审；当前触发条件未成立，不因此停止 Base 冻结。

## 4. 未测项的统一处置

下列项目已记录但不作为 S0 反例，因为它们不否定已选路径的可行性，且被明确转入后续 Base/S1/发布门禁：

- G01：完整 R1–R5、Unicode shaping/字素/彩色 emoji、透明视频、P95/冷启动/内存、正式安全与性能门槛。
- G02：StreamCopy、长时间片、高分辨率真 GPU、更大异常媒体矩阵。
- G03：OCR、SmartArt/动画/音频映射、真实授权样本、页面视觉/像素保真；页面渲染器仍无批准实现。
- G05：完整价值对照/用户研究/双目标/更多缺口拒绝；G05 实验状态保持 in_progress。
- G06/GLink：跨用户 ACL、fuzz、磁盘不足、远程未知对账、真实公网授权源/OS 解析、生产 SDK/Tauri/CLI/MCP 集成与安全审查。
- AI：10.1 生产集成、模型/运行时来源与许可、费用/时间/重复失败阈值、M1 真实价值；G08 的 PoC 不等于 10.1 完成。

## 5. 最终判定

1. G01/G02/G03/G05(Harness)/G06/GLink/G08 的证据覆盖了 S0 五条必要路径；每条均至少有一个真实可行的候选/实现或受限范围。
2. 失败候选与未测项均已登记，未把 G05 in_progress、未测页面渲染、oi-kit alpha 淘汰、生产 AgentRun 未集成或发布门禁未通过包装成“已通过”。
3. 因此 **1.9 S0 汇总通过，Base 不被 S0 触发停止冻结/设计修订**；1.9 勾选不改变 10.1/9.5/12.1/11.5/12.5/12.6/12.7/13.4 等未完成状态。
4. 若后续真实设备/用户/发布证据推翻任一合格路径（例如 rust-skia 不满足正式门槛、文档保真要求改变、Agent Runtime 生产集成失败），应按 1.9 的触发条件重新评审并停止相应 Base 冻结，而不是跳过门禁。

## 6. 证据入口

- [G01 选择报告](../experiments/reports/G01-2026-12-15-selection.md)
- [G02/GLink closeout](../experiments/reports/S0-2026-12-15-g02-glink-closeout.md)
- [G03/G06 closeout](../experiments/reports/S0-2026-12-15-g03-g06-closeout.md)
- [G05 Harness 报告](../experiments/reports/G05-2027-01-01-harness.md) 与 [运行 JSON](../experiments/reports/G05-2027-01-01-harness-run.json)
- [G08 选型报告](../experiments/reports/G08-2027-01-01-agent-runtime-selection.md) 与 [真实 PoC](../experiments/reports/G08-2027-01-01-minimal-loop-real-poc.json)
- [llama.cpp/Qwen S0 Runtime 实测](S1-2027-01-01-v096-s0-llama-runtime-provision.md)
- [S0 任务原始要求](../openspec/changes/build-base-v092/tasks.md)
