# G02 增量报告：Alpha 合成与 Rec.709 色彩探针

- 实验：G02 — 媒体/时间 oracle
- 状态：in_progress（G02 整体未通过）
- 对应任务：`build-base-v092#1.3`（未完成）
- 计划：`experiments/plans/G02.md`
- 工具链锁：`experiments/tools/ffmpeg.lock.yaml`
- 日期：2026-12-15（UTC+08:00）

## 目标与假设

验证 50% Alpha 素材的 PNG 无损读写与黑/白底合成，验证 Rec.709 元数据能被写入并被 ffprobe 读出，验证软件 H.264 编码后的实心色块/灰度渐变在已登记容差内保持正确。

## 阈值登记

具体阈值在探针首次运行前加入 `experiments/plans/G02.md`：

- PNG RGBA 往返完全一致（0 容差）；
- 50% Alpha 红色块在黑/白底中心每通道误差 ≤2；透明区域每通道误差 ≤1；
- Rec.709 元数据必须完整；
- 实心色块与灰度渐变采样每通道误差 ≤12，灰度单调。

## 输入与 Fixture

- 64x64 RGBA：透明背景，中央 32x32 红色块 `(255,0,0,128)`；
- 64x64 RGB：上半部红/绿/蓝/灰四个 16px 色块，下半部水平灰度渐变；
- 背景：64x64 黑/白 RGB；
- 编码：软件 `libopenh264`，`-pix_fmt yuv420p`，通过 `h264_metadata` 写入 H.264 VUI 的 primaries/transfer/matrix/range，同时设置容器色彩标签。

## 执行命令

```text
AUTOV_FFMPEG=<path-to-ffmpeg.exe> cargo run --quiet --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_alpha_color_probe
```

## 初始失败与修复

- 首次运行失败：ffprobe 报告 `color_transfer=unknown`、`color_primaries=unknown`，即使 FFmpeg CLI 已设置 `-color_trc bt709`、`-color_primaries bt709`。
- 根因：所选 `libopenh264` 编码路径没有把这两项写入 H.264 码流元数据。
- 修复：在编码输出上应用 `h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0`，将真实编码元数据写为 BT.709。
- 修复后重新验证通过；没有放宽任何阈值。

## 实际结果

```text
alpha: png rgba round-trip exact, outer transparency preserved
alpha/black: center=[128,0,0], expected=[128,0,0], channel_error=0, outer=[0,0,0], outer_error=0
alpha/white: center=[255,127,127], expected=[255,127,127], channel_error=0, outer=[255,255,255], outer_error=0
color metadata:
  pix_fmt=yuv420p
  color_range=tv
  color_space=bt709
  color_transfer=bt709
  color_primaries=bt709
color bars: max_channel_error=1, tolerance=12, result=pass
gradient: max_channel_error=2, tolerance=12, monotonic=true, result=pass
```

## 未测项与限制

- 只覆盖单个 64x64、单帧、8-bit yuv420p、软件 `libopenh264` fixture；
- 未覆盖多 Alpha 级/边缘抗锯齿/预乘与非预乘源、HDR/10-bit、硬件编码器、跨设备一致性；
- 未验证长时间片色彩漂移、输出文件外部播放器一致性、完整 Rec.709 元数据传播到所有分发格式；
- 速度、转场与固定 fixture manifest 仍未完成。

## 结论与下一步

- Alpha 往返/合成与 Rec.709 色块/渐变验证通过；G02 仍为 `in_progress`，任务 1.3 不勾选。
- 下一步：补齐速度/转场探针与固定 fixture 文件/哈希 manifest，完成 G02 剩余矩阵。
