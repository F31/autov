# G01 主 2D Renderer 取证工作区

本目录是 S0 G01 的隔离取证工作区，不属于生产代码，也不得被生产 crate 引用。

## 已登记的候选版本

| 候选 | 已核对版本/来源 | 许可 |
|---|---|---|
| Lumina | crates.io `luminafx-cli` 0.5.0；crate 内 git sha `5c7de5312ee94383e01fe2475cdc93e7601624db`（tag `v0.5.0`）。上游 main `821bcef...` 是 0.6.0-dev，未作为本 spike 产物 | MIT |
| HyperFrames | `hyperframes` npm 0.10.46；Node 24.13.0；Chrome 158.0.8127.108 | Apache-2.0 |
| rust-skia | `skia-safe` 0.159.0（Skia chrome/m159） | MIT |

以上版本仅用于可行性 spike；最终 G01 需锁定精确版本、浏览器/CDP 与依赖哈希。

## 当前 spike RenderSpec

`render-spec-spike.json` 是同一输入的起点，不是最终 1080p30 R1：

- 640x360，30fps，2 秒；
- 中文、英文、数字与标点；
- 线性移动矩形；
- 50% 不透明度覆盖层（Alpha 合成）；
- 固定 seek 时间。

测试字体使用本机 `C:/Windows/Fonts/simhei.ttf`（SimHei）作为可替换 spike 字体。该字体的许可与再分发限制必须记录；正式 G01 需改用许可可接受的 CJK 字体或明确记录替代。

## Spike 结果（640x360 子集，不等于 G01 通过）

| 候选 | 已验证 | 失败/缺口 |
|---|---|---|
| rust-skia | CPU raster 60 帧；21 个非空白字形 0 缺字；Alpha 误差 0；4 个随机 seek 帧与连续帧逐字节一致 | 无自动换行/shaping/缺字回退，无 GPU；未测性能与 1080p |
| HyperFrames | Chrome 158 + 本地 GSAP/SimHei；60 帧 MP4/PNG；中文无 tofu；同配置 seek 与顺序帧像素一致；同配置两次 PNG 序列一致 | 硬件 GPU 与软件 GPU 差异 1.86%（>0.1%）；GSAP 为 GreenSock Standard License；遥测默认开启；需锁定 Chrome/GPU 路径 |
| Lumina | Skia CPU 60 帧；中文与 Alpha 通过；4 个 seek 帧与顺序帧逐字节一致；两次序列一致 | Vello/wgpu 在 Microsoft Basic Render Driver 上 0xC0000005 崩溃；缺字（emoji/U+E000）显示 tofu 但无报错；G02 锁定 FFmpeg 无 libx264，MP4 依赖补充 GPL FFmpeg |

完整证据见：

- `experiments/reports/G01-2026-12-15-skia-spike.md`
- `experiments/reports/G01-2026-12-15-hyperframes-spike.md`
- `experiments/reports/G01-2026-12-15-lumina-spike.md`

## 版本与工具链风险

- Lumina 0.5.0 的 MP4 导出硬编码 `x264-params`，G02 锁定的 LGPL FFmpeg 没有 libx264；补充 GPL FFmpeg 仅作为本地取证，不在 G02 锁文件内，不能据此冻结生产工具链。
- HyperFrames 使用系统 Chrome 与随包 GSAP；本项目记录 GSAP、SimHei 许可风险，未把其副本提交仓库。
- HyperFrames 默认遥测/更新检查需要显式禁用；本 spike 通过环境变量禁用，但未验证强隔离。
- 所有候选均未完成 1080p30 R1-R5、性能 P95、透明背景、缺字回退矩阵、安全与供应链审查。

## 运行边界

- 候选安装、缓存与构建产物不得进入生产依赖，也不得提交 node_modules/构建目录；
- 候选报告必须包含真实版本/commit、安装方式、实际 adapter/设备、命令、结果、失败与未测项；
- 在完成全部登记门槛前，不得宣称候选通过或冻结默认 Renderer。
