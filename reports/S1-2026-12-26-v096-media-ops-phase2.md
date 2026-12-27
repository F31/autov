# 6.3 `media.ops` 接入 Phase 2（2026-12-27，partial）

## 已完成

### 能力与计划合同

- `CapabilityId::MediaOps`，字符串 `media.ops`：
  - as_str / FromStr
  - capability_schema → `MediaOpRequest` JSON Schema
  - capability_disclosure purpose
  - capability_registry feature `media_ops`
  - provider_id → `autov-providers-ffmpeg`
  - 默认 capability snapshot 增加 MediaOps descriptor（supports_cancel=true）
- `NodeParameters::MediaOp { request: MediaOpRequest }`：
  - `parameters.capability()` → `CapabilityId::MediaOps`
- `MediaOpRequest` 新增 helper：
  - `input_sources()`（retention 收集输入 content hash）
  - `output_path()` / `set_output_path()`（Job 强制 staging 输出）

### Job 执行

`components/autov-core/src/job.rs` 新增 `NodeParameters::MediaOp` 分支：

- 必须为 final node。
- Decode（目录型 frame sequence）当前明确拒绝为 Job final artifact。
- 需要 `Providers.media_ops: Some(...)`，否则 UnsupportedCapability。
- 调用 provider 前强制把输出路径改为 attempt staging 的 `media-op.mp4`。
- 调用 `MediaOpsProvider::execute`。
- 验证返回输出文件存在，并位于 attempt staging 目录内。
- `blobs.put_file` 提交输出的 content hash/byte length。
- 按 node.output_contract 创建 Final artifact。

### Retention

`MediaOpRequest` 的 source/overlay/overlay image 等 FileSource content_hash
加入 plan input hash roots（覆盖 decode/cut/concat/transition/overlay/subtitle）。

## 已执行检查

- cargo check --locked --release --workspace --all-targets：通过
- autov-contracts 全部测试：通过（包含新增 capability schema 等）
- autov-core --lib：2 passed
- autov-app capability_registry_contract：2 passed
- autov-core compiler_contract：13 passed
- full release：尝试多次因环境 rustc OOM / LNK1104 文件占用未完成；
  没有出现新的断言失败（最后状态需后续干净环境复验）。

## 尚未完成（Phase 3）

- `WorkerTask::MediaOp` / `WorkerResult::MediaOp` 协议与 worker binary dispatch
- worker_proxy 的输入 handle/输出路径校验与 `WorkerMediaOpsProvider`
- app 的 `Providers.media_ops` 仍为 None（生产构造尚未装配）
- Compiler 计划生成尚未产出 MediaOp 节点
- Job 的 decode 目录输出 artifact/manifest 尚无契约
- 受控进度与真实 Worker 端到端测试仍待补
