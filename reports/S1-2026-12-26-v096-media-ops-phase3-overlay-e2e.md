# 6.3 MediaOp Worker Overlay E2E（2026-12-27）

## 新增覆盖

扩展现有真实 child worker MediaOp 测试：

`real_worker_executes_media_op_cut_with_file_handles`

在 Cut/Subtitle 后继续用同一 worker providers 发起：

```rust
MediaOpRequest::Overlay {
    source: composed 1280x720 source,
    overlay: tests/fixtures/frame_720p.png,
    overlay_width_px: 160,
    x_px: 0, y_px: 0,
    preserve_audio: false,
}
```

验证：

- MediaOpResult::Overlay；
- result.output_path 为请求 staging 路径；
- overlay_width_px=160；
- overlaid.mp4 文件存在。

覆盖：

- worker_proxy 为 source + overlay 两个 FileSource 生成 `input-media-0/1` handles；
- worker binary handle resolve/hash/byte_len 检查；
- 多输入 worker MediaOp RPC；
- FFmpeg overlay 后端。

## 结果

- 目标真实 worker MediaOp 测试：passed
- worker_process_contract 上一轮完整：13 passed
- 本轮仅测试新增；上一轮 release full：**475 passed / 0 failed / 2 ignored**
