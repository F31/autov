# G01 增量报告：HyperFrames R1 文本 Probe

- 实验：G01 — 主 2D Renderer 证伪
- 状态：in_progress（仅 HyperFrames R1 文本切片有结果；G01 全部登记门槛未完成）
- 对应任务：`build-base-v092#1.2`（未完成，未勾选）
- 计划：`experiments/plans/G01.md`
- 样本规格：`experiments/g01/render-spec-r1-text-probe.json`
- 关联前序报告：`G01-2026-12-15-hyperframes-spike.md`、`G01-2026-12-15-hyperframes-1080p10s.md`
- 日期：2026-12-15（UTC+08:00）
- 执行者：hyperframes-spike（受 lead 委派的子代理）

## 1. 目标与假设

验证 HyperFrames 0.10.46 + 系统 Chrome 158 + 本地字体的 R1 文本 probe：1920x1080/30fps/10s，Noto Sans SC 72px 长混合行（`max_width: 1300`）换行、指定 fallback（Segoe UI Symbol / Emoji）下的中文/符号/emoji 渲染、emoji 是否彩色，以及缺字（tofu）是否能被渲染器/CLI 报告。该 probe 不等同完整 R1，也不构成 G01 通过。

## 2. 环境与版本

- 系统/硬件：Windows 11 家庭版 10.0.26300 x64；Intel Core Ultra 9 275HX（24 核）；Intel Graphics 驱动 32.0.101.8626 + NVIDIA GeForce RTX 5090 Laptop GPU 驱动 32.0.16.1771（与前序相同环境）。
- HyperFrames：`hyperframes@0.10.46`（复用 `experiments/g01/hyperframes/node_modules`，未重新安装）；Node v24.13.0。
- 浏览器：系统 Chrome **158.0.8127.108**，`HYPERFRAMES_BROWSER_PATH=C:\Program Files\Google\Chrome\Application\chrome.exe`；MP4 渲染日志 `Browser: env`、`screenshot capture · software gpu`。补充 CDP 探针使用同一 Chrome（`Chrome/158.0.8127.108`）。
- FFmpeg/编码器：G02 锁文件 BtbN.FFmpeg.LGPL.Shared 8.1；本机无 libx264，日志 `FFmpeg does not include libx264; falling back to GPU H.264 encoding.`；MP4 ffprobe video encoder tag = **`Lavc62.28.103 h264_qsv`**（H.264 High，1920x1080，yuv420p，30/1 fps，300 帧，10.000000s，bt709/tv）。注意同环境前序 1080p 任务曾得到 `h264_nvenc`，GPU 编码器选择尚未锁定。
- 网络/隔离限制：沿用并显式设置 `HYPERFRAMES_NO_TELEMETRY=1`、`DO_NOT_TRACK=1`、`HYPERFRAMES_NO_UPDATE_CHECK=1`、`HYPERFRAMES_NO_AUTO_INSTALL=1`、`HYPERFRAMES_SKIP_SKILLS=1`、`PRODUCER_RESTRICT_PAGE_NETWORK=true`。未调用 `auth`/`cloud`/`billing`/`usage`/`share`/`tts`/`models` 等命令。

## 3. 输入与 Fixture

主项目：`experiments/g01/hyperframes/spike-project-r1-text/`（`index.html` SHA-256 `9592D25DE9D3DA3C9FC27C9D2069E4C85A43DC9E27172CADCCBFB7B7B763EEB5`，3348 字节）。

- 1920x1080、30fps、10s、背景 `#102030`。
- `#wrap`：`left:120px; top:150px; max-width:1300px; font-size:72px; line-height:1.2; font-weight:400; color:#FFFFFF; white-space:normal; overflow-wrap:break-word`；字体栈严格按 spec 顺序：`"Noto Sans SC", "Segoe UI Symbol", "Segoe UI Emoji", sans-serif`。
- `#emoji`：`left:120px; top:620px; font-size:72px`，同样字体栈。
- `#mover`：240x120 `#E04040`，`top:800px`，GSAP `fromTo(x:180 → x:1500, duration:10, ease:"none")`。
- `#overlay`：390x330 黑色 50% 不透明度，`left:1410px; top:560px`。
- `line-height:1.2`、`overflow-wrap:break-word`、`font-weight:400` 为 spec 未指定、本轮采用的 CSS 假设。
- 本地字体的 `@font-face`：Noto Sans SC（变量字重范围 100–900）、Segoe UI Symbol、Segoe UI Emoji；均从本机复制到项目 `assets/fonts/`（被 `.gitignore` 忽略）。GSAP 3.15.0 为本地 vendored 副本。
- 字体文件（源/项目相同哈希）：

| 字体 | 文件 | 字节 | SHA-256 | 许可/说明 |
|---|---|---|---|---|
| Noto Sans SC | `NotoSansSC-VF.ttf` | 17,773,244 | `763146584CF0710223441356B4395E279021B0806C196614377A7A0174AE074A` | OFL（spec 的许可兼容 CJK 字体）；fontkit family `Noto Sans SC`，31,036 glyphs；默认命名实例 `NotoSansSC-Thin`（CSS 通过 `font-weight:100 900` + `400` 使用） |
| Segoe UI Symbol | `seguisym.ttf` | 2,514,056 | `A4A35DCC62CD30E1A6C97B695ECEF83E59D2B149E3AF834F6A49F11851D56B37` | Windows 系统字体（专有，不能再分发）；9,410 glyphs |
| Segoe UI Emoji | `seguiemj.ttf` | 12,934,920 | `451DF9BB5546055AF625FF86AA72695DF43E8E170B4C6C1316FE44E9C7A22F7C` | Windows 系统字体（专有，不能再分发）；64,883 glyphs；含 COLR/CPAL 彩色表 |

- 补充 A/B 探针项目：`experiments/g01/hyperframes/r1-text-probes/`（`index.html` SHA-256 `1546EC6879193296380CEC089C57809E2B3E44EE082FD06C03265C94C8B75236`），包含 6 行文本：Noto-only、Symbol-first、Emoji-first、正常文本、缺字（U+FFFF / U+10FFFF / U+0378）、符号（☺ ✔ ✉）。本地字体/GSAP 与主项目相同哈希，字体同样忽略。

## 4. 实际结果

### 4.1 CSS 换行与中文渲染（主项目）

- HyperFrames `snapshot --no-browser-gpu` 在 0 / 5 / 9.9666667s 生成 3 张 1920x1080 RGB PNG（`snapshots/r1-text/seek-set-sw/`），主项目 `Fonts: 3 loaded`。
- 72px 长混合行在视觉上分为 **3 行**，换行位置：
  1. `自动视频工具需要准确的中文排版、字体`
  2. `回退、换行和标点，以及 English`
  3. `words、数字 12345 与符号 ★。`
- 像素取证（每帧相同）：3 条文字墨迹行带 y=163..229 / 249..327 / 336..402；各行墨迹 x 范围 131..1413 / 125..1167 / 121..1103，墨迹宽度 1283 / 1043 / 983 px，全部位于 `left 120 + max-width 1300 = 1420` 右边界的左侧。
- 补充 Chrome DOM 探针（同一 HTML/CSS，本地 HTTP，puppeteer-core；非 HyperFrames runtime）测得 `#wrap` 计算样式 `width/max-width=1300px`、`font-size=72px`、`line-height=86.4px`、`font-weight=400`，Range 行盒为 3 个：width `1296 / 1052.72 / 1030.31`，y `140 / 226.39 / 312.78`，height 105。均未超过 1300px。
- 文本在 10 秒内保持静止（对比 frame 0 与非 mover 带：`max=0, differing_pixels=0`）；中文/英文/数字/标点全部显示，无 tofu/缺字；所有非空白字符经 fontkit 检查都在 Noto Sans SC 中（含 `★` U+2605、`、`、`，`、`。`、Latin、数字），因此 `★` 实际不触发 Segoe UI Symbol 回退。
- 主项目文字实际字体来源（CDP `CSS.getPlatformFontsForNode`）：`#wrap` 只有 Noto Sans SC（58 glyphs）；`#emoji` 为 Segoe UI Symbol（3 glyphs）+ Noto Sans SC（15 glyphs）。

### 4.2 Emoji 彩色与 fallback 顺序

- **主项目按 spec 顺序**（Noto Sans SC → Segoe UI Symbol → Segoe UI Emoji）时，emoji 行 `自动 Emoji 回退: 😀 🎬 ✅` 渲染为**单色轮廓字形**，不是彩色 emoji。像素统计：emoji 区域 bbox x=131..915, y=630..711；彩色像素（`max-min>50 且 max>80`）= **0**，亮像素 17,041；CDP 证实 3 个 emoji 字形来自 Segoe UI Symbol，Segoe UI Emoji 在该页面为 `unloaded`。
- 原因由 fontkit + A/B 探针共同确认：Noto Sans SC 不含 😀 U+1F600、🎬 U+1F3AC、✅ U+2705；而 Segoe UI Symbol 和 Segoe UI Emoji **都**覆盖这 3 个码点。CSS 字体回退按声明顺序匹配，Symbol 排在 Emoji 前，因此 Symbol 的单色字形胜出。
- 补充探针（同一系统 Chrome、1920x1080、软件 GPU，PNG 位于 `snapshots/r1-text/probes-combined/`）：

| 行 | 字体栈 | 渲染结果 | 彩色像素 | CDP 实际字体（glyphCount） |
|---|---|---|---|---|
| `noto-only` | 仅 Noto Sans SC | **彩色 emoji**（Chrome 系统回退） | 9,793 | Segoe UI Emoji（custom=false, 3）+ Noto Sans SC（26） |
| `symbol-first` | Noto → Symbol → Emoji（与 spec 同序） | 单色轮廓 emoji | 0 | Segoe UI Symbol（custom=true, 3）+ Noto Sans SC（28） |
| `emoji-first` | Noto → Emoji → Symbol | **彩色 emoji** | 9,786 | Segoe UI Emoji（custom=true, 3）+ Noto Sans SC（27） |
| `normal` | spec 栈 | 正常白色文本 | 0 | Noto Sans SC（18） |
| `missing` | spec 栈 | 3 个带叉方框 tofu | 0 | Noto Sans SC（9；缺字没有额外字体） |
| `symbols` | spec 栈 | ☺ ✔ ✉ 单色符号 | 0 | Segoe UI Symbol（custom=true, 3）+ Noto Sans SC（6） |

- 结论：显式 fallback 顺序决定 emoji 颜色；甚至只声明 Noto Sans SC 时，Chrome 也会通过系统安装的 Segoe UI Emoji 渲染彩色 emoji（证明浏览器存在超出声明 fallback 列表的系统回退）。spec 的 fallback 数组顺序（seguisym 在 seguiemj 前）导致单色 emoji；若目标要求彩色 emoji，应把 `Segoe UI Emoji` 排在 `Segoe UI Symbol` 前（或使用 emoji presentation/专用处理）。这属于 spec/字体配置决策，不是 HyperFrames 渲染失败。

### 4.3 Tofu / 缺字报告

- `missing` 行用 JS 写入 U+FFFF、U+10FFFF、U+0378；fontkit 确认三者均不被 Noto Sans SC / Segoe UI Symbol / Segoe UI Emoji 覆盖（`noto:false sym:false emoji:false`）。
- HyperFrames 渲染该行时实际显示 **3 个交叉方框 tofu**（白色轮廓方框内带 X），且 CLI `snapshot`/`check` 日志没有出现任何缺字/tofu/missing-glyph 警告；`Fonts: 3 loaded` 只报告字体加载，不报告字形覆盖。
- 主项目与探针的 `hyperframes lint`/`hyperframes check --json --no-contrast --no-craft --no-browser-gpu` 退出码分别均为 0，仅有 `timeline_track_too_dense` 警告（时间线元素较多，属结构提示），没有 glyph/missing 类 finding。检索 `hyperframes@0.10.46` dist 中 glyph/tofu 相关代码，只发现通用字体 lint（如 `font_family_without_font_face`、`font_face_local_only`），未发现缺字覆盖校验；因此 Chrome 静默 tofu 在这里确实**不会**被 HyperFrames 报告。
- 独立覆盖检查脚本 `scripts/font_coverage_probe.cjs`（fontkit 2.0.4）可列出哪些码点缺失；本报告用其确认了缺字探针码点。注意浏览器仍可能回退到声明列表之外的系统字体（见 4.2 的 Noto-only 探针），正式方案不能只检查声明字体列表，还需考虑系统回退或限制可用字体。

### 4.4 其他渲染/视频证据

- 主项目 3 张 seek PNG（`snapshot --at 0,5,9.9666667 --no-end --no-browser-gpu`）：
  - `frame-00-at-0s.png` SHA-256 `887D5F552C7863B687A6E4538EFD37B4DBF1866146FDAAC3C9D1BCABFEB982D3`（98,712 字节）
  - `frame-01-at-5s.png` `F0ABF1E6B1ECA683A6427B373A9DE55636D8A50D52A92A534FED1D491AC7C8A5`（98,713 字节）
  - `frame-02-at-9.967s.png` `0CE545181FEFD779377990457925B9000057EEEB4F4A732B96EC872F82B02212`（98,736 字节）
- 探针合并图 `snapshots/r1-text/probes-combined/frame-00-at-0s.png` SHA-256 `EC6A9FEE916B8894C2DD8A6DB570AFCB1D5CF776743A645EBD9311006BA64FBF`（129,438 字节）。
- 主项目 MP4：`hyperframes render spike-project-r1-text --format mp4 --fps 30 --quality draft --workers 1 --no-browser-gpu -o renders/r1-text/hyperframes-r1-text.mp4`，EXIT=0，外层 wall 49.96s，CLI `143.1 KB · 10.0s video · rendered in 39.5s`；SHA-256 `06D72B1B50C4BEF69A7BCE362BC2D77FF1D68A83A78BE7BD1CDB39137255A249`（146,513 字节）。ffprobe 见第 2 节。抽取 MP4 首帧验证：emoji 行彩色像素仍为 0（主项目单色 emoji），背景约 `[15,32,46]`、覆盖层约 `[7,15,25]`（yuv420p/H.264 编码偏差），MP4 不含 Alpha 通道。
- 背景/覆盖层 PNG 采样：背景 `[16,32,48]`，覆盖层叠在背景上 `[8,16,24]`（误差 0）；时间线末帧覆盖层叠在红色矩形上（1600,850）得到 `[112,32,32]`（50% 黑 + `#E04040`），覆盖层外红色矩形 `[224,64,64]`；与 spec 的 layering/alpha 计算一致。

## 5. 执行命令与实际轨迹

工作目录：`E:\projects\autov\experiments\g01\hyperframes`；`HF=node node_modules/hyperframes/bin/hyperframes.mjs`；环境变量见第 2 节。

```text
$HF info spike-project-r1-text --json
$HF lint spike-project-r1-text --verbose
# 0 errors, 1 warning: timeline_track_too_dense（4 个 timed 元素）

$HF snapshot spike-project-r1-text --at 0,5,9.9666667 --no-end \
  -o snapshots/r1-text/seek-set-sw --no-browser-gpu --json --timeout 120000
# EXIT=0, 9.21s；Fonts: 3 loaded；3 PNG + contact sheet

$HF check spike-project-r1-text --json --no-contrast --no-craft \
  --no-browser-gpu --timeout 120000
# EXIT=0, 6.48s，errorCount=0，warningCount=1（timeline_track_too_dense），无 glyph finding

$HF check r1-text-probes --json --no-contrast --no-craft \
  --no-browser-gpu --timeout 120000
# EXIT=0, 9.39s，errorCount=0，warningCount=1（timeline_track_too_dense），无 glyph finding

$HF snapshot r1-text-probes --at 0 --no-end \
  -o snapshots/r1-text/probes-combined --no-browser-gpu --json --timeout 120000
# EXIT=0；Fonts: 3 loaded；1 PNG（加入 symbols 行后复跑，未单独计时）

$HF render spike-project-r1-text --format mp4 --fps 30 --quality draft \
  --workers 1 --no-browser-gpu -o renders/r1-text/hyperframes-r1-text.mp4
# EXIT=0, 49.96s wall；CLI rendered in 39.5s；FFmpeg fallback to GPU H.264
# 日志：Browser: env；screenshot capture · software gpu

node scripts/font_coverage_probe.cjs
# fontkit 2.0.4；打印三字体名/numGlyphs；wrap 字符全部 Noto:true；
# 😀/🎬/✅ 与 ☺/✔/✉ Noto:false、Symbol/Emoji:true；U+FFFF/U+10FFFF/U+0378 三者皆 false

node scripts/probe_font_usage.cjs
# 补充 DOM/CDP 探针（本地 HTTP + 系统 Chrome 158 + puppeteer-core）；
# 输出 snapshots/r1-text/font-usage-cdp.json，无外部请求被放行/发起（blockedNonLocalRequests=[]）
```

- 辅助脚本/证据：`scripts/analyze_r1_text.py`、`scripts/font_coverage_probe.cjs`、`scripts/probe_font_usage.cjs`；日志 `snapshots/r1-text/snapshot-sw.log`、`probes-combined.log`、`check-main.log`、`check-probes.log`、`font-coverage.log`、`font-usage-cdp.json`。

## 6. 失败、异常与未测项

| 项 | 现象/原因 | 处置 | 是否保留 |
|---|---|---|---|
| Emoji 单色而非彩色 | spec fallback 顺序是 Noto → Symbol → Emoji；Symbol 覆盖这些 emoji 码点并先被匹配；emoji 行彩色像素 0 | 已用 A/B 探针证明 Emoji-first 可得到彩色；主项目未改 spec 顺序，作为发现/建议提交 | 保留，需 spec/配置决策 |
| `★` 未触发符号回退 | Noto Sans SC 自身覆盖 U+2605；主项目 `#wrap` CDP 只使用 Noto Sans SC | 记录实际行为；未把 Symbol fallback 当成本 spec 文本已验证的路径；CDP probe 的 `symbols` 行另证 ☺✔✉ 回退到 Symbol | 记录 |
| 初始 check 失败 | 探针 HTML 放在主项目根目录，`check` 报 `multiple_root_compositions` error（exit 1） | 移至独立项目 `r1-text-probes/`；主项目复跑 `check` exit 0，只剩 `timeline_track_too_dense` warning | 已修复 |
| 字体未内联提示 | Noto 16.9 MB、Symbol 2.4 MB、Emoji 12.3 MB 超过 2 MB inline 限制，CLI 提示 bundle 非自包含 | 本地项目服务加载字体，渲染正常；正式打包需处理字体资产 | 保留为限制 |
| 404 / CaptureProxy 日志 | 各次运行出现 `[non-blocking] Failed to load resource ... 404`（疑似本地 favicon，未证实）及若干 `[CaptureProxy:REFUSED] class=reserved`（目标 host 未记录） | 不影响本次渲染；来源未确认，保留 | 保留 |
| 编码器不稳定 | 本轮 MP4 实际 `h264_qsv`；前序 1080p 任务同配置曾得到 `h264_nvenc` | 记录实际 tag；正式方案需锁定编码器 | 保留为风险 |
| 未测项 | 完整 R1 全部字符矩阵/缺字回退/换行标点规则/字重/行高/字形 shaping；彩色 emoji 经 MP4 编码后的表现；透明背景/透明输出；HDR/10-bit/4:4:4；音频；性能/资源门槛；取消；跨机复现；字体全量许可与替换；浏览器平台字体 CDP 之外的所有 API | 保持 `not_run`，不得宣称 R1 或 G01 通过 | 未测 |

## 7. 许可、安全与隔离

- 许可：Noto Sans SC 为 OFL；Segoe UI Symbol / Segoe UI Emoji 为本机 Windows 系统字体，专有且不得再分发，本轮仅从本机复制供 spike 使用；本地 vendored GSAP 3.15.0 为 GreenSock Standard License；HyperFrames 0.10.46 为 Apache-2.0；FFmpeg 为 G02 BtbN LGPL-2.1 shared 构建，MP4 走 GPU H.264 编码。`node_modules`、字体副本、渲染产物与快照均已被 `.gitignore` 覆盖，未提交。
- 网络/遥测：继续使用前序的 `HYPERFRAMES_NO_TELEMETRY=1`、`DO_NOT_TRACK=1`、`HYPERFRAMES_NO_UPDATE_CHECK=1`、`HYPERFRAMES_NO_AUTO_INSTALL=1`、`HYPERFRAMES_SKIP_SKILLS=1`、`PRODUCER_RESTRICT_PAGE_NETWORK=true`；未调用账号/云/计费/分享/TTS/模型安装或外部 AI 服务。补充 DOM/CDP 探针只连接 `127.0.0.1`，并通过请求拦截阻止非本地请求（`blockedNonLocalRequests=[]`）。
- 隔离：新文件仅在 `experiments/g01/hyperframes/spike-project-r1-text/`、`experiments/g01/hyperframes/r1-text-probes/`、`experiments/g01/hyperframes/scripts/` 与本报告；未修改共享文件，未提交，未勾选 OpenSpec 任务。CLI 仍会写项目内 `.hyperframes/` 及用户目录 `~/.hyperframes/` 配置（前序已记录），因此不是完全自包含的隔离环境。Chrome 以系统浏览器进程运行，未验证不可信 HTML/JS 的容器/VM 级隔离。

## 8. 结论与下一步

- 结论：**部分结果（in_progress）**。HyperFrames 0.10.46 + 系统 Chrome 158.0.8127.108 可正确渲染该 R1 文本 probe 的 3 行 CSS 换行、全部中文/英文/数字/标点与 `★`（Noto Sans SC 全覆盖，无 tofu）；指定 fallback 顺序会把 😀 🎬 ✅ 渲染为 Segoe UI Symbol 的单色字形而非彩色 emoji，但将 Segoe UI Emoji 提前或仅保留 Noto 时 Chrome 可渲染彩色 emoji（后者依赖系统字体回退）；Chrome 对无字体覆盖的 U+FFFF/U+10FFFF/U+0378 静默绘制 tofu，HyperFrames snapshot/lint/check 未报告任何缺字警告，需独立字形覆盖检查。该 probe 不是完整 R1，也不构成 G01 通过，任务不勾选。
- 下一步：与设计/规格负责人确定 emoji 呈现预期与 fallback 顺序（彩色 emoji 建议 `Segoe UI Emoji` 优先于 `Segoe UI Symbol`）；在 G01 工具链中加入独立缺字检查（覆盖声明字体与实际系统回退），并在产品输出中阻止静默 tofu；补齐 R1 完整矩阵、透明/Alpha 与性能/隔离证据后再与其他候选对比并由 ADR 冻结默认 Renderer。
