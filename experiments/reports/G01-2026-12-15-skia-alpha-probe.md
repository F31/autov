# G01 增量报告：rust-skia 透明背景与文字 Alpha 探针

- 实验：G01 — 主 2D Renderer 证伪
- 状态：in_progress（R1 透明/Alpha 子集推进；完整 R1 与 G01 门槛未完成）
- 对应任务：`build-base-v092#1.2`（未完成，未勾选）
- 计划：`experiments/plans/G01.md`
- 样本规格：`experiments/g01/render-spec-alpha-probe.json`
- 日期：2026-12-15（UTC+08:00）

## 目标

为 rust-skia CPU raster 增加透明背景与元素/文字 alpha 能力，验证：

- `#RRGGBBAA` 颜色；
- 透明画布背景（alpha=0）；
- 半透明文字和矩形；
- 透明 PNG 输出的 alpha 通道；
- 既有不透明场景不回归。

## 结果

- 规格：1920x1080、30fps、1s、透明背景 `#00000000`，Noto Sans SC + Segoe fallback，文字颜色 `#FFFFFFB0`（69% alpha），50% 红色矩形，50% 黑色覆盖层。
- 本探针为 30 帧；顺序渲染 debug 652.401ms（平均 21.747ms/帧），3 个 seek 检查与顺序帧逐字节一致。
- 本探针字符检查为 `glyphs: checked=61, missing=[]`。
- 像素证据（采样 RGBA）：
  - 背景 `(0,0)` = `[0,0,0,0]`；
  - 50% 黑色覆盖层 `(1605,725)` = `[0,0,0,128]`；
  - 不透明红色矩形中心 = `[224,64,64,255]`。
- 对采样网格统计：alpha 值从 0 到 255；透明像素、部分透明像素与不透明像素均存在；
  文字/边缘出现部分 alpha，说明透明画布到 PNG 的 alpha 未被压平。
- 代表帧：`experiments/g01/skia_spike/samples-alpha/frame_0000.png`，
  SHA-256 `58EBCB2FC4CD324583E3F1798231F91C3324CCC442832E5B88E23DEEC5F81C40`。
- 640x360 不透明样本 `frame_0000.png` 哈希仍为 `7D8CF239...65DDE1`，未回归。

## 限制与未测项

- 透明画布主用于验证 alpha 输出；未测试透明画布下覆盖层/文字边缘对黑、白、彩色底的整套预乘矩阵。
- 未实现文本关键帧变换、透明 H.264/WebM/ProRes 输出；当前只有 RGBA PNG。
- 没有验证 CICP/ICC、10-bit、HDR 或跨设备 alpha 行为。
- 本探针未在其他候选上复测。
- 透明 PNG 的 alpha 数据由 Pillow 采样统计，不是完整像素 golden/容差门禁。

## 结论

rust-skia 的透明画布、8 位 alpha 颜色和 PNG alpha 输出在当前 CPU raster 路径中可用；完整 Alpha/色彩门禁和 R1 仍待补测，候选和任务均未通过/完成。
