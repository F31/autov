# M0 核心垂直切片证据报告

> 日期：2026-12-16（UTC+08:00）
> 范围：用户批准按 M0 核心推进 S0.5/S1；G05（任务 1.5）与任务 1.8 作为 Base 后续缺口延后。
> 状态：**首个可运行 M0 核心切片已跑通**；S0.5 契约任务与 S1 任务勾选尚未全部关闭，不宣称完整 Base 或 S0.5 已通过。
> 后续进展（同日 Round 17–20）：S0.5 任务 2.1、2.2、2.5 已补齐测试并勾选，见 [S0.5 C01/C02/C05 证据](S0.5-2026-12-16-c01-c02-c05.md)；2.3 已由 [C03 证据](S0.5-2026-12-16-c03.md) 关闭；2.6 已由 [C06 证据](S0.5-2026-12-16-c06.md) 关闭；2.4 已由 [C04 证据](S0.5-2026-12-16-c04.md) 关闭；2.7 ADR 人工评审仍开放。
> 后续进展（Round 21）：九份 ADR 经独立技术评审并完成状态/证据/边界修订，技术上已可提交用户接受；ADR 仍为 Proposed，任务 2.7 仍开放。见 [ADR 评审记录](ADR-REVIEW-2026-12-16.md)。

## 1. 实现内容

- 新建 Rust 生产工作区：`contracts/autov-contracts`、`kernel/autov-kernel`、`components/autov-core`、`storage/autov-infra`、`providers/autov-providers`、`apps/autov-app`。
- 单写 Core Host：
  - `HostSession::acquire`：`.autov/host.lock` OS 独占锁、残留锁恢复、持久化 `instance_epoch`；
  - 用户私有 named pipe IPC、单实例、拒绝远程客户端、owner-only DACL、workspace/协议版本/实例 epoch 握手；
  - CLI 通过 `HostClient` 连接；Core Host 由显式启动或 CLI 按环境拉起。
- Composition Revision/命令：
  - Project、VideoGoalSpec、Revision、`apply_commands` / 幂等重放 / CAS head / 采用 prepared artifacts；
  - 单事务 SQLite Unit of Work，Repository 端口不暴露 SQL/commit。
- 精确时间与最小二维/媒体路径：
  - 整数 ticks + 有理 Timebase、CFR 半开区间帧格公式；验证 90 帧/3.000 秒输出；
  - rust-skia CPU 渲染：文本换行/字体回退/缺字错误、矩形、透明、关键帧 opacity 等；
  - FFmpeg Worker：受控 ffprobe 探测、PNG 帧序列 → H.264 MP4（`libopenh264`），拒绝未批准编码器。
- 双计划与 Job：
  - Operation（workspace scope，例如 probe）与 Production（project/revision scope）typed PlanEnvelope；
  - canonical plan hash；Job/JobNodeAttempt/Lease/epoch；节点执行、逐步进度与最终 Artifact 提交。
- 真实 E2E 自动化测试：
  - `apps/autov-app/tests/m0_e2e.rs` 启动真实 Core Host 子进程，通过 IPC 创建项目、应用命令、创建 ProductionPlan、启动 Job、等待成功、取得 MP4 Artifact，再创建并执行 probe OperationPlan。

## 2. 本轮实际 E2E 运行（manual）

环境：

- Rust 1.100.1、Windows 11；
- FFmpeg/ffprobe `n8.1.3-27-g8dca1586f4-20261031`（LGPL shared），位于本机；
- 字体：`C:/Windows/Fonts/NotoSansSC-VF.ttf`，SHA-256 `763146584cf0710223441356b4395e279021b0806c196614377a7a0174ae0746a`；
- 命令 fixture：`examples/m0-demo-commands.json`，SHA-256 `ab7cf359f331205c2da12bfa0eca44839d3e8d3fed82a9d52d0d9dc6471da95f`。

真实执行轨迹（工作区 `target/m0-e2e-round16`，已忽略提交）：

1. Core Host 启动：`epoch=1`。
2. `project create --id project-demo` 成功，初始 Revision `rev-71018f574c39-1`。
3. `apply --commands examples/m0-demo-commands.json` 成功：
   - 新 Revision `rev-71018f574c39-2`；
   - changed objects：canvas、scene-1、card、title、title-fade、primary placement。
4. Production plan：
   - `plan_id=plan-5147d26f68e970bf58bc672a`；
   - `canonical_plan_hash=5147d26f68e970bf58bc672a2ebcf9857bad844a5c459767919f3fb56a19e4d9`。
5. Production Job：
   - `job_id=job-25b27dafade94f189ece1d34`；
   - state `succeeded`，progress 2/2，terminal_reason `completed`。
6. 最终 Artifact：
   - `artifact_id=artifact-3b5183e85e2709aff323c265`；
   - content hash `0e4e6699e6f5cf02c57b853691e06118911d0b40a17a19238da6f8f544df2e2d`；
   - 126,030 bytes，`video/mp4`，kind `rendered_video`。
7. ffprobe 实际输出：
   - codec `h264`；
   - 640×360；
   - r_frame_rate `30/1`；
   - `nb_frames=90`；
   - duration `3.000000`；
   - size `126030`。
8. 抽取帧：
   - frame 0 SHA-256 `91b237915ab66a554fd41b88a44ef9797261bff81313d3aff450c80863e7af42`（标题 opacity 为 0，只见卡片）；
   - frame 30 SHA-256 `a800b506b0d3b75bdcee5b3a9f9102469d506d7163e489d70f1b1133e9de5c85`（标题已淡入，中文/英文文本与卡片正常显示）。
9. 工作区 Operation probe：
   - plan hash `ef29bf4e1ebe187942690a967e62dd6e15bd23db2222466d55ec68967625a6d1`；
   - job `job-00224180a830e872a416583d`，state `succeeded`；
   - probe Artifact 内容类型 `application/json`，223 bytes。

## 3. 自动化测试与检查

- `cargo fmt --all -- --check`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过。
- `cargo test --workspace`（设置 `AUTOV_FFMPEG`/`AUTOV_FFPROBE`/`AUTOV_FONT_PATH`）：**77 passed, 0 failed**。
  - 包含真实 Host IPC/SQLite/Blob/Skia/FFmpeg E2E 测试 1 项（约 4.5 秒）。
- 生产架构依赖检查：
  - `node tests/architecture/check-dependencies.mjs`：6 个 workspace package 通过；
  - `--self-test`：检测到 3 个注入违规 fixture。
- `node experiments/tools/check-boundary.mjs`：生产 manifest 7 个，实验隔离通过。
- `openspec validate --all --strict`：8 项通过。

## 4. 任务与边界

- S0 任务 1.1–1.4、1.6、1.7 此前已勾选；1.5（G05）与 1.8 延后；1.9 未完成。
- **S0.5 任务 2.1–2.7 尚未勾选**：本轮已将 C01–C06 的类型/校验/部分测试落到生产 contracts/storage/providers，但完整契约测试、固定 canonical hash 向量、C06 授权预算/撤销矩阵、ADR 人工评审等仍未关闭。
- **S1 任务尚未勾选**：本轮实现了 M0 切片所需的主机、存储、Revision、时间、编译器/Plan/Job、2D/FFmpeg 和 CLI；完整任务要求（取消竞争语义、更多 Worker/媒体能力、桌面/MCP、完整缓存/恢复等）仍未全部满足。
- G01 的 rust-skia 仍为 S0 默认选择；完整 R1–R5、P95、安全/SBOM 等仍为 S1 门禁。
- 本轮没有远程推送、没有外部 LLM 调用、没有伪造语音/3D/生成能力。

## 5. 已知限制

- 输出目前保存在 workspace `.autov/blobs/` 的内容地址文件中，CLI 尚未提供带授权确认的外部导出/覆盖命令；MP4 文件没有扩展名但内容可通过 FFmpeg/ffprobe 识别。
- 生产 Job Runner 目前只处理新建 queued job；任务执行期间尚未完整实现 cancel token 传播与取消/提交竞争裁定。`cancel_job` 只修改 Job 状态。
- Renderer 尚未注入 ImageResolver，image layer 在没有解析器时会返回 MissingInput；当前 M0 演示只用文本/矩形/关键帧。
- Composition 只渲染 primary scene track；非空 overlay/caption/audio tracks 会返回 UnsupportedOperation；音频/转场/2.5D 尚未进入 M0 切片。
- FFmpeg compose 仅支持 PNG 帧序列→MP4 `libopenh264`，无音轨；未支持 StreamCopy、裁剪、拼接、混音和 HDR/透明视频。
- CLI auto-start 在当前自动化进程中可能随父进程组被清理；可重复/自动化场景建议显式启动 `autov-core-host.exe --workspace <dir>`。
- 9 份 ADR 仍为 Proposed，尚未完成人工评审；不构成已冻结的 S0.5 基线。

## 6. 继续条件/下一步

1. 补齐 S0.5 契约测试与校验（C01 迁移/权限、C02 真实 SQLite CAS/回滚、C03 内容/恢复、C04 source.fetch/speech 接口、C05 固定 hash 向量、C06 授权/预算/撤销），再勾选 2.x。
2. 完成 ADR 人工评审并记录结论。
3. 补 Job 取消/租约围栏/恢复的真实路径，加入 CLI 导出与授权；扩展 M0 媒体切片。
4. 完成任务 3.x、5.x、6.x、7.x、8.x 中与 M0 核心相关且被本轮留空的验收项后再勾选对应任务。
