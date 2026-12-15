# G01 增量报告：Lumina R1 文本探针（中文排版/换行/字体回退/缺字）

- 实验：G01 — 主 2D Renderer 证伪
- 状态：in_progress（仅 R1 文本特征探针；Lumina 0.5.0 **原生不通过**该探针，完整 R1 与 G01 门槛未完成）
- 对应任务：`build-base-v092#1.2`（未完成，未勾选任何 OpenSpec 任务）
- 计划：`experiments/plans/G01.md`
- 样本规格：`experiments/g01/render-spec-r1-text-probe.json`（SHA-256 `f86b6ba62a1adc93e63c3e74558e5ec376dbc5ac5a84628a37d9478aa45d0426`）
- 日期：2026-12-15（UTC+08:00）

## 候选、字体与探针

- 候选：复用已安装的 crates.io `luminafx-cli` 0.5.0（MIT；二进制 SHA-256 `363d98bb28cbceed79011b51614216452609154029c02101b4c73bc506d6231b`）。未重装、未提交；Skia CPU（tiny-skia 0.12.0），无 GPU 设备；Vello 本次未重跑（前序报告已记录其 DX12 CPU fallback 崩溃）。
- 字体（均直接读取本机系统文件，未复制/提交字体）：
  - `C:/Windows/Fonts/NotoSansSC-VF.ttf`，17,773,244 字节，SHA-256 `763146584cf0710223441356b4395e279021b0806c196614377a7a0174ae074a`；fixture 标注为 OFL 的 CJK 字体，本次未独立完成许可审计。
  - `C:/Windows/Fonts/seguisym.ttf`，2,514,056 字节，SHA-256 `a4a35dcc62cd30e1a6c97b695ecef83e59d2b149e3af834f6a49f11851d56b37`；Segoe UI Symbol，Windows 专有系统字体，仅本机 fallback，不可再分发。
  - `C:/Windows/Fonts/seguiemj.ttf`，12,934,920 字节，SHA-256 `451df9bb5546055af625ff86aa72695df43e8e170b4c6c1316fe44e9c7a22f7c`；Segoe UI Emoji，Windows 专有系统字体，仅本机 fallback，不可再分发。
- 本地离线 probe：`experiments/g01/lumina/r1_text_probe/`，只依赖 fontdue `=0.9.4`（与 Lumina 0.5.0 相同），用于读取字体 cmap、复刻引擎逐字选择规则、测量宽度并生成外部换行计划；`cargo build --release --offline` 成功（首次含 serde_json 的版本因锁定的 serde 1.0.229 被 yanked 而离线解析失败，移除 serde_json 后成功）。
- 证据：`experiments/g01/lumina/renders/r1text/`（`skia/`、`logs/`、`adapter-wrap-plan.json`）；渲染产物被本地 `.gitignore` 忽略。

## 核心结论（原生引擎缺口）

1. **自动换行：原生不支持。**
   - v0.5.0 `TextProps` 没有 `max_width`/wrap 字段；场景中保留 `"max_width": 1300` 时，`validate` 返回 `valid:true, errors:[], warnings:[]`，即未知属性被**静默忽略**（不是被拒绝，也不是生效）。
   - 带 `max_width` 的 native 场景与去掉它的 control 场景，preview 图像 **SHA-256 完全相同**（`a094da78…b30e43`）。
   - probe 用与引擎相同的 fontdue 度量测得长句单行 advance 宽度 **3354.84 px**（字号 72，x=120，画布可用宽 1800px，超过 `max_width` 1300）；native 渲染为**单行并在画布右缘被裁剪**：标题区白像素 11,868，bbox `[133,162,1915,226]`，y=300..560 区间白像素为 0（没有任何第二行）。中文、拉丁词、数字、标点、`★` 在可见部分均正常成形，但句子后续内容不可见。
2. **字体回退：引擎源码有按字符 fallback，但在本 fixture 字体栈上实际失效。**
   - 源码规则为按 `font.metrics(c, 16.0).advance_width > 0.0` 选择字体；fontdue 对未映射字符返回 `.notdef` 字形，而这三个字体的 `.notdef` advance 均 >0（Noto：16px=16.0、72px=72.0；Segoe：16px=10.3281、72px=46.4766）。因此首选字体 Noto 永远“有宽度”，fallback 永远不会被触发。
   - probe 对 fixture 的 61 个不同字符检查：原生规则选出无实际字形的字符 4 个——`😀 U+1F600`、`🎬 U+1F3AC`、`✅ U+2705`、`U+FDD0`，均错误选到 `NotoSansSC-VF`（实际 cmap 应分别落到 Segoe 或全部缺失）。
   - 三字体 native 场景与只加载 Noto 的场景 preview 图像 **SHA-256 完全相同**（同一 `a094da78…`）；`😀 🎬 ✅` 在 native 渲染为 Noto 的 `.notdef` tofu 方框（3 个带 X 的方框，emoji 区白像素 6,426，bbox `[133,629,893,709]`）。
   - 显式 `font_id` 路由**可以工作**：直接指定 `seguiemj` / `seguisym` 的场景可渲染这 3 个 emoji（fontdue 输出为单色轮廓/填充字形，非彩色 COLR 渲染）；说明字形数据可用，缺口在引擎的自动选择逻辑。
3. **缺字报告：不报告。**
   - 使用同目录负例 `experiments/g01/render-spec-missing-glyph.json`（`U+FDD0` 非字符）翻译为 `g01-lumina-r1-missing-glyph.lsf`（640x360，Noto 36px，单帧 preview t=0.0）。
   - `validate` 返回 `valid:true, errors:[], warnings:[]`；preview 日志只有写入提示，无 `WARN`/`ERROR`/缺字提示；`U+FDD0` 被画成 Noto 的 tofu 方框（区域 x=185..240、y=40..130 有 234 个白像素，bbox `[196,55,223,89]`）。**缺字是可见的 tofu，但没有结构化报告/告警**，不满足 R1“缺字必须可见地报告，不得静默替换”的门槛。
4. **适配器辅助结果（单独展示，不代表原生能力）**：`g01-lumina-r1-adapter.lsf`（meta 标题明确标注 `ADAPTER-ASSISTED ... not native engine behavior`）。
   - 使用 fontdue（与引擎同版本）按原 spec 的 `max_width: 1300` 以简单贪心 CJK/拉丁断行规则预先把长句拆成 3 个 Text 对象，测得行宽 1296.00 / 1037.30 / 1005.70 px，均 ≤1300。
   - 渲染验证：三行白像素 bbox 分别为 `[133,162,1411,226]`、`[127,256,1149,333]`、`[123,350,1077,413]`（均在 x=120..1420 内），标题区 x=1420..1920、y=140..460 无白像素（无溢出）。
   - emoji 行拆成 Noto 前缀（测得 534.10px）+ 显式 `font_id=seguiemj` 的 emoji run（x=654.10）；渲染出单色 😀🎬✅ 图标（emoji 区 x=900..1000 有 2,325 白像素，native 同区为 0）。
   - 该换行器只是逐字 advance 的贪心演示，**不是**完整 Unicode 断行（UAX #14）、连字符/标点禁则、shaping/kerning 或生产级适配器；仅用于把“可预处理的适配路径”与“原生能力”区分开。

## 实际检查结果

| 检查项 | 实际结果 | 判定 |
|---|---|---|
| 全部场景 validate | native/control/noto-only/emoji-direct/adapter/missing-glyph 六个场景均 `valid:true, errors:[], warnings:[]`，退出 0 | PASS（但不能据此认为 `max_width` 或缺字被识别） |
| 帧尺寸/帧数 | native 序列 300 帧 `frame_0000..0299`，1920x1080、RGBA、alpha=255 | PASS |
| 背景/覆盖层 | (10,10)=(16,32,48)；50% 覆盖层内部三点=(8,16,24)，外部为背景 | PASS |
| mover | t=0/5/9.9667 采样与 keyframe 轨迹一致；末帧旧位置恢复背景 | PASS |
| 原生换行 | 无换行；单行 advance 3354.84px；渲染裁剪（白像素到 x=1915，无第二行像素） | 不通过（能力缺口） |
| 原生 fallback | 3 字体栈与 Noto-only 帧完全相同；emoji 为 Noto tofu | 不通过（能力缺口） |
| 缺字报告 | `U+FDD0` 渲染为 tofu 方框；validate/preview 无任何警告或错误 | 不通过（能力缺口） |
| 随机 seek | preview t=0.0/5.0/9.9666667 与连续帧 0/150/299 SHA-256 完全相同（max_abs_diff=0、差异像素=0） | PASS |
| 重复渲染 | 两次 300 帧序列逐帧 SHA-256 相同，聚合帧哈希 `f820c35d61a26f6ac9097436dc955b84d0154b45a2c5d805ff4579838d0377be` | PASS |
| 适配器换行 | 3 行均在 x≤1411（限值 1420）内，x=1420..1920 无文字像素 | PASS（仅适配器结果） |
| 适配器显式 emoji 路由 | emoji 以 Segoe 字形渲染（与原生 tofu 明显不同） | PASS（仅适配器结果） |
| 自动检查脚本 | `python analyze_r1_text_frames.py`：`SUMMARY passed=20 failed=0 total=20` | PASS（20/20 为对上述观测事实的断言；原生换行/fallback/缺字报告的能力缺口仍按“不通过”判定，不因脚本全绿而改变） |

关键哈希：

- native / control / noto-only 的 `preview_t0.0.png` 及 native `frame_0000.png`：`a094da78ba4c41ed677c42ddbf1b8af257a6567a8be1f1655791c26c11b30e43`
- native `frame_0150.png` / `preview_t5.0.png`：`f6daba14239ed74e68898f3fdea31a0f61c8f9299a95510a8254a2f891b583d6`
- native `frame_0299.png` / `preview_t9.9666667.png`：`82402b40978e5f199c901a7ea3fa706a016db7d65618973ee4bcab2057315da6`
- 显式 emoji 直连 `emoji_direct/preview_t0.0.png`：`68308ac022674ebf69fdd489c9d092f132a976e13ba8bac6eb199063e87cbeca`
- adapter `preview_t0.0.png`：`94f3db3782469b0372ad36f104599a471faeeb871a6768ca0669c68d78ad7dea`
- missing-glyph `preview_t0.0.png`：`bcb983f13088a1da79f3d06d1ccef6fea10fb854662f787a36570ed463e3487c`
- 文件哈希：native `17694a00…104d6`、control `7671077a…572854`、noto-only `df66c3cd…047b9`、adapter `a594a609…168464`、missing-glyph `49b251d3…f59b0c`（完整值见场景文件与日志）。
- 资源（粗略）：native 300 帧 PNG 序列 wall 6.379s / 6.010s，CLI 自报 `render complete in` 4.71s / 4.43s；每次输出 32,530,445 字节；preview wall 1.529s / 1.654s / 1.652s。单机共享环境，仅作观察，不作性能门槛。

## 执行命令与实际输出

```text
# 工作目录 experiments/g01/lumina；CLI 为已安装的 _external/install/bin/lumina-cli.exe
lumina-cli validate g01-lumina-r1-native.lsf --json
# => valid:true, errors:[], warnings:[]（exit 0；max_width 未报 UNKNOWN_PROPERTY）
lumina-cli --scene g01-lumina-r1-native.lsf --output renders/r1text/skia/native/seq_a --format png --backend skia --verbose
# => exit 0；300 帧；[lumina] render complete in 4.71s；wall 6.379s
lumina-cli --scene g01-lumina-r1-native.lsf --output renders/r1text/skia/native/seq_b --format png --backend skia --verbose
# => exit 0；300 帧；[lumina] render complete in 4.43s；wall 6.010s
lumina-cli --scene g01-lumina-r1-native.lsf --output renders/r1text/skia/native/previews/preview_t0.0.png --preview 0.0 --backend skia
lumina-cli --scene g01-lumina-r1-native.lsf --output renders/r1text/skia/native/previews/preview_t5.0.png --preview 5.0 --backend skia
lumina-cli --scene g01-lumina-r1-native.lsf --output renders/r1text/skia/native/previews/preview_t9.9666667.png --preview 9.9666667 --backend skia
# => 均 exit 0；wall 1.529 / 1.654 / 1.652s

# 对照场景（仅用于证明能力缺口，不是产品场景）
lumina-cli --scene g01-lumina-r1-native-control.lsf --output renders/r1text/skia/control/preview_t0.0.png --preview 0.0 --backend skia
lumina-cli --scene g01-lumina-r1-noto-only.lsf --output renders/r1text/skia/noto_only/preview_t0.0.png --preview 0.0 --backend skia
lumina-cli --scene g01-lumina-r1-emoji-direct.lsf --output renders/r1text/skia/emoji_direct/preview_t0.0.png --preview 0.0 --backend skia

# 适配器辅助场景（仅演示预处理；不是原生能力）
lumina-cli --scene g01-lumina-r1-adapter.lsf --output renders/r1text/skia/adapter/preview_t0.0.png --preview 0.0 --backend skia
# => exit 0；3 行 + 显式 emoji run 均渲染

# 缺字负例（RenderSpec 非 LSF，先翻译再渲染）
lumina-cli validate g01-lumina-r1-missing-glyph.lsf --json     # => valid:true, no warnings
lumina-cli --scene g01-lumina-r1-missing-glyph.lsf --output renders/r1text/skia/missing_glyph/preview_t0.0.png --preview 0.0 --backend skia
# => exit 0；U+FDD0 为 Noto tofu 方框，日志无警告

python analyze_r1_text_frames.py
# => SUMMARY passed=20 failed=0 total=20
```

本地 probe：

```text
cargo build --release --offline            # fontdue 0.9.4；7.05s
target/release/g01-r1-text-probe.exe renders/r1text/adapter-wrap-plan.json
# => Noto VF loaded glyph_count=31036; notdef_advance_72: Noto=72.0, seguisym=46.4766, seguiemj=46.4766
# => emoji/missing 4/61 chars: native choice NotoSansSC-VF has_glyph=false
# => wrap line widths 1296.00 / 1037.30 / 1005.70; adapter_emoji_prefix_width=534.10
```

## 未测项与局限

- 未验证完整 R1：复杂 shaping/kerning、variable font 轴/字重选择（本次仅默认实例）、完整 UAX #14 断行与禁则、标点挤压、双向文字、字号/字重组合、透明背景与文本关键帧变换、字体回退策略的其他字体栈。
- 未验证彩色 emoji（COLR/CPAL）；fontdue 直连 Segoe 得到单色轮廓，不能据此宣称支持彩色字形。
- 未跑 Vello、MP4、WebM/GIF/EXR、透明/Alpha 导出、性能 P95/内存/取消、安全隔离与完整依赖许可/SBOM；这些仍为 `not_run`/未完成。
- 适配器换行只是基于 fontdue 逐字 advance 的贪心演示，未处理全部 Unicode 断行与 shaping；不得当作生产级排版或 Lumina 原生产能。
- 缺字负例的 RenderSpec 不是 LSF，直接 `validate` 会报缺少 `version`；本报告使用翻译后的 LSF。原始 fixture 未修改。

## 边界、许可与结论

- 新增文件仅位于 `experiments/g01/lumina/` 与本报告；未修改共享文件（`experiments/registry.yaml`、`experiments/plans/G01.md`、`experiments/g01/README.md` 等），未提交、未 push，未标记 OpenSpec 任务完成。本次未使用网络；字体全部为本机文件，未复制/提交字体；Segoe 字体为 Windows 专有，Noto 许可依 fixture 说明但未审计。
- **结论：Lumina 0.5.0 原生在 R1 文本探针上不通过**——没有自动换行（`max_width` 被静默忽略、单行超宽裁剪）、配置的 fallback 字体实际不生效（emoji 变成 Noto `.notdef` tofu）、缺字不会被报告（`U+FDD0` 仅渲染为 tofu，validate 无警告）。原生能正确渲染 Noto Sans SC 的中文/拉丁/数字/标点/★（在可见范围内），显式 `font_id` 直连 Segoe 也能渲染单色 emoji。适配器辅助场景可展示三行换行与显式 emoji 路由的可行路径，但必须作为外部预处理另行开发与评审，不能写成引擎原生支持。
- **下一步**：该候选若要进入 G01 比较，需要引擎侧修复/实现自动换行、基于真实 cmap 的字体回退与缺字结构化报告（或由适配器明确承担并在 ADR 中登记）；随后再补完整 R1、Vello/导出、性能与许可/SBOM 证据。任务 `build-base-v092#1.2` 仍未完成。
