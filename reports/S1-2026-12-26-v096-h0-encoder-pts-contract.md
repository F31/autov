# 6.8 Encoder probe 输出时间合同（partial）

## 已完成

在 `probe_one_encoder` 现有输出合同（has_video、256x256、2帧）上追加：

- `frame_rate == 30/1`
- 必须存在 `video_time_base`
- 两帧 PTS 差按 `video_time_base` 换算必须精确等于 `1/30` 秒。

仍使用 libopenh264 作为软件默认；硬件候选仅 probe，不改生产路径。

## 验证（本机）

- libopenh264 / h264_nvenc / h264_qsv / h264_mf：encode probe true
- h264_amf / d3d12va / vaapi / vulkan：false
- `real_ffmpeg_encoder_probe_reports_software_and_hardware_candidates`：passed
- 上一完整 release full：**476 passed / 0 failed / 2 ignored**
  （本轮 PTS 合同改动后尝试 full 又遇 LNK1104，未到断言；待干净环境复验）

## 仍未完成

- 无独显 H0 环境真实样片；
- bitrate/颜色/画质等价与候选编码器设备归属；
- selection 接入 Plan/Job；
- capability/device registry。
