# G02 初始切片报告：精确时间与音频样本 Oracle

- 实验：G02 — 媒体/时间 oracle
- 状态：in_progress（G02 整体未通过）
- 对应任务：`build-base-v092#1.3`（未完成）
- 计划：`experiments/plans/G02.md`
- 日期：2026-12-15（UTC+08:00）

## 目标与假设

验证 CFR 帧边界、半开区间、有理帧率、音频样本格、VFR 展示帧映射和音频脉冲 fixture 的纯逻辑 oracle 是否能精确、可重复地产生预期；为后续 FFmpeg 媒体链路验证提供确定性对照。

## 环境与版本

- Windows 11 64 位，32 GB RAM。
- `rustc 1.100.1` / `cargo 1.100.1`，stable-x86_64-pc-windows-msvc；`clippy`、`rustfmt` 已安装。
- 依赖：`serde 1.0.230`、`serde_json 1.0.157`（均为 MIT OR Apache-2.0）；锁文件 `experiments/Cargo.lock`。
- 无 FFmpeg/ffprobe；未执行真实媒体编码/解码。

## 输入与 Fixture

- 合成时间向量：30/1 fps、30000/1001 fps、`1/3` 秒到 `2/3` 秒、不同 Timebase、短于一个帧/样本的区间、负时间/空区间/反向区间。
- VFR 合成展示帧：含正常覆盖、gap、重复 PTS、重叠帧、零时长帧。
- 音频：48kHz 样本格、`1/3` 到 `2/3` 秒区间、12,000/24,000 样本位置的确定性脉冲；16-bit mono WAV。
- 以上均为测试内合成值，不使用真实业务素材。

## 预登记阈值与结果

| 指标 | 预登记口径 | 实际结果 | 判定 |
|---|---|---|---|
| 半开区间/帧边界 | `first=ceil(a*fps)`、`end=ceil(b*fps)`，精确有理计算 | 30fps `[1/3,2/3)` = 帧 10..20，共 10 帧 | 通过 |
| 非整数帧率 | 30000/1001 不依赖浮点累计 | 1s=30 帧，下一整秒=帧 30..60 | 通过 |
| 音频样本边界 | 绝对时刻到样本格、ceiling | 48kHz `[1/3,2/3)` = 16000..32000 | 通过 |
| VFR 映射 | 取覆盖目标时刻的展示帧；异常显式拒绝 | gap/重复/重叠/零时长用例符合预期 | 通过 |
| 音频脉冲 | WAV 头与固定样本位置正确 | 14 项测试通过 | 通过 |
| 精确媒体/同步 | 真实 FFmpeg 链路、帧/样本 oracle | 未执行 | not_run |

## 执行命令与实际结果

```text
cargo fmt --manifest-path experiments/Cargo.toml --all
cargo clippy --manifest-path experiments/Cargo.toml --all-targets -- -D warnings
-> exit 0

cargo test --manifest-path experiments/Cargo.toml
-> G02: 14 passed, 0 failed
-> G06: 7 passed, 0 failed
```

## 失败、异常与未测项

- 初次运行 1 个测试因测试输入把 `time(2,2,1)` 误当成 1 秒而失败；修正为等价时间 `time(1,1,1)` 后通过（测试输入错误，不是 oracle 放宽阈值）。
- 初次编译发现 `and_then` 闭包内使用 `?` 的类型错误；已改为显式中间值。
- 未测：FFmpeg 转码/解码、速度/转场、透明 Alpha、Rec.709 色彩、真实 PTS/VFR 媒体异常、编码 delay/padding/mux、长时间时钟漂移、音画同步阈值、fixture 落盘与哈希 manifest。

## 许可、安全与隐私

- 新增依赖许可为 MIT/Apache-2.0（serde/serde_json 及其传递依赖）；无网络、无真实素材、无密钥。
- 测试仅在进程内生成小样本/内存字节，不写入业务存储。

## 结论与下一步

- 结论：纯时间/样本 oracle 初始切片通过；仍不能说明 G02 通过，任务 1.3 不勾选。
- 下一步：准备并锁定 FFmpeg/ffprobe 构建，生成标准媒体 fixture 与 manifest；补齐速度/转场/Alpha/色彩/真实同步等 oracle，并执行真实解码对比。
