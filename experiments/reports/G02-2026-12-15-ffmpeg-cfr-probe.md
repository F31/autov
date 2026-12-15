# G02 增量报告：FFmpeg 软件 H.264 CFR 精确裁剪探针

- 实验：G02 — 媒体/时间 oracle
- 状态：in_progress（G02 整体未通过）
- 对应任务：`build-base-v092#1.3`（未完成）
- 计划：`experiments/plans/G02.md`
- 工具链锁：`experiments/tools/ffmpeg.lock.yaml`
- 日期：2026-12-15（UTC+08:00）

## 目标与假设

验证选定 FFmpeg 构建能以软件路径（libopenh264）编码 H.264 视频，并验证我们的帧边界 oracle 取出的 `[10/30, 20/30)` 秒对应帧 10..19；编码、裁剪、重新编码、解码后帧数与帧身份必须与 oracle 完全一致。

## 环境与版本

- Windows 11 64 位，32 GB RAM，Intel Ultra 9 275HX。
- FFmpeg 包：`BtbN.FFmpeg.LGPL.Shared.8.1`，版本 `8.1.3-20261031`；二进制字符串 `n8.1.3-27-g8dca1586f4-20261031`。
- 安装来源：winget；安装包 SHA-256 与 ffmpeg/ffprobe 二进制 SHA-256 记录在工具链锁文件；本机路径不进入仓库，探针通过 `AUTOV_FFMPEG` 环境变量定位。
- 许可证：包声明 LGPL-2.1；配置启用 `libopenh264`，未启用 `libx264`/`libx265`。生产分发前的完整 SBOM 与组件许可复核尚未完成。
- 本构建包含软件 H.264 编码器 `libopenh264`，AAC、PNG、PCM 编码器；支持 `h264_mf`、`h264_nvenc` 等候选硬件/平台路径（本次未测）。

## 输入与 Fixture

- 探针生成 64 帧 64x64 RGB24 索引帧：每帧顶部以 8 个黑白块编码帧号 0..63，其余为灰色背景。
- FFmpeg 读取 rawvideo，使用 `-c:v libopenh264`、`-pix_fmt yuv420p`、`-b:v 2M`、`-fps_mode cfr -r 30` 编码为 MP4。
- 使用 oracle 计算 `TimeInterval{ start: 10/30 s, end: 20/30 s }`，`fps=30/1`，得到 `first_frame=10`、`end_frame_exclusive=20`、`frame_count=10`。
- 用 `trim=start_frame=10:end_frame=20,setpts=PTS-STARTPTS` 裁剪并重新编码为 H.264；再解码为 RGB24 并读取帧号。

## 执行命令与实际结果

```text
AUTOV_FFMPEG=<path-to-ffmpeg.exe> cargo run --quiet --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_cfr_probe
```

实际输出：

```text
source: expected_frames=64, decoded_frames=64, indices=0..=63, identity=ok
trim: interval=10/30..20/30 s, first_frame=10, end_frame_exclusive=20, frame_count=10
trimmed: decoded_frames=10, indices=10..=19, identity=ok
```

- 源视频：64 帧全部解码，帧号 0..63 连续且身份一致。
- 裁剪输出：10 帧，帧号 10..19 连续且身份一致；无额外帧或丢帧。
- 软件编码器 `libopenh264` 可用；初次编码/裁剪/解码均成功。
- 初次探针输出曾把 `decoded_frames` 打印为 `FRAME_COUNT - 1`（显示错误，实际验证计数为 64）；已修正为实际解码计数，上述输出为修复后的结果。

## 失败、异常与未测项

- 首次构建缺少 `AUTOV_FFMPEG` 时未执行；设置环境变量后真实 FFmpeg 路径运行成功。
- 尚未验证：
  - ffprobe 的流元数据（codec_name、r_frame_rate、avg_frame_rate、time_base 等）自动断言；
  - VFR 媒体生成与映射、速度、转场、裁剪/拼接的完整媒体 fixture；
  - 透明 Alpha、Rec.709 色块/渐变与黑/白/彩底合成；
  - AAC/音频 mux、编码 delay/padding、音画同步阈值；
  - 长时间片时钟漂移、精确模式与近似模式区分；
  - 硬件编码路径、跨设备视觉一致性、G02 oracle 媒体文件落盘与哈希 manifest。

## 结论与下一步

- 结论：真实 FFmpeg 软件 H.264 路径的 CFR 帧数/帧身份精确裁剪探针通过；G02 仍为 `in_progress`，任务 1.3 不勾选。
- 下一步：补充 ffprobe 时间/流元数据断言、VFR 与音频 mux 媒体探针，生成固定 fixture 与哈希 manifest，然后完成 G02 标准 fixture/oracle。
