# 6.3 `media.ops` 接入 Phase 1（2026-12-26，partial）

## 范围

用户已批准采用 media.ops capability + MediaOp node/worker/protocol 的
核心架构接入。本切片先完成聚合合同与 Providers 槽位。

## 已完成

- 新增 `contracts/autov-contracts/src/media_ops.rs`：
  - `MediaOpRequest`（tag=operation）：
    Decode / Cut / Concat / Transition / Overlay / Subtitle 六种
  - `MediaOpResult` 对应六种结果
  - serde/schemars。
- 新增 `MediaOpsProvider` trait：
  ```rust
  fn execute(&self, request: &MediaOpRequest, cancel: &CancelToken)
      -> CoreResult<MediaOpResult>;
  ```
- `FfmpegMediaProvider` 实现 `MediaOpsProvider::execute`：
  - 分发到现有 decode_frames / cut_video / concat_videos /
    transition_videos / overlay_image / render_subtitles。
- `Providers` 新增可选槽：
  ```rust
  pub media_ops: Option<Arc<dyn MediaOpsProvider>>;
  ```
  - 14 个 app 测试文件 + worker_proxy + lease_recovery 的 Providers
    literal 全部补 `media_ops: None`（当前尚未接 Worker RPC）。
- `decode` 往返测试改为通过 `MediaOpRequest::Decode` +
  `MediaOpsProvider::execute`，验证聚合结果路径。

## 验证

- cargo check --locked --release --workspace --all-targets：通过
- 聚合 decode 真实测试：通过
- release full workspace：**473 passed / 0 failed / 2 ignored**
  - 期间 LNK1104 与 0xc000012d 内存异常，重试通过；lease_recovery
    单独重跑通过。

## 尚未完成

- 尚未加 `CapabilityId::MediaOps` 与 `NodeParameters::MediaOp`
  及计划校验；
- 尚未加 WorkerTask/WorkerResult 的 MediaOp RPC 与 worker binary 分发；
- 尚未在 Job 节点执行 `Providers.media_ops` 并把输出提交 artifact；
- 尚未加入 Compiler 计划生成；
- media_ops 在 Providers 当前均为 None（除调用方可自行装配）。
