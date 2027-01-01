# G05 最小单路径 Harness（in progress）

日期：2026-12-24

## 用户确认的范围

用户选择：**开始 G05 最小单路径 Harness**，用本地 Qwen2.5-1.5B 与仓库授权文档做一次最小端到端实验，记录真实耗时/失败/人工修订；不预设收益，不宣称完整 G05 多场景对照。

## 本切片目标

以仓库内设计文档的一个短摘录作为授权资料，走通并记录：

1. 授权资料输入（记录 path/hash）
2. 本地 Qwen2.5-1.5B-Instruct Q4_K_M（loopback OpenAI compatible）
3. 真实助手通俗化/改写建议（记录 model、usage/token、latency、原文/建议）
4. 采用为候选 → 真实 preview_change → 候选差异 → 采用候选 → 新 Revision
5. 真实二维预览帧 / 生产渲染（可用现有 R4 验收项目与 FFmpeg 路径）
6. 失败/超时与人工修订记录（有多少次、为什么）
7. 证据落 `experiments/reports/`，仅实验代码，不引入正式 Runtime 或第二事实源

## 当前模型/环境

- Qwen2.5-1.5B-Instruct Q4_K_M，sha256 6a1a2eb6…d407e，canonical `E:\models\qwen2.5-1.5b-instruct-q4_k_m.gguf`（已校验，**保留，不再删除**）
- llama-cpp-python 0.3.19 在 target/t06-venv
- 模型与 venv 不入库；T06 的临时模型曾被清理，G05 重下后已移到 `E:\models` 永久保留；venv 仍在 target

## 明确不做

- 不把本切片称为完整 15.6 / 1.5 G05 完成
- 不做 A/B/C/D 对照，不宣称收益
- 不新建 Runtime、数据库或第二项目事实
- 不勾选 15.6；只推进 G05 最小可复现路径的实验范围
- 不伪造 Token、人工修订或成片

## 下一步（待执行）

1. 模型下载 + SHA 校验完成后启动 127.0.0.1 loopback server
2. 取 `docs/映序_V0.9.6_完整技术设计方案.md` 一段短摘录（记录 path/hash）作为授权资料
3. 在真实 Tauri 工作台配置本地端点；选中文本层做 helper 改写，记录 usage/token/latency
4. 候选→preview_change→采用的新 Revision 读回
5. 用当前项目真实渲染/预览帧与 FFmpeg 产物记录
6. 写 `experiments/reports/G05-2026-12-24-minimal-single-path.md`

状态：**not_run（准备中）**

## 2026-12-24 运行结果（partial）

- `experiments/g05/minimal-single-path.mjs` 已真实调用 loopback Qwen1.5B（HTTP 200）
- 授权资料：`docs/映序_V0.9.6_完整技术设计方案.md`，sha256 3d0bbdad…d468a0，摘录 290 chars
- 延迟 4575ms；usage prompt 199 / completion 147 / total 346
- **输出为英文翻译**，不是中文口播改写；质量不合格，不能算 G05 通过
- 尚未接入 UI 候选/preview_change/采用 Revision、真实预览/渲染；下一步需调整中文指令并续跑
- 结果：`experiments/reports/G05-2026-12-24-minimal-single-path.json`
- 临时 model/venv 保留在 target；local server PID 40784 / 127.0.0.1:12345

## 模型存放（2026-12-24 起）

- canonical 模型位置：`E:\models\qwen2.5-1.5b-instruct-q4_k_m.gguf`
- SHA-256 6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e
- 不再随 target 清理；当前 server 从该路径启动（PID 17636，127.0.0.1:12345）
- target 下旧源模型与 45 个分片已删除，只保留这一份 canonical

## 2026-12-24 UI 单路径推进

- v2 中文提示重试（5841ms/390 tokens）：中文输出但几乎照抄；未通过质量
- v3：用户价值文档段（137 chars）＋更严“用自己的话/2-3句/不照抄”提示 → HTTP200 1930ms/224 tokens，中文简洁改写
- 真实 UI：同一文档摘录填入脚本分镜文本层 → 通俗化 3229ms 中文 suggestion（偏长、术语仍多）→ 采用为候选文本 → 真实 preview_change → 候选差异 → 采用候选，**v26→v27**（`G05-2026-12-24-ui-adopt-v27.json`）
- 仍未做：真实预览帧/FFmpeg 渲染、A/B/C/D 对照与人工修订计数；G05/15.6 仍 partial

## 2026-12-24 真实 FFmpeg 渲染（v27）

- `autov render --project r4-remove-scene-undo-acceptance --revision rev-c2ec…-27 --fps 30 --font Microsoft YaHei=C:\Windows\Fonts\msyh.ttc`
- job `job-f61a4d489dc7ccf6fffa6a6d` succeeded 2/2；plan `plan-937441aa82fd6945e66fb1b1`
- rendered_video artifact `artifact-e40cfda77ae6e806854bbfad`，31,247 bytes，hash b3262ebf…f6046
- FFprobe: h264, 1280×720, 30/1 fps, 10.0s, 300 frames
- 真实成片证据 `reports/evidence/2026-12-24-g05-render-v27.mp4`
- 仍未做：真实 preview_frame CLI 输出（尝试的 `preview frame` 子命令语法不接受 --frame）、A/B/C/D 对照、同素材不同目标、人工修订/再交付记录；G05/15.6 仍 partial

## 2026-12-24 A/B/C/D 最小观察（n=1，仅探索）

- 同一授权文档摘录、同一模型/参数：A=无LLM原文基线；B=极简提示；C=审核/改写约束；D=C+明确受众偏好
- B 2446ms/197 tokens；C 1896ms/227 tokens；D 2353ms/237 tokens（A 无推理）
- 输出质量仍不稳定：B 基本照抄；C 略有改写但术语多；D 反而几乎原文
- 样本量 1、无随机化/盲评/用户研究，manualRevisions=0 只是本轮计数，不能作为价值或收益结论
- **G05 A/B/C/D 对照未通过；15.6 仍未勾选**
- 结果：`experiments/reports/G05-2026-12-24-abcd-minimal.json`

## 2026-12-24 preview frame CLI bug（源码修复，验证受阻）

- `autov preview frame ... --frame` 失败：`VALUE_FLAGS` 漏 `--frame`（Host `PreviewFrame` 与 execute_preview_frame 已存在）
- 已加 `--frame` 白名单并加 `preview_frame_accepts_frame_option` 回归测试；`cargo fmt --all -- --check` 通过
- `cargo test -p autov-app --bin autov ...` 无法编译：skia-bindings 0.159.0 找不到 LLVM/clang-cl；winget LLVM 安装长时间无结果已取消，LLVM 不存在
- **未构建新 autov.exe、未重试真实 preview frame 成功**：此修复待 LLVM/构建环境恢复后验证，不宣称 preview 完成

## 2026-12-24 preview frame CLI 修复已验证

- `--frame` 白名单修复经 `cargo test -p autov-app --bin autov preview_frame_accepts_frame_option` 验证：1 passed
- 用 target/llvm23 LLVM 与 target/curl-home ssl-no-revoke 成功 release build; dist autov.exe 已更新
- 真实 `autov preview frame` v27 frame0/30fps/Microsoft YaHei 返回 job `job-35abf970bd49d773c5d6229f` succeeded 1/1
- PNG artifact-9e8bf21eb72e9599ed283b58，5,323 bytes，content_hash 49cd7d445d4c828c5354e4bebe708199d7b4ab44af37022a1ac935b7f5efa7be
- 证据：`reports/evidence/2026-12-24-g05-preview-frame-v27.png` 与 `experiments/reports/G05-2026-12-24-preview-frame-v27.json`
- 15.6 仍不勾：还需完整 G05 5类样本、正式 A/B/C/D、多目标/人工修订/再交付等

## 2026-12-24 同素材不同目标 prompt 探针（失败）

- 同一 137 字文档摘录、同一 Qwen1.5B；仅用“研发培训”与“客户营销”两套 prompt（n=1）
- 培训 2037ms/188 tokens 输出重复“画龙点睛”；营销 1171ms/176 tokens 输出空泛“一键生成”口号
- 没有 review recipe / 组件组合选择，也没有分别的真实 UI/渲染
- **不满足 G05 第3场景（同素材不同目标），质量失败；15.6 仍未勾选**
- 结果：`experiments/reports/G05-2026-12-24-dual-goal-probe.json`

## 2026-12-24 局部修改：镜头时长 v28

- UI 将场景时长 5.00s → 6.00s → “预演时长修改” → 候选抽屉 “修改镜头时长 5.00→6.00 / 1对象 1场景 0警告” → 采用，**v27→v28**
- 真实 render v28：job-062c11cf5b3e3df2b34967b0 succeeded 2/2，artifact-23522ae9780e080d3e5b177e，31,787 bytes，hash 18261ea0…bd4e6
- ffprobe：11.000s、330 frames、1280×720、30fps；与 +1s 时长改动一致
- 证据：`experiments/reports/G05-2026-12-24-duration-change.json`、`...render-v28.json`、`reports/evidence/2026-12-24-g05-render-v28.mp4`
- 仍未做完整 G05 同素材不同目标/缺口拒绝/正式 A/B/C/D；15.6 未勾选

## 2026-12-24 缺口拒绝最小探针（partial）

- `autov asset attach` 不存在的 asset-g05-missing → exit1, missing_input, "asset ... was not found", stage content.attach
- `autov component-pack get g05-missing-pack 1.0.0` → exit0, content=null（仅未找到，不是错误契约）
- capability-disclosure 用非法 id 的 CLI 解析错误已剔除，不算缺口拒绝证据
- **未覆盖**：不支持的目标、缺少授权/未授权能力/缺素材的端到端拒绝与真实替代；G05/15.6 仍不通过

## 2026-12-24 preview frame vs final 对比（v27）

- 5 个抽样帧（0/30/90/150/299）：30、90 像素完全一致；其余最大差 12、MAE ≤0.0384（H.264 有损编码预期差异）
- 邻帧 149/151/298 比较更差（max 246），排除 off-by-one；非近似预览冒充
- 报告 `experiments/reports/G05-2026-12-24-preview-vs-final-v27.json`
- 仍不能勾 6.5：只抽样 5/300、字幕/取景等条件还未逐项全验；明确 partial

## 2026-12-25 全 300 帧预览验证发现 Host 资源耗尽边界

- 连续 preview 0–90 成功；91–93 失败（exit1）：Skia cannot load C:\Windows\Fonts\msyh.ttc。重试 91/150 仍失败
- 停止旧 Host、让 CLI 起新 Host（59288）后重试 frame91 成功（job-137293e7…）
- 结论：长寿命 Host 在约 91 次 preview 后状态相关字体失败；根因未定，未修复；重启可恢复
- 全 300 帧对比未完成；6.5 仍不勾。证据：experiments/reports/G05-2026-12-25-preview-font-exhaustion/

## 2026-12-25 字体缓存修复尝试（失败，已回退）

- 假设：反复 FontMgr::new_from_bytes 达到 Skia 内部上限；尝试加进程内 Typeface 缓存（按 path+sha）
- 编译成功并启动 target/release host：frame0 成功，随后 host 退出，CLI 起旧 dist host 并等待；未得到 120 帧成功
- 该改动未提交，已 `git checkout` 回退；dist host 仍为原版本并已恢复（PID 57632，CLI 可读 v28）
- **字体失效问题仍未修复；6.5 继续不勾**

## 2026-12-25 Typeface 缓存修复重试成功（更正上节）

- 上节失败原因是仅构建了 target/release host 而缺 sibling autov-worker.exe（Host 启动报 unsupported_capability），所以缓存修复从未被真正测试
- 构建 worker 后，新 Host 51092 连续生成 v27 **全部 300 帧 preview 成功**（此前后台旧 Host 在 91–106 处失败）
- 全 300 帧与 MP4 解码比较：144 帧像素完全一致，其余最大差 12、最小 PSNR 56.06 dB（H.264 有损误差）
- host+worker 已复制 dist，从 dist 启动新 Host 52376；frame150 preview succeeded
- 代码：providers/autov-providers/src/scene2d/fonts.rs 进程内按 (path, sha256) 缓存 Typeface
- 结果：experiments/reports/G05-2026-12-25-preview-vs-final-v27-all300.json
- 6.5 仍未勾（字幕/取景等条件还未逐项全验）

## 2027-01-01 G05 一次性 AI 价值 Harness 正式化（1.5）

- 新增 `experiments/g05/harness/`：授权 brief、reviewed harness ComponentPack/Recipe、KnowledgePack、端到端运行器 `run-g05-harness.mjs`、交互确认辅助 `pty-run.cjs` 与 README。
- 真实运行：brief→4 条知识注册与真实 `knowledge search`→Qwen 结构化分镜（1 次、447 tokens）→MCP `plan_recipe`→adopt→Worker/Skia 真实 render→Windows SAPI 旁白→真实本地导入 job→FFmpeg 合成。
- 结果：6.0s、1920×1080、30fps、180 帧 H.264 + AAC；旁白 5.742s；最终 MP4 81695 bytes；完整 ID/hash/usage 在 `experiments/reports/G05-2027-01-01-harness-run.json`。
- 失败保留：严格“两到三句”校验时 Qwen 两次只输出 1 句 22 字，Harness 真实失败；随后把自编 brief/recipe 调为 6 秒、一到两句，并保留失败 JSON。另保留既有 v27→v28 人工修订与 A/B/C/D partial 证据。
- 边界：音频合成是 Harness FFmpeg 步骤，不是 Production SourceClip/音频合同；fixture 不是 11.5 正式 ScenarioKit；G05 整体仍 in_progress，未宣称完整收益/A-B-C-D/15.6 通过。
- 报告：`experiments/reports/G05-2027-01-01-harness.md`。
