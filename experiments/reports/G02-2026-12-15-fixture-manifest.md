# G02 增量报告：固定 Fixture 文件与 SHA-256 Manifest

- 实验：G02 — 媒体/时间 oracle
- 状态：in_progress（G02 整体未通过）
- 对应任务：`build-base-v092#1.3`（未完成）
- 计划：`experiments/plans/G02.md`
- 工具链锁：`experiments/tools/ffmpeg.lock.yaml`
- 日期：2026-12-15（UTC+08:00）

## 目标

将 G02 的原始输入 fixture 固定为可由脚本重建的文件，记录 SHA-256，并让全部 FFmpeg 探针从这些固定文件读取，避免探针各自生成与固定 fixture 不一致的数据。

## 固定文件

生成命令：

```text
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin generate_fixtures
```

`experiments/g02_media/fixtures/manifest.json` 记录以下 8 个文件的大小与 SHA-256：

| ID | 文件 | 字节数 | SHA-256 |
|---|---|---|---|
| cfr-indexed | cfr-indexed-64f-30fps.rgb | 786432 | b26eb5ff7e0373e389a5803bddf61642133c9aa074cf0ab8da4a05b6d14ebfcf |
| vfr-indexed | vfr-indexed-13f.rgb | 159744 | 499077a973ea57d6de6b879bd53ff915f365b72f5597615eba6aa9f8d04b65ab |
| speed-source | speed-source-60f.rgb | 737280 | 70698cb244aadf88653405af22e26aff1282c91f6311b27bcd072e026e6cbeb6 |
| transition-clip | transition-clip-30f.rgb | 368640 | 605e9fb73dbbebb672610e991d4854ff874916246aaa2912c976a6ba8edf4b2e |
| av-sync-video | av-sync-60f.rgb | 737280 | 1aacea99c628dba42155521d94bae2766a9d15b59a0a1c7703ee7435d7445980 |
| av-sync-audio | pulses-48k-2s.wav | 192044 | eda8fd2359cfaf2dd4f9e66fcc8e781ed9498f78e1f79c478d154b8d94bb5b43 |
| alpha | alpha-64.rgba | 16384 | 5ecdc7085629d6e3d16aa179f2ffe19e0366699b5aa28ba1dc50fe187730afd2 |
| colors | colors-64.rgb | 12288 | fa1725f471b2ebd5ccf58e90cc1859285f2ad2791c0b4ab64b7d0a7e88b97a33 |

`manifest.json` 自身为固定文本文件，包含 `schema_version: 1`、上述文件条目及描述，不含时间戳或机器路径。

## 校验

```text
cargo test --manifest-path experiments/Cargo.toml -p autov-g02-media --test fixtures_manifest
```

该测试：

1. 读取 manifest 并检查 8 个文件全部存在；
2. 比对每个文件的大小与 SHA-256；
3. 重新调用 fixture 生成函数比对其字节内容，确保文件没有与生成器/固定 fixture 定义偏离。

测试结果：`1 passed; 0 failed`。

## 探针接入

六个 FFmpeg 探针已改为从 `fixtures/` 读取固定原始 fixture，而不是各自在临时目录重新构造数据；随后重新运行 CFR、AV sync、VFR、Alpha/色彩、速度、转场探针，全部退出码 0，既有结果保持不变：

- CFR：10 帧，帧号 10..19；
- AV sync：最大偏移 0.000ms；
- VFR：16 帧目标映射一致；
- Alpha/色彩：Alpha 误差 0，色块误差 1，渐变误差 2；
- 速度：2x `0,2,...,58`；0.5x `0,0,...,59,59`；
- 转场：57 帧、3 帧重叠。

## 限制

- 固定文件是原始输入 fixture（RGB/RGBA/WAV）；FFmpeg 编码后的 MP4 由探针在临时目录生成，不固定为仓库文件；
- 未生成独立的预期 oracle JSON 向量文件，期望值当前固化在测试和探针代码中；
- 其余 G02 项目（并发/损坏输入/软件硬编等价/长片漂移等）仍未完成；
- 固定文件约 2.9 MiB，全部为合成数据，无外部素材或隐私内容。

## 结论

- G02 的固定 fixture、哈希 manifest 与探针接线完成；G02 仍为 `in_progress`，任务 1.3 尚未勾选，剩余项转到下一轮继续验证。
