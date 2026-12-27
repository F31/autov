# 6.8 Encoder capability probe via media.ops Worker/Host API（partial）

## 已完成

- `MediaOpRequest::ProbeEncoders` / `MediaOpResult::ProbeEncoders { report }`：
  - 复用既有 media.ops Worker RPC；
  - `input_sources` 为空；
  - output_path=None / output_target 为空（不是文件型 Job final artifact）。
- `FfmpegMediaProvider` MediaOpsProvider dispatch：
  - ProbeEncoders → probe_video_encoders(cancel)。
- Job MediaOp 分支：
  - ProbeEncoders 明确拒绝为 final artifact（不是文件输出）。
- worker binary：
  - 空 output_target 跳过 `validate_output_path`；
  - 原有 source handles/结果路径校验对 ProbeEncoders 无影响。
- Host API：
  - `HostRequest::ProbeVideoEncoders`（无参数）
  - `HostResponse::VideoEncoderCapabilities(VideoEncoderCapabilityReport)`
  - service 通过 `providers.media_ops.execute(MediaOpRequest::ProbeEncoders)`。

## 验证

- `cargo check --locked --release --workspace --all-targets`：通过
- 扩展真实 child worker MediaOp 测试，追加 `MediaOpRequest::ProbeEncoders`：
  - result.report.software_default=libopenh264；
  - software_listed=true；
  - software_probe_ok=true；
  - 目标测试 passed（实际跑完 six-op + probe，14.16s）。
- 上一完整 release full：**476 passed / 0 failed / 2 ignored**
  （本轮未再跑 full；仅目标 worker 测试）。

## 仍未完成

- 真正无独显 H0 环境真实样片；
- encoder probe report 未持久化进 capability/device registry；
- selection 未接 Plan/Job 持久记录；
- h264_mf/qsv 设备归属未确认；
- 未做 bitrate/颜色/画质等价。
