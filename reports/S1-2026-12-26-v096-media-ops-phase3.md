# 6.3 `media.ops` 接入 Phase 3（2026-12-27，partial）

## 已完成

### Worker 协议

- `WorkerTask::MediaOp { request: MediaOpRequest }`
- `WorkerResult::MediaOp { result: MediaOpResult }`
- `MediaOpRequest` 新增：
  - `input_sources_mut()`（handle 重写）
  - `output_target()`（decode 为 output_dir，其余 output_path）
- `MediaOpResult::output_target()` 同样提供路径校验。

### worker_proxy

- `ExpectedWorkerResult::MediaOp(target)`。
- `task_with_input_handles`（MediaOp）：
  - subtitle font_path → `input-font` File handle（hash/byte_len）
  - 所有 input_sources_mut → `input-media-N` File handle
  - source path 改为 handle 后发送 worker。
- `expected_worker_result` 记录 MediaOp output target。
- `validate_worker_result` 校验 MediaOp result.output_target() 与请求一致。
- 新增 `WorkerMediaOpsProvider` 与 `media_op_with`：
  - `client.run(WorkerTask::MediaOp)`；
  - disk scope 使用 output target parent；
  - 返回 MediaOpResult，校验 output target。
- `worker_providers(client)` 现在：
  ```rust
  media_ops: Some(Arc::new(WorkerMediaOpsProvider { client }))
  ```

### worker binary

- resolve_worker_task 新增 MediaOp 分支：
  - validate output_target 绝对归一化路径；
  - subtitle font handle 解析回 font_path；
  - 每个 FileSource handle 解析并校验 content_hash/byte_len，
    校验失败报协议错误。
- execute 新增 MediaOp：
  - `FfmpegMediaProvider::from_env()`；
  - `provider.execute(&request, &CancelToken::new())`；
  - 返回 `WorkerResult::MediaOp` 或 Failed。

## 验证

- cargo check --locked --release --workspace --all-targets：通过
- worker_process_contract：**12 passed**
- release full workspace：**473 passed / 0 failed / 2 ignored**
- 现有 MediaProbe/Compose/Render Worker 回归保持。

## 尚未完成 / 下一阶段

- MediaOp 尚未有真实的 worker 端到端测试（worker_process 现有 12 项不含
  MediaOp，需补实际 child worker + FFmpeg MediaOp 样本）；
- Compiler 尚未生成 MediaOp 节点（计划目前需外部构造）；
- decode 目录输出尚未定义 Job artifact/manifest；
- 受控阶段进度/取消与 worker heartbeat 对 MediaOp 的专项验证仍待补；
- capability 快照已声明 MediaOps，但需确保计划资格与 Compiler 节点一致。
