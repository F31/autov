# 6.3 MediaOp Worker 六类操作 E2E（2026-12-27）

在 `real_worker_executes_media_op_cut_with_file_handles` 中，对同一真实
child worker 继续追加：

- Concat：
  - sources = 同一 1280x720 6帧 source 两段
  - preserve_audio=false
  - 验证 output_path / input_count=2 / 文件存在
- Transition：
  - first/second = 同一 source
  - kind Dissolve
  - duration=0.1s
  - preserve_audio=false
  - 验证 output_path / kind / 文件存在
- Decode：
  - source = 同一 source
  - output_dir = staging/decoded
  - fps=30
  - 验证 output_dir / frame_count=6 / frame_000000.png 存在

加上此前的 Cut / Subtitle / Overlay，六类 MediaOp 均已有真实 child worker
+ FFmpeg 端到端路径：

- FileSource handles（source/overlay/多个 concat sources）
- subtitle font handle
- output target 校验
- WorkerTask/WorkerResult MediaOp JSON RPC
- MediaOp 聚合 provider dispatch

## 结果

- 目标真实 worker MediaOp 测试：passed
- 上一轮 worker_process_contract 完整：13 passed
- 上一轮 release full：475 passed / 0 failed / 2 ignored
- 本轮仅测试新增。
