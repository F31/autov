# ADR：Production 导入旁白音频与 Worker 图片输入句柄

- 日期：2027-01-02
- 状态：已采用并实现（12.1 部分）
- 范围：Base / 12.1 黄金 A；不涉及 Speech S、生成式 AI、3D 或 P1

## 背景

12.1 黄金 A 要求 `口播导入或采用音频/Cue → 预览 → 16:9 MP4＋字幕＋来源`，且 Base 导入旁白路径不依赖 TTS。现状是：

- `Composition` 已有 Audio Track / Asset item，但 Production 编译器只产生 `Scene2D Render → MediaCompose`，`MediaEncodeSpec` 没有音频输入，Job 永远把 `audio_input_path` 等音频字段填成空。
- MediaCompose Provider 已真实支持单/多音频输入、atrim、增益、响度与 AAC 封装，可直接复用；缺口在 Production 合同、编译与受控文件传递。
- Scene2D Renderer 会把未静音 Audio Track 视为不支持，而 Production 文案又要由音频合成出片；视觉 Renderer 与音频合成器职责需要分离。
- Worker 的 Render 任务只传字体句柄，图片层没有受控输入路径，真实 Worker 在生产中渲染图片会失败。

## 决策

1. **Plan 里只放音频内容哈希**：`MediaEncodeSpec` 新增可选 `audio_input: Option<MediaEncodeAudioInput { content_hash }>`，带 serde default，不改变旧计划反序列化；没有新表、新 Schema 版本或新 API。
2. **最小旁白时序**：Production 只接受一条“活动 Audio Track 上的单个 Asset item”：从 0 开始、覆盖解析后的完整时间轴、默认速度；`source_range` 可为空或为 `[0, timeline]`。静音 Audio Track 忽略；多个 item 或偏移/裁剪明确拒绝，不静默混音或截断。
3. **旁白信息进入计划身份**：音频内容哈希还写入 `input_asset_hashes["audio:narration"]`；编译输入的 `audio_sample_rate` 必须由 Host 探测真实音频后提供，编译器据此生成 `MuxTimestampPlan` 与音频样本范围。TTS 不在该路径上。
4. **原始素材才可进入正式音频**：`plan::create_production_plan` 基于 Revision 原始 Composition 检查活动 Audio Track 的 Asset，必须存在与引用哈希一致的 Original 或 Mezzanine Representation；只有 Proxy 时拒绝编译。图片层沿用既有 Original/Mezzanine 检查。
5. **Job 从受管 Blob 解析音频**：Job 以内容哈希校验 Blob、读取路径、探测音频流（存在、采样率与计划一致、长度覆盖时间轴）后只把路径交给 MediaCompose。Worker 的 Compose 任务把音频作为 `input-audio` 文件句柄传递，Worker 校验哈希后才允许 FFmpeg 读取。
6. **视觉 Renderer 与音频合成分离**：编译器传给 `Scene2D Renderer` 的 RenderSpec Composition 移除 Audio Track；音频由 `MediaCompose` 节点消费。Overlay/Caption 仍不静默忽略。预览与生产继续共享同一渲染基础（同样移除音频轨），预览不出音频。
7. **Worker 图片输入受控**：Worker 协议 v5 的 Render 任务新增默认空的 `images: Vec<WorkerRenderImage { content_hash, path }>`。Host 通过 `BlobImageResolver` 在受管 Blob 中校验并解析图片，再转换为哈希文件句柄；Worker 校验句柄哈希，用内容哈希到路径的映射构造 Renderer 图片解析器。Worker 不打开 SQLite，也不接受请求之外的图片路径。
8. **Production 视频 SourceClip**：非静音 Overlay 轨上的 Asset item 编译为 `MediaEncodeSpec.video_clips`（内容哈希、相对成片帧的 start_frame/frame_count、source_start_frame）；item 的起点/时长/源起点必须精确对齐输出帧，重叠片段拒绝，避免隐式 z-order。Job 从受管 Blob 校验/探测视频（Original/Mezzanine、宽高/帧率/长度匹配）后经 MediaCompose 的 `video_inputs` 与 Worker 哈希文件句柄交给 FFmpeg；FFmpeg 以 `trim`/`setpts`/`overlay` 按帧叠加到场景帧。Worker 协议升到 v6。
9. **视频 SourceClip 预览**：请求帧被全画幅视频 SourceClip 覆盖时，Host 编译一个 Preview purpose 的 MediaOp Decode 计划（输入只带视频内容哈希）；Job 从受管 Blob 解析路径、Decode 对应源帧并登记为 PreviewFrame PNG，不创建 Revision/交付。未被视频覆盖的帧继续由 Scene2D Renderer 渲染，可包含场景交叉淡化。预览与最终合成对该全画幅不透明源片段语义一致；不支持视频 inset/缩放/透明叠加等更复杂预览合成。

## 备选与取舍

- **把音频路径直接写进 Plan**：会使计划和哈希依赖机器路径，拒绝。
- **只扩展 MediaOp 拼接而不改 Production**：9.5 已借此关闭其范围，但 12.1 的“旁白驱动时间轴、预览与正式生产同一渲染语义、正式验收覆盖旁白”仍需要 Production 真正出带音频成片；9.5 的证据不能冒充 12.1。
- **允许 Worker 直接读取工作区 Blob**：会把受控输入扩大为任意工作区文件访问，拒绝。
- **在 Scene2D Renderer 里保留对未静音 Audio Track 的拒绝**：会迫使生产 Plan 不能把音频与画面组合；改由 Compiler 分离职责、MediaCompose 消费音频更符合现有节点分工。
- **本轮实现多条音频混音/增益/淡入淡出**：MediaCompose 已具备字段，但 Production 编排、锁与验收尚未定义；先实现最小单旁白路径，复杂混音保持未支持。

## 后果与限制

- 12.1 的旁白导入、音频进入真实 Production、预览、字幕、验收与 PublishKit 溯源已可真实运行。
- **12.1 已通过**：真实统一 E2E 覆盖 PPTX/PDF/PNG/MP4、作者 Cue、Production 旁白音频、视频 SourceClip、场景交叉淡化、视频帧预览、字幕、技术验收与 PublishKit 来源。范围限制：视频 SourceClip 仅支持不透明全画幅且尺寸/帧率匹配；预览视频采用源帧解码语义；未实现可选转场类型与三路以上重叠；文档损失以 ImportReport 为权威，不绑定 Production `conversion_losses`。
- 本轮没有自动把文档导入损失写入 Production `conversion_losses`；ImportReport 的真实损失已进入证据，Production 自身未发生有损变换时保持空列表。后续若要求“导入损失→生产损失”绑定，需要另立字段/追溯关系。
- 没有真实客户素材、真实用户测试、H0 设备、真实 TTS 或发布评审结论。

## 验证

- `cargo test -p autov-core --test compiler_contract`：16 passed（含旁白计划、视频 SourceClip 帧对齐与偏移拒绝）。
- `cargo test -p autov-app --test worker_process_contract`：13 passed（Worker 协议 v6 与文件句柄）。
- `cargo test -p autov-app --test golden_a_contract`：2 passed，真实链路见 [黄金 A 12.1 报告](S1-2027-01-02-v096-golden-a-narration-12.1.md)。
- `cargo test -p autov-app --test acceptance_report_contract`：9 passed。
- `cargo test -p autov-providers --test skia_render`：12 passed（含交叉淡化像素测试）。
- `cargo test -p autov-providers --test media_provider`：25 passed（含真实 FFmpeg 视频 SourceClip 帧级叠加像素测试）。
- `cargo test -p autov-app --test component_pack_contract golden_b`：3 passed。
- `cargo test -p autov-app --test preview_frame_e2e`：1 passed。
- 全量 `cargo test --workspace`：108 个 result set，693 passed / 0 failed / 2 ignored。
