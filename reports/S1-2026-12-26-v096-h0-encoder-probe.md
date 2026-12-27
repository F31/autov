# 6.8 H0 软件编码基线与硬件编码探测（partial）

## 已完成

- 新合同 `contracts/autov-contracts/src/media_encoder.rs`：
  - `VideoEncoderKind { Software, HardwareCandidate, Platform }`
  - `VideoEncoderProbe { encoder, kind, listed, encode_probe_ok, detail }`
  - `VideoEncoderCapabilityReport { software_default, software_listed,
    software_probe_ok, encoders }`
- `FfmpegMediaProvider::probe_video_encoders`：
  - `ffmpeg -hide_banner -encoders` 解析可用列表；
  - 软件基线 `libopenh264`；
  - 候选：h264_nvenc / h264_qsv / h264_amf / h264_d3d12va /
    h264_vaapi / h264_vulkan / h264_mf；
  - 对每个 listed 候选执行真实小样编码 probe：
    `color=black 256x256 30fps 2帧 → yuv420p → encoder → temp MP4`，
    然后用 ffprobe 验证输出 has_video、256x256、video_pts 恰为 2 帧；
  - 记录成功/失败及 stderr tail（输出合同不符也会失败）；
  - 默认编码器仍是 `libopenh264`，未切换任何生产路径。

## 本机实测（2026-12-27）

设备：

- Intel(R) Graphics
- NVIDIA GeForce RTX 5090 Laptop GPU

FFmpeg encoder probe：

- libopenh264 → encode probe true
- h264_nvenc → true
- h264_qsv → true
- h264_amf → false（amfrt64.dll 无法打开）
- h264_d3d12va → false（pix_fmt 转换失败）
- h264_vaapi → false（pix_fmt 转换失败）
- h264_vulkan → false（pix_fmt 转换失败）
- h264_mf → platform candidate true

软件默认：`libopenh264`，software_probe_ok=true。

注意：这里只证明小样 encode probe 可打开/返回成功；不声称 GPU 加速、
性能或与软件路径质量等价，也不把 h264_mf 成功当作已验证硬件编码。

## 验证

- 新真实测试
  `real_ffmpeg_encoder_probe_reports_software_and_hardware_candidates`：passed
- 发现并修复 `probe_video_frame_pts` 对额外 CSV 列的脆弱性：
  h264_mf 的 ffprobe 行可能是 `1,0,`，现只取前两列 key_frame,pts；
- 原 `real_skia_compose_probe_ffmpeg_pipeline` 回归：passed；
- release full workspace：**476 passed / 0 failed / 2 ignored**
  （多次 LNK1104 重试后成功）。

## 6.8 仍未勾

- 本机有独显，未在真正无独显 H0 设备上跑真实样片；
- 未实现自动软件回退选择/记录到 Job/Plan（当前仅探测 API）；
- 候选输出当前只验证 has_video/256x256/2帧 PTS，未验证时间戳/质量等价；
- 未做硬件设备归属确认（尤其 h264_mf/qsv）；
- 未集成到 capability registry / device registry。
