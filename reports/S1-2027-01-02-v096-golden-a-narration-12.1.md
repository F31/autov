# 黄金 A（12.1）阶段验收：真实导入、旁白驱动时间轴、预览与成片

- 日期：2027-01-02
- 任务：`build-base-v092#12.1`
- 结论：**12.1 通过**。真实 Base 链路已覆盖“PPTX/PDF/图片/视频导入 → 文档页/转场/视频 SourceClip + 作者旁白 Cue → 预览 → 16:9 带旁白 MP4 → 字幕 → 技术验收 → PublishKit 来源”，不依赖 TTS；导入损失由真实 ImportReport 报告，Proxy 不进入正式输出。
- 相关 ADR：[Production 导入旁白音频与 Worker 图片输入句柄](../reports/ADR-2027-01-02-v096-production-narration-audio.md)

## 1. 本轮实现

### Production 真实音频

- `MediaEncodeSpec` 新增可选 `audio_input { content_hash }`。Plan 只含内容哈希，不写机器路径；哈希也进入 `input_asset_hashes["audio:narration"]`。
- Production Compiler 从 Composition 的活动 Audio Track 解析单个 Asset item：必须从 0 开始、覆盖完整解析时间轴、默认速度；`source_range` 只接受空或 `[0, timeline]`。多个 item、偏移、裁剪明确拒绝。
- Host 在编译前探测真实导入音频的采样率；编译器生成 `MuxTimestampPlan` 与全时间轴音频样本范围。
- Job 从受管 Blob 以内容哈希校验并探测音频（真实有音频流、采样率一致、长度覆盖时间轴）后交给现有 MediaCompose，复用其 atrim 与 AAC 封装；Worker 通过 `input-audio` 哈希文件句柄读取音频。
- `plan::create_production_plan` 对活动 Audio Track 强制 Original / Mezzanine Representation；Proxy-only 音频在正式编译阶段被拒绝。

### 视觉 Renderer 与音频分离、Worker 图片句柄

- Compiler 传给 Scene2D Renderer 的 RenderSpec Composition 移除 Audio Track；音频改由 MediaCompose 消费。Overlay/Caption 仍不会被静默忽略。
- Worker 协议由 v4 升到 v5：Render 任务可携带 Host 解析的图片 `content_hash + path` 列表。Host 在受管 Blob 中校验并解析图片，转换为哈希文件句柄；Worker 校验后以内容哈希映射构造 Renderer 图片解析器，不访问数据库或任意未声明路径。
- 真实 Worker 现在可渲染 `ImageLayer`；本测试的真实页面和预览均使用了导入 PNG。
- **视觉转场**：Scene2D Renderer 对恰好覆盖同一时刻的两个场景按重叠区间做线性 alpha 交叉淡化；重叠起点为前一场景，区间中点混合两场景，前一场景结束后为后一场景。三路以上重叠回退到原有活动 placement 规则，本轮未定义多路转场。
- **视频 SourceClip**：非静音 Overlay 轨上的 Asset item 由 Compiler 编译为 `MediaEncodeSpec.video_clips`（内容哈希、输出帧起点、帧数、源起始帧）；时间与源范围必须精确对齐输出帧，重叠片段拒绝。Job 校验/探测真实视频（Original/Mezzanine、尺寸、帧率、长度）后经 Worker 哈希文件句柄交给 MediaCompose；FFmpeg 以帧级 trim/setpts 与 overlay 渐变叠加到已渲染场景帧，再与导入旁白音频一起编码。Worker 协议升到 v6。

### 作者 Cue 驱动时间轴

- 真实导入旁白 WAV 后，通过 `RegisterAuthorSubtitle` 注册 3 条作者 SRT Cue。
- 测试用真实 Cue 边界（0 / 1867 / 3733 / 5733 ms）与每处 4 帧转场重叠计算场景时长；最终时间轴解析为 **172 帧 @30fps（5.7333s）**，小于旁白真实时长 5.7425s。
- 导入旁白从样本 0 覆盖时间轴；Production Plan 的 `mux_timing` 使用真实 22050 Hz 采样率，音频结束时样本不超过原始 WAV 的 126,623 样本。
- 该路径不调用 TTS；旁白是既有 WAV 文件，经 Base 本地导入进入生产。

## 2. 真实 E2E

测试：`apps/autov-app/tests/golden_a_contract.rs::golden_a_import_narration_cue_timeline_preview_subtitles_and_publish_kit`（1 passed，约 16s）。

真实输入（仓库夹具）：

| 输入 | 大小 | sha256 | 用途 |
|---|---:|---|---|
| `experiments/g03_docs/fixtures/pptx_content.pptx` | 64,413 | `6c6cd90b…e77649a9` | 真实 PPTX 内容导入、标题/正文进入第 1 页 |
| `experiments/g03_docs/fixtures/pdf_text.pdf` | 3,065 | `5cc3292d…7ba35156e` | 真实 PDF 内容导入、正文进入第 2 页 |
| `apps/autov-app/tests/fixtures/frame_720p.png` | 5,358 | `d7123a51…3bac97b4` | 真实 PNG 导入，作为第 1 页背景 |
| `experiments/reports/evidence/G05-2027-01-01-harness-narration.wav` | 253,290 | `9cbec1d4…1dc2cf3d` | 真实 SAPI 生成的中文旁白 WAV；本路径只导入，不调用 TTS |
| `examples/golden-a/insert-720p.mp4` | 216,720 | `af107be5…3cf581f` | 真实 H.264 720p30 2s 视频片段，作为 Production SourceClip 输入 |

链路：

1. 真实 Worker + FFmpeg + LocalFileImportProvider，启动真实 HostService（带可信批准路径）。
2. 5 个本地导入 Job 成功：PPTX、PDF、PNG、WAV、MP4 均登记 ImportReport、Asset 与 Original Representation；PPTX 的文档内容报告确认真实正文、标题/大纲与转换损失非空；PDF 文本块均带页码定位；WAV 为 `audio/wav`；MP4 为真实 720p30 视频。
3. 注册 3 条作者字幕 Cue，读取真实 Cue 时间构造 Composition：3 个文档页场景、2 处 4 帧转场重叠、单条活动旁白音频轨道、Overlay 轨视频 SourceClip（第 60–119 帧）。
4. `CreateProductionPlan` 成功：Plan 绑定 WAV 内容哈希、`audio:narration` 输入哈希、22050Hz mux timing、172 帧；随后真实 Production Job 成功。
5. 真实 Probe：成片为 1280×720（16:9）、H.264 + AAC，`has_audio=true`，采样率 22050Hz，时长落在旁白预算内（约 5.73s）。
6. 真实 `CreateAcceptanceReport`：Production 技术 `Passed`、project/revision/goal 非空、所有 required output 满足、review `Pending`、delivery `ReadyForReview`。
7. 真实 `PreviewFrame(70)`（视频 SourceClip 覆盖帧，经 Preview purpose 的 MediaOp Decode 计划真实解码源帧）输出 1280×720 PNG；转场区间内 `PreviewFrame(57)` 真实成功并输出交叉淡化 PNG；项目 head Revision 未变化。
8. 真实 MediaOp Subtitle 使用已注册 Cue 将中文字幕烧录进 Production 成片，保留旁白音频；Probe 确认真实 1280×720 带音频 MP4；该 MediaOp Job 生成技术 `Passed` AcceptanceReport。
9. 真实 `SaveDeliveryProfile` + `CreateDeliveryRevision` + `write_publish_kit` + `verify_publish_kit_directory`：PublishKit v1 含真实字幕成片、作者 SRT、封面、来源 provenance；provenance 引用真实 Production 与 Subtitle artifact。
10. Proxy 负例：手工登记仅含 Proxy Representation 的 WAV Asset，真实创建项目后 `CreateProductionPlan` 返回 `ValidationFailed`，明确要求 Original/Mezzanine；Proxy 未进入正式生产。

### 视频 SourceClip E2E

测试：`golden_a_video_source_clip_compiles_and_composites_with_narration`（1 passed，约 11s）。

- 真实导入 720p30 2s H.264 视频与 22050Hz 旁白 WAV；Composition 在同一 172 帧时间轴上放置 Overlay 轨视频 item（第 60–119 帧，源帧 0–59）与旁白音频。
- Production Plan 编译出 1 条 `video_clips`：内容哈希=导入视频、`start_frame=60`、`frame_count=60`、`source_start_frame=0`；`input_asset_hashes["video:source-0"]` 与音频输入哈希同时存在。
- 真实 Production Job 成功；Probe 确认真实 1280×720、含旁白音频、22050Hz、AAC；生成的真实技术 AcceptanceReport 为 `Passed` 且 project/revision 匹配。
- Provider 级像素测试 `real_ffmpeg_compose_overlays_video_source_clip_at_exact_frames` 在真实 FFmpeg 输出上确认片段前/中/后的画面分别回到场景、显示视频叠加、回到场景。
- 视频片段外的 `PreviewFrame(10)` 正常输出场景 PNG；视频片段覆盖的 `PreviewFrame(70)` 通过 Preview purpose 的 MediaOp Decode 计划解码 SourceClip 对应源帧，输出 1280×720 真实 PNG，且与场景预览不同；预览 Plan 绑定视频内容哈希与 Decode 节点，不创建 Revision/交付。

## 3. 回归与门禁

- `cargo test -p autov-core --test compiler_contract`：16 passed
- `cargo test -p autov-app --test golden_a_contract`：2 passed（页面/旁白链路与视频 SourceClip 链路）
- `cargo test -p autov-app --test worker_process_contract`：13 passed（协议 v6）
- `cargo test -p autov-providers --test media_provider`：25 passed
- `cargo test -p autov-app --test acceptance_report_contract`：9 passed
- `cargo test -p autov-providers --test skia_render`：12 passed（含像素级交叉淡化测试）
- `cargo test -p autov-app --test component_pack_contract golden_b`：3 passed
- `cargo test -p autov-app --test preview_frame_e2e`：1 passed
- 全量 `cargo test --workspace`：108 个 result set，**693 passed / 0 failed / 2 ignored**（2 个 ignored 是外部公开网络/用户输入相关测试）。

## 4. 范围注记

- **视频 SourceClip**：仅支持不透明、全画幅、输出画布尺寸与帧率匹配的导入视频 Asset item；不支持缩放/局部叠加、片段音频混入、变速或三路以上重叠。预览对覆盖帧直接解码对应源帧（全画幅视频在该时刻覆盖场景），非覆盖帧继续走 Scene2D 渲染/交叉淡化；该语义与最终合成一致。
- **视觉转场**：重叠双场景按线性 alpha 交叉淡化；未实现用户可选转场类型（擦除/推移等）与三路以上重叠语义。
- **转换损失**：ImportReport 是文档导入损失的真实权威记录（本测试真实断言 PPTX 损失非空、PDF 页码定位）；Production 自身没有文档到页面的有损转换，`conversion_losses` 保持空列表，不伪造绑定。
- 本轮没有真实客户/课程素材、真实桌面/用户测试、H0 无独显设备、实际 TTS 或发布评审结论；这些属于其他任务/发布门禁。
- 12.1 验收通过并勾选。
