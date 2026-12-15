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

`render-spec-1080p10s.json` 是 1920x1080、30fps、10s（300 帧）的分辨率/时长切片，元素按 3 倍尺寸映射，seek 时间为 0/2.5/5/9.9667s；它仍不是完整 R1 文本矩阵。

早期 640x360/1080p10s 样本使用本机 `C:/Windows/Fonts/simhei.ttf`（SimHei），属于专有系统字体，仅作本机 spike 用，正式 G01 不得依赖或再分发。

R1 文本探针改用本机 `C:/Windows/Fonts/NotoSansSC-VF.ttf`（Noto Sans SC，SIL OFL 1.1，hash `763146584CF0710223441356B4395E279021B0806C196614377A7A0174AE074A`），并以 Segoe UI Symbol/Emoji 作为本机 fallback。许可记录见 `experiments/g01/licenses/`。

## Spike 结果（640x360 子集，不等于 G01 通过）

| 候选 | 已验证 | 失败/缺口 |
|---|---|---|
| rust-skia | CPU raster 60 帧；21 个非空白字形 0 缺字；Alpha 误差 0；4 个随机 seek 帧与连续帧逐字节一致 | 该 640 切片未覆盖换行/shaping/缺字回退；后续 R1 文本探针已增加基础换行与回退，但仍无完整 shaping/彩色 emoji 与 GPU |
| HyperFrames | Chrome 158 + 本地 GSAP/SimHei；60 帧 MP4/PNG；中文无 tofu；同配置 seek 与顺序帧像素一致；同配置两次 PNG 序列一致 | 硬件 GPU 与软件 GPU 差异 1.86%（>0.1%）；GSAP 为 GreenSock Standard License；遥测默认开启；需锁定 Chrome/GPU 路径 |
| Lumina | Skia CPU 60 帧；中文与 Alpha 通过；4 个 seek 帧与顺序帧逐字节一致；两次序列一致 | Vello/wgpu 在 Microsoft Basic Render Driver 上 0xC0000005 崩溃；缺字（emoji/U+E000）显示 tofu 但无报错；G02 锁定 FFmpeg 无 libx264，MP4 依赖补充 GPL FFmpeg |

完整证据见：

- `experiments/reports/G01-2026-12-15-skia-spike.md`
- `experiments/reports/G01-2026-12-15-hyperframes-spike.md`
- `experiments/reports/G01-2026-12-15-lumina-spike.md`

## 1080p30 10s 切片（2026-12-15）

| 候选 | 300 帧结果 | 粗略耗时/资源（非 P95，环境共享） |
|---|---|---|
| rust-skia | 300 帧顺序渲染通过；4 个 seek 帧与顺序帧逐字节一致；Alpha/背景/移动矩形采样正确 | 顺序帧渲染 release 5.42s（约 18ms/帧）；直接进程 wall 约 5.95–6.27s；working set 约 69–72MiB；PNG 写出 300 帧整包 12.64MB、整体 wall 约 52.2s（含 PNG 编码） |
| Lumina 0.5.0 Skia CPU | 300 帧通过；4 次独立 PNG 序列聚合哈希完全一致；4 个 seek 预览与顺序帧一致；中文/Alpha 通过 | 完整 PNG 序列 wall 4.19–5.21s（CLI 自报 3.44–4.39s）；峰值 working set 约 170–180MiB；G02 锁定 FFmpeg 仍因缺 libx264 失败 |
| HyperFrames 0.10.46 | 300 帧 PNG 序列/MP4 通过；重复 PNG 300 帧全同；4 个 seek 帧与顺序帧像素一致；中文/Alpha 通过 | PNG 序列 wall 50.44s/55.28s；MP4 wall 51.78s；采样 working set 峰值合计约 712.7MB；MP4 编码器 tag 本轮 h264_nvenc（前轮 h264_qsv） |

本切片新证据：

- `experiments/reports/G01-2026-12-15-skia-1080p10s.md`
- `experiments/reports/G01-2026-12-15-lumina-1080p10s.md`
- `experiments/reports/G01-2026-12-15-hyperframes-1080p10s.md`

注意：三者的 PNG 写出/编码路径不同，不能只用 PNG 序列 wall 比较渲染器性能；HyperFrames 的 working set 为 node + Chrome 多进程 WorkingSet 求和，包含共享页重复计数。以上均为粗略观察，不是 P95 或完整性能门槛。

1080p 切片也没有覆盖完整 R1 的换行、缺字回退、emoji/彩色字形、透明背景/透明输出、文本关键帧变换；不能据此冻结 Renderer。

## R1 文本探针（2026-12-15）

- 新规格：`experiments/g01/render-spec-r1-text-probe.json`（Noto Sans SC 主字体、Segoe UI Symbol/Emoji fallback、1920x1080、72px、自动换行、emoji/符号）。
- rust-skia 已实现主/fallback 字体查找、缺字显式报错、贪心换行与行首禁则标点；300 帧顺序渲染与 3 个 seek 检查通过，67 个非空白字符全部有可用字形。
- 负向规格 `render-spec-missing-glyph.json` 使用 U+FDD0，退出码 1 并打印缺失字符；无静默 tofu。
- 代表帧：`skia_spike/samples-r1-text/frame_0000.png`。
- 限制：手写断行不是完整 Unicode 断行；emoji 为单色回退；未覆盖透明背景/文本关键帧变换；其他候选尚未用该文本规格复测；完整 R1 仍未完成。
- 证据：`experiments/reports/G01-2026-12-15-skia-r1-text-probe.md`。

### 跨候选 R1 文本对照结果（2026-12-15）

| 候选 | 自动换行 | fallback / emoji | 缺字报告 |
|---|---|---|---|
| rust-skia | 探针内实现贪心换行与部分行首禁则；长文本折成 3 行 | Noto 主字体 + Segoe fallback 生效；emoji 为单色，★ 可见 | 缺字在渲染前显式报错（U+FDD0 负向 fixture 验证） |
| Lumina 0.5.0 | 原生不支持；`max_width` 被静默忽略；adapter 预先测量并拆行可绕过 | fallback 字体因 `.notdef` 正 advance 实际不生效；显式 `font_id` 可让 emoji 显示为单色 | 缺字只画 tofu，validate/render 无警告 |
| HyperFrames 0.10.46 | CSS 原生换行，3 行均在 max-width 内 | Chrome 字体 fallback 可用；fallback 顺序会影响 emoji 单色/彩色；Noto-only 探针显示 Chrome 会使用声明外的系统字体 | U+FFFF/U+10FFFF/U+0378 显示 tofu，CLI 无缺字警告 |

对应报告：

- `experiments/reports/G01-2026-12-15-lumina-r1-text.md`
- `experiments/reports/G01-2026-12-15-hyperframes-r1-text.md`

结论：三者都可做 adapter 级预检来弥补缺字报告；Lumina 原生文本能力缺口最大（换行与 fallback 逻辑），HyperFrames 最容易通过换行/fallback，但带来浏览器/许可/安全成本；rust-skia 需要自持布局与回退实现。三种均在完整 R1 前有未测项，仍不足以冻结默认 Renderer。

## 透明背景与文字 Alpha 探针（2026-12-15）

- 新规格：`experiments/g01/render-spec-alpha-probe.json`，使用 `#00000000` 透明背景、`#RRGGBBAA` 文字/矩形颜色，保留 Noto Sans SC 与 fallback。
- rust-skia 新增 8 位颜色支持并能输出带 alpha 的 PNG；像素采样显示背景 `[0,0,0,0]`、50% 覆盖层 `[0,0,0,128]`，说明透明 PNG 路径未被压平。
- 代表帧：`skia_spike/samples-alpha/frame_0000.png`。
- 限制：未做透明视频/Alpha 封装、文本关键帧变换、完整色彩/预乘矩阵和其他候选复测；完整 R1 仍未完成。
- 证据：`experiments/reports/G01-2026-12-15-skia-alpha-probe.md`。

## 版本与工具链风险

- Lumina 0.5.0 的 MP4 导出硬编码 `x264-params`，G02 锁定的 LGPL FFmpeg 没有 libx264；补充 GPL FFmpeg 仅作为本地取证，不在 G02 锁文件内，不能据此冻结生产工具链。
- HyperFrames 使用系统 Chrome 与随包 GSAP；本项目记录 GSAP、SimHei 许可风险，未把其副本提交仓库。
- HyperFrames 默认遥测/更新检查需要显式禁用；本 spike 通过环境变量禁用，但未验证强隔离。
- 所有候选均未完成 1080p30 R1-R5、性能 P95、透明背景、缺字回退矩阵、安全与供应链审查。

## 运行边界

- 候选安装、缓存与构建产物不得进入生产依赖，也不得提交 node_modules/构建目录；
- 候选报告必须包含真实版本/commit、安装方式、实际 adapter/设备、命令、结果、失败与未测项；
- 未测项不得宣称为通过；S0 默认选择冻结不等于完整 G01 门槛通过，完整验收由 S1 门禁继续，最终采用仍需 S0.5 ADR 评审。

## S0 选择结论（2026-12-15）

- 按任务 1.2 的最小 RenderSpec 对照，**默认 Base Renderer 选定为 rust-skia**。
- HyperFrames 不选：GSAP Standard License、Chrome/Node 运行时与遥测/隔离风险、资源占用高、编码器/GPU 路径未锁定。
- Lumina 不选：原生 R1 文本能力（换行/fallback/缺字报告）未达标、Vello 崩溃、MP4 工具链与仓库 FFmpeg 冲突、依赖面大。
- 完整 R1-R5、P95 性能、安全与 SBOM、透明视频和文本关键帧等未测项保持 `not_run`，作为 S1 入口门禁；本次选择不声称这些门槛已经通过。
- 完整对照与淘汰依据：`experiments/reports/G01-2026-12-15-selection.md`。
