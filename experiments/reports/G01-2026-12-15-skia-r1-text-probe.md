# G01 增量报告：rust-skia R1 文本探针（换行、回退、缺字报告）

- 实验：G01 — 主 2D Renderer 证伪
- 状态：in_progress（R1 文本子集推进；完整 R1 与 G01 门槛未完成）
- 对应任务：`build-base-v092#1.2`（未完成，未勾选）
- 计划：`experiments/plans/G01.md`
- 样本规格：`experiments/g01/render-spec-r1-text-probe.json`；负向缺字规格 `experiments/g01/render-spec-missing-glyph.json`
- 日期：2026-12-15（UTC+08:00）

## 目标

在当前 rust-skia CPU raster spike 中验证 R1 文本门禁的一部分：

- 自动换行；
- 主字体缺失时的 emoji/符号 fallback；
- 缺字必须显式报告，不允许静默 tofu；
- 与既有 640x360/1080p10s 输出保持回归一致性。

该探针仍不是完整 R1；透明背景、文本关键帧变换、完整 Unicode 断行/复杂 shaping 尚未覆盖。

## 字体与许可

- 主字体改为可再分发的 `Noto Sans SC` 变量字体：
  `C:/Windows/Fonts/NotoSansSC-VF.ttf`，SHA-256
  `763146584CF0710223441356B4395E279021B0806C196614377A7A0174AE074A`。
  上游 Noto Sans SC 采用 SIL OFL 1.1；许可文本与来源已记录在
  `experiments/g01/licenses/NotoSansSC-OFL.txt` 和 `experiments/g01/licenses/README.md`。
  字库文件本身未提交。
- Fallback：`Segoe UI Symbol`（`seguisym.ttf`）与 `Segoe UI Emoji`（`seguiemj.ttf`），
  仅作为 Windows 本机回退使用，不能再分发；哈希见 licenses README。
- 此前 640x360 与 1080p10s 早期样本仍使用 SimHei（专有）；本报告不把那些早期
  输出当作最终字体合规证据。

## 实现

- Renderer 加载 primary + 有序 fallback 字体，按字符选择第一个含该字形的字体；
  全部字体均无该字形时，缺失清单在渲染前返回并终止进程，避免静默 tofu。
- 文本元素新增可选 `max_width`；开启时先按字/词测量宽度，再贪心换行。
  ASCII 单词保持为不可拆原子，非 ASCII 字符按单个字素拆分；行首禁则标点
  （、。，．・：；！？）等在换行时被保留在上一行。
- 无 `max_width` 且主字体覆盖全部字符时继续走原有 `draw_str` 路径；
  640x360 样本 `frame_0000.png` 哈希保持 `7D8CF239...65DDE1`，回归一致。
- 旧 spec 未使用 fallback，原有 `glyphs: checked=21, missing=[]` 与 alpha/seek 检查不变。

## 结果

```text
# R1 text probe
glyphs: checked=67, missing=[]
frames: count=300, sequential_render_ms=7269.342, average_ms=24.231  # debug
background_pixel=[16, 32, 48], overlay_pixel=[8, 16, 24], overlay_channel_error=0
seek: [(0.0, 0), (5.0, 150), (9.966666666666669, 299)], equality_with_sequential=true
```

- 长文本在 1920x1080 画布上自动换行为 3 行；首字符、行尾与行首标点经人工查看
  未出现行首禁则标点问题。
- Emoji `😀 🎬 ✅` 由 fallback 渲染为可辨识字形；`★` 符号可见；无 tofu。
  当前 Skia 路径下 emoji 显示为白色单色字形，不是彩色 emoji。
- 默认缺字检查在渲染前返回错误；负向 fixture 使用 Unicode noncharacter
  U+FDD0，退出码为 1，错误信息包含
  `configured fonts (primary ... + 2 fallbacks) are missing glyphs for: ['\u{fdd0}']`。
- 当前探针的 300 帧（debug）顺序渲染约 7.27s；4 个 seek/检查帧按需写出，
  检查帧哈希与顺序帧一致。该计时是单次 debug 观察，不是 P95 或发布门禁。
- 代表帧：`experiments/g01/skia_spike/samples-r1-text/frame_0000.png`，
  SHA-256 `51D5418B9D5FC131AFBCD5D7D941622449D50ABC386C63FD360FC01255CC19A8`。

## 实际命令

```text
cargo run --quiet --manifest-path experiments/Cargo.toml -p autov-g01-skia-spike -- `
  experiments/g01/render-spec-r1-text-probe.json experiments/g01/skia_spike/out-r1-text

# 负向缺字：预期退出 1，无输出 PNG
cargo run --quiet --manifest-path experiments/Cargo.toml -p autov-g01-skia-spike -- `
  experiments/g01/render-spec-missing-glyph.json experiments/g01/skia_spike/out-missing
```

## 失败、限制与未测项

- 简单手写换行不是完整 Unicode 断行：未实现完整标点禁则（特别是行尾禁则）、
  字素簇/组合字符、连字、kerning、RTL/Indic 等复杂 shaping。
- emoji 目前是单色 fallback 渲染，不是彩色 emoji；若 R1 要求彩色 emoji，需要
  另选实现或明确不承诺。
- 透明背景与关键帧变换尚未接入；音频、取消、异常 shutdown、安全隔离未测。
- 其他两个候选尚未使用该文本 spec 复测；不能据此做最终跨候选对比。
- R1 完整 300 帧序列尚未全部写出为 PNG；仅验证顺序渲染/seek 与代表帧。
- G01 任务 `1.2` 仍未完成；不得据此冻结默认 Renderer。
