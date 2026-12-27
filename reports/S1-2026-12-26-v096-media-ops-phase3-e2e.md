# 6.3 MediaOp Worker 端到端测试（2026-12-27）

## 新增测试

`real_worker_executes_media_op_cut_with_file_handles`

流程：

1. 测试准备 6 帧 1280x720 fixture。
2. 启动真实 `autov-worker` 子进程（`CARGO_BIN_EXE_autov-worker`）。
3. 通过 `providers.media_compose.compose_frames` 生成 source MP4，
   证明 worker 的 Compose RPC 仍正常。
4. 读取 source bytes，构造带正确 content_hash/byte_len 的 FileSource。
5. 通过 `providers.media_ops.execute(MediaOpRequest::Cut{...})` 发起
   `ReencodeExact` 0..0.1s cut。
6. 验证：
   - 返回 MediaOpResult::Cut；
   - result.output_path 为请求的 staging 输出；
   - boundary.mode=ReencodeExact；
   - 输出文件存在；
   - worker media_probe 成功 probe 输出；
   - width=1280 height=720 has_video。

该测试覆盖：

- WorkerTask::MediaOp/WorkerResult::MediaOp JSON RPC；
- worker_proxy 对 FileSource 的 `input-media-N` handle 生成与 hash；
- worker binary resolve handle、验证 hash/byte_len、恢复 path；
- validate_worker_result 对 media op output target 的校验；
- `worker_providers` 中 media_ops Some 装配；
- Worker 真实 FFmpeg cut + 输出文件。

## 结果

- worker_process_contract：**13 passed / 0 failed**。
- 上一轮完整 release full：**473 passed / 0 failed / 2 ignored**
  （本轮仅新增测试，生产代码未改）。

## 尚未完成

- 仍缺 Worker 侧 MediaOp 其他操作（overlay/subtitle/concat/transition/decode）
  的端到端覆盖；现有 provider 测试覆盖核心行为。
- Compiler 尚未生成 MediaOp 节点。
- decode 目录输出 Job artifact/manifest 未定义。
