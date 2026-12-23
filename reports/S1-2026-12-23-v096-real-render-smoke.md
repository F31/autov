# V0.9.6 R4 真实渲染 smoke（2026-12-23）

结论：**primary-only 的最小二维 Composition 可以经现有 CLI/Skia/FFmpeg 产出真实 MP4；含非 primary 轨道（audio/caption/overlay）的当前 R4 验收项目会被 M0 renderer 拒绝。** 因此工作台的真实预览/渲染仍不能标记完成，阻塞在渲染器对非 primary 轨道的支持，而不只是 UI。

## 1. 环境

- 构建：`zip_sha256=f957ea35f2ce62400e6338233f2c8d89c0356552357188dc709426c0483a4179`（dist 的 `autov.exe` / Host protocol 20）
- workspace：`E:\projects\autov\target\autov-demo-workspace`
- actor：`local-user`
- font：`Segoe UI` → `C:\Windows\Fonts\segoeui.ttf`（仅用于满足 Compiler 的非空字体资源要求；该最小场景无 text layer）
- FFmpeg / ffprobe：当前 shell PATH 中的本机工具（Host 环境 `AUTOV_FFMPEG` / `AUTOV_FFPROBE`）

## 2. 当前 R4 验收 fork 的失败（预期缺口）

命令意图（fork 的现有 Rev16，含 audio track）：

```text
autov render --project r4-remove-scene-undo-acceptance --revision rev-c2ec35622c31-16 --fps 30 \
  --font Microsoft YaHei=C:\Windows\Fonts\msyh.ttc --actor local-user --workspace <ws> --timeout-ms 180000
```

结果：

- plan：`plan-6ad61fa0b38baab0b76c9fa2`
- job：`job-2a21851bbc1d7bb68b8bc562`
- state：`failed`，progress 0/2
- terminal_reason：`the M0 2D scene renderer does not draw overlay/caption/audio tracks (1 track(s) present); only the primary scene track is supported`

这说明：**当前含旁白/字幕轨的 R4 项目不能通过这个 renderer 产出画面**。不能把 primary 画面冒充完整成片，也不能静默丢弃该轨道。

## 3. Primary-only 最小真实渲染成功

为验证 CLI → Compiler → Job → Skia → FFmpeg 的基础路径，创建独立测试项目：

- project：`r4-real-render-acceptance`
- name：`R4真实渲染验证`
- Rev1：空项目 `rev-beea037e84cd-1`
- 用 CLI `apply`（无 BOM JSON）提交 3 个命令：
  - `add_scene`：`scene-render`，1s fixed duration `{ticks:1000,timebase_num:1,timebase_den:1000}`
  - `add_layer`：`layer-render`，rect 480×270，rgba(90,120,180,255)，corner_radius 12
  - `set_primary_placement`：sequential `[scene-render]`
- 结果：`rev-beea037e84cd-2`（parent Rev1，command_digest `e419bb1419a24d7974f207523429c3007dd890b05762835c259b34f6965df876`；changed_objects: scene/layer/placement）

渲染命令：

```text
autov render --project r4-real-render-acceptance --revision rev-beea037e84cd-2 --fps 30 \
  --font Segoe UI=C:\Windows\Fonts\segoeui.ttf --actor local-user --workspace <ws> --timeout-ms 180000
```

结果：

- plan：`plan-f706513e1f9101e93d3fdd7f`
- plan_hash：`f706513e1f9101e93d3fdd7f392d67240ba28e9c3508ba5674846be58d75aa64`
- job：`job-b4fbcd713e506b6ba5a054f5`
- kind：`production`
- state：`succeeded`
- progress：2/2 nodes
- artifact：`artifact-8fa935edcf75c7987f72b226`
- media_type：`video/mp4`；kind `rendered_video`
- byte_len：`9890`
- content_hash：`2310f9fac4a88f32c71ddf68c99b46b3b3c3dc365809c5607a21211c14ec21f7`

ffprobe（同一 workspace blob）：

- codec：h264
- 1920×1080
- r_frame_rate：30/1
- duration：1.000000 s
- nb_frames：30
- 文件 SHA-256 = artifact content_hash = `2310f9fa…21f7`

## 4. 结论与下一步

- 真实编译/渲染/编码的最小基础路径已跑通，有真实 MP4 artifact 与 ffprobe 证据。
- 当前带有 audio/caption/overlay track 的 R4 组合不能被 renderer 预览或成片；这是真实预览的硬阻塞。
- 下一步（未完成）：
  1. 在 6.2/6.3 范围内为 renderer 实现 non-primary 轨道或明确拆分画面/音频预览；
  2. 把真实帧/片段预览接入工作台（Host preview 请求 + UI 显示），显示“近似预览/未支持轨道”等诚实状态；
  3. 对含中文文本的 Composition 做真实字体渲染 golden；
  4. 继续真实媒体/旁白轨处理，不将 primary-only 验收冒充 R4 完整真实预览。

任务保持未完成，不勾选 R4-UI-17 / 6.2 / 6.3。

## 2026-12-23 追加（R4-UI-17c）：muted audio 允许后的 Rev16 真实 MP4

此前“含 audio track 被拒绝”的记录来自旧 build；随后 renderer 允许空轨道和 muted audio（非静音/overlay/caption 仍拒绝）。同一 fork Rev16 用新 key 重跑成功：job-76d1f28c7eb6dc1d88423053，2/2，artifact-416c71862e89370f323f188c，video/mp4 16104 bytes，hash 845f34120dd90503a43d891d56a547cc029df71bd37061f7a251cbc5c56ec99b，ffprobe h264 1920×1080 30/1 10.000s 300 frames，无音频流（muted audio 未贡献）。未静音 audio/caption/overlay 仍不支持；任务保持未完成。
