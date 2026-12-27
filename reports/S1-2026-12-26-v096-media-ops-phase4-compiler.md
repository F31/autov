# 6.3 `media.ops` Phase 4 Compiler 计划生成（2026-12-27）

## 已完成

### 计划枚举与校验

- `PlanPurpose::MediaOp`
- `OperationKind::MediaOp`
- PlanContract.validate purpose/body 组合支持：
  ```text
  MediaOp purpose 必须搭配 MediaOp operation_kind
  ```

### compile_media_op

新增：

```rust
pub fn compile_media_op(
    workspace_id: &WorkspaceId,
    request: &MediaOpRequest,
) -> CoreResult<PlanContract>
```

生成一个 Workspace scoped Operation plan：

- node_id = `media-op-1`
- capability = `CapabilityId::MediaOps`
- parameters = `NodeParameters::MediaOp { request }`
- output_contract:
  - media_type `video/mp4`
  - artifact_kind `RenderedVideo`
- provider binding:
  - provider_id `autov-providers-ffmpeg`
  - default provider builds
- input refs / input_asset_hashes:
  - 遍历 `request.input_sources()`
  - `InputRef::File(source)` + `input-N` hash
- relevant_capability_snapshot_hash = capability_snapshot
- effects = LocalCompute
- resource_limits = 1CPU/1024MB/4096MB/1 worker
- Decode 请求（output_path=None）明确 UnsupportedOperation：
  decode frame directory 仍不是 final artifact 契约。
- 最后调用 `contract.validate()`。

## 验证

- `cargo check --locked --release --workspace --all-targets`：通过
- 新 compiler 测试：
  - compile_media_op(Cut ReencodeExact)
  - purpose MediaOp / body Operation MediaOp
  - 单 node capability MediaOps / NodeParameters::MediaOp
  - provider binding FFmpeg
  - input hash 保留
  - Decode → UnsupportedOperation
- release full workspace：**474 passed / 0 failed / 2 ignored**

## 尚未完成

- Production compiler 仍未自动将 timeline/媒体操作编译成多条 MediaOp graph；
- Plan Observation / API 是否存在 purpose 限定的 UI/授权分支需专门核对；
- decode 目录输出 artifact/manifest 未定义；
- MediaOp 真实 child worker 对 overlay/subtitle/concat/transition 等 E2E 仍待补。
