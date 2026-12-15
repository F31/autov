# G01 增量报告：HyperFrames 可行性 Spike

- 实验：G01 — 主 2D Renderer 证伪
- 状态：in_progress（仅 HyperFrames 最小 spike 有结果；G01 全部登记门槛未完成）
- 对应任务：`build-base-v092#1.2`（未完成，未勾选）
- 计划：`experiments/plans/G01.md`
- 样本规格：`experiments/g01/render-spec-spike.json`
- 日期：2026-12-15（UTC+08:00）
- 执行者：hyperframes-spike（受 lead 委派的子代理）

## 1. 目标与假设

验证 pinned `hyperframes@0.10.46` 能否仅用本地资产实现 spike RenderSpec（640x360、30fps、2s、中文/英文文本、线性移动矩形、50% 不透明覆盖层），并记录真实渲染、精确 seek、中文显示、Alpha 合成、Chrome/CDP/FFmpeg、安装与网络/隔离行为。

## 2. 环境与版本

- 操作系统/架构：Windows 11 家庭版 10.0.26300，x64
- CPU/RAM：Intel Core Ultra 9 275HX，24 核；31.4 GB，doctor 时可用 11.0 GB
- GPU/驱动：Intel Graphics 32.0.101.8626；NVIDIA GeForce RTX 5090 Laptop GPU 32.0.16.1771。本 spike 的正式渲染显式使用 `--no-browser-gpu`（软件 SwiftShader 路径）；未做 GPU 性能结论。
- Node/npm：v24.13.0 / 11.6.2
- HyperFrames：`hyperframes@0.10.46`（精确锁定，`package.json` 中为 `0.10.46`），Apache-2.0
- 关键依赖解析版本：`puppeteer-core@25.19.0`、`@puppeteer/browsers@3.3.3`、`sharp@0.35.6`（optional）、`esbuild@0.28.2`、`undici@8.13.0`、`hono@4.13.27`
- 安装命令：`npm install --prefix . hyperframes@0.10.46 --save-exact --no-audit --no-fund`（实际前缀为 `experiments/g01/hyperframes`）；输出 `added 78 packages in 7s`，外层 wall time 8.42s
- 安装体积：`node_modules` 114,562,652 字节（约 109.3 MiB，5,694 个文件）；其中 `node_modules/hyperframes` 包 28,088,506 字节（与 npm `dist.unpackedSize` 一致）
- 浏览器：显式通过 `HYPERFRAMES_BROWSER_PATH=C:\Program Files\Google\Chrome\Application\chrome.exe` 使用系统 Chrome **158.0.8127.108**；CLI 输出 `Browser: env`。
- 浏览器启动实测：Chrome `--headless=new --hyperframes-owned-browser --remote-debugging-pipe --user-data-dir=<temp>`；CDP 走 pipe 而非 TCP 端口。Chrome 进程创建于临时目录 `%TEMP%\puppeteer_dev_chrome_profile-*`，运行后未发现残留 profile。
- CDP：客户端 `puppeteer-core@25.19.0`；对同一 Chrome 二进制做 `/json/version` 探针得到 `Protocol-Version=1.3`、`V8-Version=15.8.62.84`、`HeadlessChrome/158.0.0.0`。该探针不是 HyperFrames 渲染会话本身，仅用于记录浏览器/CDP 版本。
- 默认托管浏览器：源码与 `doctor --json` 显示，未设置 `HYPERFRAMES_BROWSER_PATH` 时 render 会下载并校验 `chrome-headless-shell 158.0.8127.107`（`preferManagedChrome: true`）。本 spike **没有执行该下载路径**，保持 `not_run`；未产生托管浏览器缓存。
- FFmpeg：使用 G02 锁文件的 BtbN.FFmpeg.LGPL.Shared 8.1 工具链（`experiments/tools/ffmpeg.lock.yaml`），设置 `HYPERFRAMES_FFMPEG_PATH`/`HYPERFRAMES_FFPROBE_PATH`；`ffmpeg` 版本 `n8.1.3-27-g8dca1586f4-20261031`，SHA-256 `9F3683FC0480BD4B54D42AE44702F6AC6320B3D4A12A36F3A70BFE37D02FD861`，`ffprobe` SHA-256 `D93588787CB39D4EA2E74CF9B88998A95D2706ADD6C1DE94A3B021E588CD6BEA`。
- 编码器：该 FFmpeg 无 `libx264`，HyperFrames 自动回退到 GPU H.264；输出元数据 `encoder=Lavc62.28.103 h264_qsv`，并非 libx264 软件编码。
- 网络/隔离环境：`HYPERFRAMES_NO_TELEMETRY=1`、`DO_NOT_TRACK=1`、`HYPERFRAMES_NO_UPDATE_CHECK=1`、`HYPERFRAMES_NO_AUTO_INSTALL=1`、`PRODUCER_RESTRICT_PAGE_NETWORK=true`，且 `HYPERFRAMES_SKIP_SKILLS=1`。

## 3. 输入与 Fixture

- 输入为 `experiments/g01/render-spec-spike.json` 原样语义映射；不修改样本规格。
- 组合：`experiments/g01/hyperframes/spike-project/index.html`（SHA-256 `0E15BA80EC36EAD83E4FFD291258A5169BB51943D1C0210026B495C107D8ABD5`）
  - 尺寸 640x360、`data-duration="2"`、`data-fps="30"`、背景 `#102030`
  - 文本元素含两行 `自动视频 · 精确时间`、`Frame 30fps 测试`；`left:40px; top:50px; font-size:36px; line-height:1.2; color:#FFFFFF`
  - 红色矩形 `#E04040` 80x40，`top:220px`；暂停的 GSAP 时间线 `fromTo(x:60 → x:500, duration:2, ease:"none")`
  - 覆盖层 `#000000` 130x110，`left:470px; top:20px; opacity:0.5`
  - 时间线注册：`window.__timelines["root"] = gsap.timeline({ paused: true })`；CLI 0.10.46 文档/源码确认该约定。
- 本地资产：
  - `assets/gsap.min.js`：从 `node_modules/hyperframes/dist/vendor/npm/gsap@3.15.0/dist/gsap.min.js` 复制，SHA-256 `92BB9A96476F983D212A2BC4F54C889039C1696DD4461D40A736860938570FBB`，72927 字节；许可证头为 **GSAP 3.15.0 / GreenSock Standard License**（非 Apache/MIT）。
  - `assets/fonts/simhei.ttf`：从本机 `C:/Windows/Fonts/simhei.ttf` 复制，SHA-256 `9B1959DB3B3ABEB7EFDAEC26EDF7DFE871A6039DE8D614AF7248575207BE629E`，9745792 字节；SimHei 为 Windows 系统字体、专有许可，仅 spike 使用、不得再分发。
  - 无远程图片/视频/字体/脚本；`html` 中无 CDN URL。CLI 仅提示字体 9.3 MB 超过 2 MB inline 限制、未内联（由本地项目服务提供），不影响本次运行。
- 辅助脚本：`experiments/g01/hyperframes/scripts/analyze_frames.py`、`compare_seek_vs_sequential.py`（本机 Python + Pillow/numpy 做像素取证）。

## 4. 预登记阈值与结果

| 指标 | 预登记口径（G01） | 实际结果 | 判定 |
|---|---|---|---|
| 中文正确性 | 无未声明缺字/乱码 | CLI `Fonts: 1 loaded`；人工查看 PNG，中文/英文/数字/标点字形正确，无 tofu/方框；4 个 seek 帧标题区域哈希一致 `5b96878c4f095e97` | 本样本通过；R1 完整中文矩阵未测 |
| 背景/Alpha 合成 | 50% 覆盖层与直通/预乘语义明确；边缘检查 | 背景采样 `(10,350)=[16,32,48]` 与 `#102030` 一致；覆盖层中心 `(535,75)=[8,16,24]`，等于 50% 黑叠 `#102030`（通道误差 0）；PNG/PNG-sequence 输出为 RGB，无 Alpha 通道 | 50% 合成通过；透明输出/边缘/预乘矩阵 `not_run` |
| 移动矩形 | x 60→500 线性，2s | 60 帧序列 bbox 宽恒为 80、高 40；t=0/0.5/1/1.9666667 时左边界为 60/170/280/493（理论 60/170/280/492.6667；亚像素边界导致 0.333px 量化差） | 通过（最小样本） |
| 随机 seek/重复 | 同配置结果可重复 | 顺序、逆序、重复运行的 4 个 seek PNG 各自 SHA-256 完全一致；软件 GPU 下 snapshot 与顺序 PNG 序列在帧 0/15/30/59 像素完全一致（max_abs_diff=0，diff pixels=0）；两次 PNG 序列渲染 60 帧哈希全同 | 通过（同配置）；跨 GPU 模式见下 |
| GPU 模式差异 | 固定环境视觉 ≤2/≤0.1% 差异像素 | 默认 snapshot（硬件 ANGLE/D3D11 路径）与 `--no-browser-gpu` 渲染相比：最大通道差 1，差异像素 4284/230400（1.86%，t=0）至 4324/230400（1.88%，t=1.9667），全部差异幅度为 1，集中在文本抗锯齿和矩形边缘，背景/覆盖层/矩形内部无差异 | 跨 GPU 模式不满足 0.1% 差异像素门槛；须锁定 GPU/捕获路径 |
| 视频输出 | H.264 MP4、30fps、60 帧、2s | ffprobe：h264 High, 640x360, yuv420p, 30/1 fps, 60 帧, duration 2.000000, bt709/tv；文件 13,694 字节，编码器 `h264_qsv` | 通过（仅输出合同检查） |
| 性能/资源 | 冷启动/内存/取消等阈值 | 未测 P95/内存/VRAM/取消；仅有粗略 wall time（4 帧 snapshot 约 13.6s；MP4 render 约 23.3s，CLI 内部 12.3s；PNG 序列 CLI 内部 8.0s/11.5s） | `not_run`，不得当性能结论 |
| 安装/许可/安全 | 记录体积、许可、隔离 | 已记录安装体积与许可；仅进程级隔离，未验证安全沙箱；见第 7 节 | 部分记录，安全门槛未完成 |

## 5. 执行命令与实际轨迹

以下命令均在 `experiments/g01/hyperframes` 下执行；`HF=node node_modules/hyperframes/bin/hyperframes.mjs`。环境变量见第 2 节（系统 Chrome、FFmpeg、网络限制、禁用 telemetry/更新检查）。

```text
npm install --prefix . hyperframes@0.10.46 --save-exact --no-audit --no-fund
# added 78 packages in 7s

$HF info spike-project --json
# 640x360, duration 2, tracks 3

$HF lint spike-project --verbose
# 首次：1 warning nested_structure_needs_subcomposition（title 内含嵌套 div），改为 <br> 后 0 errors, 0 warnings

$HF snapshot spike-project --at 0,0.5,1,1.9666667 --no-end -o snapshots/seek-set --json --timeout 60000
# 4 snapshots saved；输出见 snapshots/seek-set/frame-00-at-0s.png ... frame-03-at-1.967s.png

$HF render spike-project --format mp4 --fps 30 --quality draft --workers 1 --no-browser-gpu -o renders/hyperframes-spike.mp4
# EXIT=0, 23.27s wall；CLI: 13.4 KB · 2.0s video · rendered in 12.3s
# screenshot capture · software gpu
# FFmpeg does not include libx264; falling back to GPU H.264 encoding.
# @hf-result {"version":1,"operation":"render","reference_background":{"kind":"solid","rgb":[16,32,48]}}

$HF render spike-project --format png-sequence --fps 30 --workers 1 --no-browser-gpu -o renders/png-seq
# EXIT=0, 14.74s wall；CLI: 924.4 KB · 60 frames · rendered in 8.0s
# 输出 frame_000001.png ... frame_000060.png（RGB）

$HF snapshot spike-project --at 1.9666667,1,0.5,0 --no-end -o snapshots/seek-set-reverse --json --timeout 60000
$HF snapshot spike-project --at 0,0.5,1,1.9666667 --no-end -o snapshots/seek-set-repeat --json --timeout 60000
# 4 个时间点的 PNG SHA-256 与首次全部一致（逆序/重复均一致）

$HF snapshot spike-project --at 0,0.5,1,1.9666667 --no-end -o snapshots/seek-set-sw --no-browser-gpu --json --timeout 60000
# 与 renders/png-seq 的帧 0/15/30/59 对比：max_abs_diff=0, differing_pixels=0

$HF render spike-project --format png-sequence --fps 30 --workers 1 --no-browser-gpu -o renders/png-seq-repeat
# 60/60 帧 SHA-256 与第一次 PNG 序列完全相同

ffprobe -v error -select_streams v:0 -count_frames ... renders/hyperframes-spike.mp4
# h264 High 640x360 yuv420p 30/1 60 frames 2.000000s bt709/tv；encoder h264_qsv
```

关键文件 SHA-256：

- `renders/hyperframes-spike.mp4`：`6E0F0881E5200512974EE83F08C95DC3E4BA87DEDA5413F97A5C979E63073330`（13,694 字节）
- `renders/png-seq/frame_000001.png`：`72B8FE28E3DF17D0D2960F5009318B81B298C71107662CBBB6DABBC4CB91DC21`
- `renders/png-seq/frame_000016.png`：`2700D9E181CB242DE0A5F45F092DC781C354737946F8D6DBE560DE4CBC3E43A0`
- `renders/png-seq/frame_000031.png`：`8F2A1544BEE54AB717CC9FE3C6319C32A7309FC7DBD8C685B36C6EA5C04DF2C5`
- `renders/png-seq/frame_000060.png`：`BB97620287E201DCDD9962C5CF7A7E9714090D16A19C11BE826D14F378D038C1`
- `snapshots/seek-set-sw/frame-00-at-0s.png` 与 `renders/png-seq/frame_000001.png` 哈希相同。
- snapshot 时间点文件：`0s`、`0.5s`、`1s`、`1.967s`（CLI 显示四舍五入到 1.967，实际与顺序帧 59 像素一致，确认 seek 到的是 1.9666667s）。

## 6. 失败、异常与未测项

| 项 | 现象/原因 | 处置 | 是否保留 |
|---|---|---|---|
| 初始 lint 警告 | `title` 内嵌套 `<div>` 触发 `nested_structure_needs_subcomposition` | 改为 `<br>` 分行；复跑 0 errors / 0 warnings | 修复 |
| 限制页面网络日志 | 每次 snapshot/render 出现约 5–10 条 `[CaptureProxy:REFUSED] class=reserved` | 发生在 `PRODUCER_RESTRICT_PAGE_NETWORK=true` 下，由本地捕获代理拒绝 reserved 类地址；未记录目标 host，无法确认来源（疑似浏览器后台连接），未观察到组合外部资产请求 | 保留为未解释观察 |
| 非阻塞 404 | render 日志有一条 `Failed to load resource ... 404` | CLI 标为 non-blocking；未进一步追踪（可能为本地 favicon 请求，未证实） | 保留 |
| 字体未内联 | `[HyperFrames] Not inlining "assets/fonts/simhei.ttf" (9.3 MB exceeds the 2 MB inline limit)` | 字体由本地项目服务加载，渲染正常；单 HTML bundle 非自包含，正式方案需处理字体打包与许可 | 保留为限制 |
| GPU 模式差异 | 默认硬件 GPU snapshot 与软件 GPU render 最大通道差 1、差异像素 1.86% | 同配置下字节一致；跨 GPU 模式超出 G01 0.1% 阈值，需锁定 GPU/捕获路径 | 保留 |
| 未测 | 默认托管 `chrome-headless-shell 158.0.8127.107` 下载/运行；透明背景/MOV/WebM/带 Alpha PNG；预乘/直通边缘；HDR/10-bit/4:4:4；1080p30 R1 完整排版（换行、缺字回退、emoji）；R2/R4；音频；取消/恢复；内存/VRAM/P95；Docker 确定性；preview/studio；多 worker；MP4 重复渲染；遥测实际网络负载；恶意脚本/不可信组合隔离 | 保持 `not_run`，不得宣称 G01 通过 | 未测 |

## 7. 许可、安全与隐私

- 许可：HyperFrames 0.10.46 为 Apache-2.0；随包 vendored 的 GSAP 3.15.0 是 **GreenSock Standard License**（不是 Apache/MIT，分发/使用条件需单独评审）；SimHei 为专有 Windows 字体，仅本机 spike 使用，不得再分发；FFmpeg BtbN LGPL-2.1 shared 构建无 libx264，编码走 GPU H.264（`h264_qsv`）。Chrome 以本机系统浏览器使用，未再分发。`node_modules`、渲染产物与字体不提交。
- 网络/遥测观察：默认 `~/.hyperframes/config.json` 启用 telemetry（`telemetryEnabled: true`），CLI 启动会写该全局配置与 `install-state.json`，并输出 PostHog 遥测提示；源码显示遥测端点为 `https://us.i.posthog.com/batch/`，更新检查访问 `https://registry.npmjs.org/hyperframes/<tag>`。设置 `HYPERFRAMES_NO_TELEMETRY=1`/`DO_NOT_TRACK=1` 后 `telemetry status` 返回 `enabled: false, source: HYPERFRAMES_NO_TELEMETRY`。本 spike 未抓取实际遥测报文。
- 隔离边界：安装仅位于 `experiments/g01/hyperframes`，未加生产依赖、未提交；但 CLI 正常行为会在仓库外写入 `~/.hyperframes/` 配置（无法证明完全自包含）；Chrome 使用临时 profile 与 `--remote-debugging-pipe`，以当前用户本地进程运行（启动参数未见 `--no-sandbox`），未验证容器/VM 或不可信组合沙箱隔离；`PRODUCER_RESTRICT_PAGE_NETWORK=true` 下的限制行为已记录，但不能据此宣称任意网络/脚本已被完全阻止。
- 未使用 `auth`、`cloud`、`billing`、`usage`、`share`、`tts`、`models` 或任何付费/账号/外部 AI/视觉描述服务；未执行 `--describe`。
- 证据目录：`experiments/g01/hyperframes/`（`spike-project/`、`scripts/`、`renders/`、`snapshots/`、日志 `renders/render.log`、`renders/png-seq.log`、`renders/png-seq-repeat.log`）。render 产物与 `node_modules` 已由 `experiments/g01/hyperframes/.gitignore` 排除。

## 8. 结论与下一步

- 结论：**部分结果（in_progress）**。HyperFrames 0.10.46 在本机配合系统 Chrome 158.0.8127.108、G02 FFmpeg、本地 GSAP/SimHei 资产，可以本地渲染该 640x360/30fps/2s spike；中文显示无 tofu、50% 覆盖层合成与背景色精确、线性移动与 4 个时间点 seek 在同配置下可重复且与顺序渲染像素一致。该证据仅覆盖最小 spike，不构成 G01 通过或默认 Renderer 冻结，`build-base-v092#1.2` 不勾选。
- 需要先解决/登记的项：锁定 Chrome 版本与 CDP/捕获路径（系统 Chrome vs 托管 headless-shell）、锁定 GPU/软件渲染模式、解决 GSAP 与 SimHei 许可、确认进程级隔离是否满足安全门槛；其余 R1–R5、1080p、性能、取消、透明 Alpha 输出等均为 `not_run`。
- 下一步：扩展 R1 中文排版与 R4 透明/Alpha 矩阵、固定环境重复性能与取消测试、锁定依赖/浏览器哈希与 SBOM，再与其他 G01 候选按同一阈值比较，最后由 ADR 决定默认实现或停止路径。

## 9. Lead 集成补充（2026-12-15）

- 本报告记录的 GSAP 本地副本与 SimHei 字体未提交到仓库：GSAP 为 GreenSock Standard License，SimHei 为专有 Windows 字体；本地复现路径见 `experiments/g01/hyperframes/spike-project/README.md`。
- 仓库保留 Spike 项目源码、锁文件、分析脚本、报告和 `samples/` 中四个代表帧；`node_modules/`、`renders/`、`snapshots/`、字体与 GSAP 副本仍在忽略列表。
- Root 复核：报告的 MP4 与抽检 PNG 的 SHA-256 与报告一致；用 ffprobe 复核到 h264 High、640x360、30/1、60 帧、2.000000s、bt709/tv。
