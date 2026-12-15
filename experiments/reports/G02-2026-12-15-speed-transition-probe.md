# G02 增量报告：速度映射与转场重叠探针

- 实验：G02 — 媒体/时间 oracle
- 状态：in_progress（G02 整体未通过）
- 对应任务：`build-base-v092#1.3`（未完成）
- 计划：`experiments/plans/G02.md`
- 工具链锁：`experiments/tools/ffmpeg.lock.yaml`
- 日期：2026-12-15（UTC+08:00）

## 速度映射

### 目标与 fixture

- 源：60 帧 64x64 位编码帧号，30fps；输出目标 30fps。
- 速度 2x：目标帧 j 的源时间为 `(j/30) * 2`，预期源帧索引 `floor(j*2)`，共 30 帧（0,2,...,58）。
- 速度 0.5x：预期源帧索引 `floor(j/2)`，共 120 帧（0,0,1,1,...,59,59）。
- FFmpeg：`setpts=PTS*{speed_den}/{speed_num}` 后接 `fps=fps=30:round=near`，软件 `libopenh264` 编码为 CFR。

### 实际结果

```text
speed 2/1: output_frames=30, source_indices=[0,2,4,...,58], result=pass
speed 1/2: output_frames=120, source_indices=[0,0,1,1,...,59,59], result=pass
```

### 运行中发现的过滤器行为

- 初次使用 `fps=fps=30:round=down` 时，2x 实际输出为 `[1,3,5,...,59]`（奇数帧），与目标采样语义不符。
- 改为 `round=near` 后，2x 与 0.5x 均与 oracle 完全一致。
- 结论：`fps` 的 rounding 模式会改变选帧结果；生产编译器必须冻结确切的选帧规则并用 fixture 回归，不能假设默认配置符合精确时间合同。本次没有修改预期 oracle 去迁就过滤器结果。

## 转场重叠

### 目标与 fixture

- 两个各 30 帧、30fps 的索引片段；
- `xfade=transition=fade:duration=0.1:offset=0.9`：3 帧重叠，预期总帧数 `30 + 30 - 3 = 57`；
- 输出帧 0..26 来自第一片段 0..26，帧 30..56 来自第二片段 3..29；帧 27..29 为转场区间。

### 实际结果

```text
transition: fade duration=0.1s, offset=0.9s, output_frames=57, prefix=27, overlap=3, suffix=27, result=pass
identity: first-clip frames 0..=26 and second-clip frames 3..=29 match; transition frames 27..=29 are timing-only
```

### 限制

- 只验证转场时长度、帧数与转场前后帧身份；
- 重叠区间 27..29 的混合像素/视觉质量未做逐像素断言，未验证非整帧偏移下的其他场景；
- 只覆盖 fade 转场，未覆盖其他转场类型/复杂嵌套序列。

## 阈值与结论

- 速度/转场没有新增数值阈值；预期帧序列由已登记的覆盖语义推导，并与实际解码结果逐帧比对。
- 速度映射与 3 帧转场重叠探针通过；G02 仍为 `in_progress`，任务 1.3 不勾选，仍需固定 fixture 文件/manifest 与剩余异常/等价矩阵。
