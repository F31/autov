# G02 增量报告：损坏输入、拼接与编码器等价探针

- 实验：G02 — 媒体/时间 oracle
- 状态：in_progress（G02 整体未通过）
- 对应任务：`build-base-v092#1.3`（未完成）
- 计划：`experiments/plans/G02.md`
- 工具链锁：`experiments/tools/ffmpeg.lock.yaml`
- 日期：2026-12-15（UTC+08:00）

## 损坏输入

目标：损坏/截断/空输入不能被当作完整、成功的媒体。

- 由固定 CFR fixture 编码出有效 H.264 源；
- 生成截断一半的 MP4、4096 字节确定性垃圾文件、空文件；
- 调用 FFmpeg 解码并进行完整的 64 帧校验。

实际结果：

```text
truncated: rejected-or-incomplete, result=pass
garbage: rejected-or-incomplete, result=pass
empty: rejected-or-incomplete, result=pass
```

说明：本次结论仅证明 FFmpeg 解码对这三类损坏输入返回错误或无法得到完整帧；生产加载器/Job 的“不得登记 ready 资产”实现仍属于 S1。

## 拼接

- 将固定 CFR fixture 的前 30 帧与后 30 帧作为两个输入；
- 使用 FFmpeg `concat=n=2:v=1:a=0` 编码为 H.264。

实际结果：

```text
concat: input_frames=30+30, output_frames=60, sequence=0..=59, result=pass
```

## 编码器时间合同

- `libopenh264`：64 帧，帧身份 0..63。
- `h264_nvenc`：在 64x64 fixture 上打开编码器失败，FFmpeg 原因为“Frame Dimension less than the minimum supported value”；这是测试分辨率限制，不是 Base 软件路径失败。
- `h264_mf`：64 帧，帧身份 0..63。

实际结果摘要：

```text
software libopenh264: frames=64, identity=ok
hardware attempt failed: h264_nvenc: encode failed: ... Frame Dimension less than the minimum supported value
hardware h264_mf: frames=64, identity=ok
equivalence: software_frames=64, hardware_frames=64, temporal_contract=pass
```

说明：`h264_mf` 由 Media Foundation 提供，本次未确认其最终使用硬件还是软件设备，因此这里只证明它满足与软件路径相同的帧数/帧序列时间合同，不宣称验证了真实 GPU 硬件编码质量等价。

## 未测项与限制

- 真实 GPU 硬件编码（例如更高分辨率上的 h264_nvenc）未完成；
- 其他容器/编码组合、StreamCopy、关键帧缺失/无关键帧、长时间片漂移未覆盖；
- 未对编码后的视觉质量（PSNR/SSIM）做对比；
- 损坏输入的生产资产/Job 拒绝语义尚未在 S1 实现，本探针只验证解码层失败传播。

## 结论

- 损坏输入、基础拼接、软件与平台编码器的时间合同探针通过；G02 仍为 `in_progress`，任务 1.3 不勾选，待真实硬件编码与剩余矩阵评估后再汇总。
