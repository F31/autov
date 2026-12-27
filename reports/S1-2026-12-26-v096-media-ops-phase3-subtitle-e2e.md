# 6.3 MediaOp Worker Subtitle E2E（2026-12-27）

## 新增覆盖

扩展现有真实 child worker MediaOp 测试：

`real_worker_executes_media_op_cut_with_file_handles`

在 Cut 完成后，继续使用同一个 worker providers：

- 输入同一 composed source（1280x720，6帧）；
- 发起 `MediaOpRequest::Subtitle`：
  - font_path = `C:/Windows/Fonts/arial.ttf`
  - font_size=16，safe_bottom_margin=4
  - cue 0..100ms `"Worker subtitle OK"`
  - preserve_audio=false
- 验证：
  - MediaOpResult::Subtitle；
  - result.output_path 为请求 staging 路径；
  - cue_count=1；
  - subtitled.mp4 文件存在。

该路径实际覆盖：

- worker_proxy 的 subtitle font → `input-font` File handle（字体字节hash/len）；
- 普通 FileSource → `input-media-N` handle；
- worker binary resolve 字体 handle 回 font_path；
- Worker Task/Result MediaOp 往返；
- FFmpeg drawtext 后端。

无 Arial 字体的平台会输出 `not_run` 并跳过 subtitle 段。

## 结果

- worker_process_contract：**13 passed / 0 failed**
- 本轮仅测试新增；上一轮 release full：**475 passed / 0 failed / 2 ignored**
