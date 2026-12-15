# G02 增量报告：H.264/AAC 封装与音画同步探针

- 实验：G02 — 媒体/时间 oracle
- 状态：in_progress（G02 整体未通过）
- 对应任务：`build-base-v092#1.3`（未完成）
- 计划：`experiments/plans/G02.md`
- 工具链锁：`experiments/tools/ffmpeg.lock.yaml`
- 日期：2026-12-15（UTC+08:00）

## 目标与假设

验证软件 H.264 视频与 AAC 音频封装进 MP4 后的真实解码行为：视频闪光帧与音频脉冲在同一时间基对齐；ffprobe 报告的编码、帧率、采样率符合 fixture 预期；解码后的视频帧数与帧身份保持，音频脉冲位置可测量。

## 输入与 Fixture

- 视频：60 帧 64x64、30fps；第 15、45 帧为高亮白色闪光帧，其余为暗帧。
- 音频：48kHz mono 2 秒；脉冲起始样本为 24000、72000，长度 96 个样本，由 G02 WAV 生成器生成。
- 编码：视频使用软件 `libopenh264`，音频使用 FFmpeg native `aac`，封装为 MP4；同时设置 `-fps_mode cfr -r 30`。

## 执行命令

```text
AUTOV_FFMPEG=<path-to-ffmpeg.exe> cargo run --quiet --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_av_sync_probe
```

ffprobe 由 `AUTOV_FFPROBE` 或与 FFmpeg 同目录的 `ffprobe` 自动定位。

## 实际结果与预登记阈值

| 检查 | 预登记要求 | 实际结果 | 判定 |
|---|---|---|---|
| 视频流 | H.264、30/1 fps | `codec_name=h264`、`r_frame_rate=30/1` | 通过 |
| 音频流 | AAC、48kHz | `codec_name=aac`、`sample_rate=48000` | 通过 |
| 视频帧 | 60 帧，闪光帧 15、45 | 解码 60 帧，闪光帧 `[15, 45]` | 通过 |
| 音频脉冲 | 可识别两个脉冲，位于 24000/72000 样本 | 解码样本 96256，脉冲起始 `[24000, 72000]` | 通过 |
| 音画同步 | 绝对偏差 ≤50ms（§21.4 初始目标） | 两个事件均 0.0ms，最大 0.000ms | 通过 |

> 实际输出摘要：
>
> ```text
> video: decoded_frames=60, flash_frames=[15, 45]
> audio: decoded_samples=96256, pulse_starts=[24000, 72000], pulse_amplitude=28000
> sync: offsets_ms=[0.0, 0.0], max_abs_offset_ms=0.000, threshold_ms=50.0, result=pass
> ```

解码后的音频有 96256 个样本（比源多 256 个），但两个脉冲仍位于 24000/72000；该额外尾部样本说明编码 padding 仍需在后续长时间/实际容器用例中单独跟踪，不能据此宣称所有场景无偏差。

## 未测项与限制

- 只测试 2 秒、64x64、30fps、单声道、软件 `libopenh264` + native AAC 的单个 fixture；
- 未测硬件编码器、其他音频/视频编码器、VFR 视频、转场/速度；
- 未测长片时基漂移、MP4 edit list/编码 delay/padding 的帧级/包级完整审计；
- 未完成 fixture 文件与哈希 manifest 固定；
- 未测透明 Alpha、Rec.709 色块/渐变与合成。

## 结论与下一步

- 该 fixture 上的 H.264/AAC 封装、ffprobe 元数据、视频帧数和音画事件同步通过；G02 仍为 `in_progress`，任务 1.3 不勾选。
- 下一步：补齐 VFR、速度/转场、Alpha/色彩 fixture 与固定 manifest，继续完成 G02 其余矩阵。
