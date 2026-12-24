# V0.9.6 真实预览帧合同（方案 A 最小切片）实现报告

日期：2026-12-24
范围：Host API 协议 21 / `PreviewFrame` 合同 / 单帧预览编译与 Preview Operation Plan / CLI `preview frame` / 自动化测试
依据：用户指令「按建议顺序和方案继续推进下一步开发任务」；方案来源 [预览帧合同提案报告](S1-2026-12-24-v096-preview-frame-contract-proposal.md)（推荐方案 A：预览 Job + 单帧 RenderSpec → content-addressed 派生 Blob）。

## 1. 结论

完成方案 A 的**最小切片**：新增 `PreviewFrame` Host 请求，用与生产相同的渲染基础编译**单帧** `RenderSpec`，生成 `PlanPurpose::Preview` + `OperationKind::Preview` 的 1 节点 Operation Plan，复用既有 Job 生命周期（queued/running/verifying/succeeded、attempt lease、staging、blob 写入）产出 1 个 content-addressed PNG 派生 Artifact。

- 预览**不**创建 Revision、**不**修改 head 或任何项目事实、**不**产生 AcceptanceReport、**不**进入交付产物。
- `ArtifactKind::PreviewFrame` 不在 GC 保留根（representation kind 未列为保留根），GC preview 中表现为 `candidate_artifacts`。
- 幂等：`request_key` 经 `plan_id_for_hash` / `job_id_for` 去重，同键复发返回 `created=false` 与相同 plan/job id。
- 越界帧（`frame_index >= primary timeline frame_count`）返回 `ErrorCode::InvalidInput`，错误信息含 `outside ... primary timeline`。

未完成后端以外部分：前端工作台消费该合同（stage canvas 真实预览帧与缩略图）、缩放/分辨率参数、自动触发、缓存失效策略、字体注册表；R4-UI-34 真帧接入仍待 UI 侧实现。

## 2. 变更清单

### 2.1 合同与协议（`contracts/autov-contracts`）

- `src/api.rs`
  - `HOST_PROTOCOL_VERSION: 20 → 21`。
  - 新增 `PreviewFrameRequest { project_id, revision_id, frame_index: u64, fps: Fps, fonts: Vec<FontResource>, actor_id, request_key }`（`deny_unknown_fields`；`validate()` 校验非空 actor 与幂等键格式）。
  - 新增 `PreviewFrameStarted { plan_id, frame_index, job, created }`。
  - `HostRequest::PreviewFrame(PreviewFrameRequest)`、`HostResponse::PreviewFrameStarted(PreviewFrameStarted)`。
- `src/content.rs`
  - `ArtifactKind` 新增 `PreviewFrame`，语义：presentation-only derivative；never delivery artifact / production input；除非显式保留否则不进入 retention roots。
- `tests/host_api_contract.rs`
  - 新增 `preview_frame_request_round_trips_and_validates_inputs`：序列化往返、空 actor 与非法 key 返回 `ErrorCode::ValidationFailed`。

### 2.2 编译（`components/autov-core/src/compiler.rs`）

- 抽取公共 `RenderBasis` 与 `compile_render_basis(...)`：项目/Revision 归属校验、fonts 校验、`expand_composition`、`resolve_primary_timeline`、`frame_range`、画布宽高。生产编译与预览编译共享同一渲染基础，语义一致。
- 新增 `compile_preview_frame_with_packs(project, revision, input, component_packs, datasets, frame_index) -> CoreResult<PlanContract>`：
  - `frame_range = { first_frame: frame_index, end_frame_exclusive: frame_index + 1, frame_count: 1 }`。
  - 越界返回 `CoreError::invalid_input(...).with_stage("compiler.preview")`。
  - 单节点图 `np1-preview-frame`；`OutputContract { media_type: "image/png", artifact_kind: PreviewFrame, width, height, fps, frame_count: Some(1) }`。
  - `PlanPurpose::Preview` + `PlanBody::Operation(OperationSpec { operation_kind: Preview, input_refs: fonts→InputRef::Font, ... })`；`PlanScope::Project`；资源限制 cpu 1 / mem 2048 / disk 1024 / workers 1；effects `[LocalCompute, LocalFileWrite]`。
  - 字体缺失错误文案由 `production requires at least one registered font resource` 调整为 `render plans require at least one registered font resource`（已确认无测试断言旧文案）。
- `tests/compiler_contract.rs`
  - 新增 `preview_frame_compilation_reuses_production_render_basis_for_one_frame`：验证 Preview purpose/OperationKind/output_contract、与生产编译的 composition/timeline/fonts/width/height 完全一致、`frame_range == {7,8,1}`、越界帧返回 `ErrorCode::InvalidInput`。

### 2.3 计划与 Job 执行（`components/autov-core/src/plan.rs`、`job.rs`）

- `plan.rs`：新增 `create_preview_frame_plan(uow, blobs, project_id, revision_id, input, frame_index)`，流程：get_project + `ensure_project_writable` → get_revision + 归属校验 → `component_packs::manifests_for_composition` → `resolve_dataset_snapshots` → `compile_preview_frame_with_packs` → `validate_production_asset_representations`（复用于工程内 `RenderSpec.composition`）→ `create_plan`。
- `job.rs`：
  - `NodeTask` 增加 `purpose: PlanPurpose`。
  - `execute_node` 的 `RenderScene2D` 分支：`preview_final = task.purpose == PlanPurpose::Preview`；非 preview 仍拒绝 final render node（行为不变）；preview 要求 `is_final && frame_count == 1`，否则 `UnsupportedOperation`（`a preview plan must be a single final render node for exactly one frame`）。
  - 渲染后 preview 走 `single_rendered_frame_path(&frames, first_frame)`（解析 `frame_%06d.png`）→ `blobs.put_file` → 产出 `Artifact { artifact_id: artifact_id_for(job, node, attempt, "frame"), kind: node.output_contract.artifact_kind, ... }` 并返回 `NodeExecution::Final`。

### 2.4 Host 分发与 CLI（`apps/autov-app`）

- `src/service.rs`：`HostRequest::PreviewFrame(request)` → `request.validate()?` → `create_preview_frame_plan` → 事务外 `plan::start_job(uow, plan_id, actor_id, request_key, &[], now_ms)` → `dispatch_pending_events(16)?` → 返回 `PreviewFrameStarted`。
- `src/bin/autov.rs`：新增 `preview frame --project <id> --revision <revision-id> --frame <index> [--fps <fps>] --font <family>=<path> [--font ...] [--actor <actor>] [--key <key>] [--no-wait]`；`--fps` 缺省 30/1，`--actor` 缺省 `DEFAULT_ACTOR`，`--key` 缺省 `cli-preview:{revision}:{frame_index}`；`--no-wait` 直接打印 `PreviewFrameStarted`，否则 `finish_job` 等待完成。帮助文本同步更新。

### 2.5 其他

- `components/autov-core/src/commands.rs`：`AddTrack` 中原有的 `&a == &b` 引用比较触发新版 clippy `op_ref`（`-D warnings` 门禁阻断），改为值比较 `composition.primary_scene_track.id == track.id`（行为等价，属既有代码 lint 修复，非本次功能改动）。

## 3. 测试与检查

| 检查 | 命令 | 结果 |
| --- | --- | --- |
| 合同测试 | `cargo test --locked -p autov-contracts --test host_api_contract` | 13 passed / 0 failed |
| 编译合同测试 | `cargo test --locked -p autov-core --test compiler_contract` | 9 passed / 0 failed |
| 预览 E2E | `cargo test --locked -p autov-app --test preview_frame_e2e` | 1 passed / 0 failed（约 4.4s） |
| 全工作区 Rust | `cargo test --locked --workspace -j 2 --no-fail-fast`（设 `AUTOV_FONT_PATH`、`AUTOV_FFMPEG`、`AUTOV_FFPROBE`） | **393 passed / 1 failed / 2 ignored** |
| Clippy | `cargo clippy --locked --workspace --all-targets -- -D warnings` | 通过，无警告 |
| 格式 | `cargo fmt --all -- --check` | 通过 |
| 前端 Node | `node --test tests/*.test.mjs`（apps/workbench） | 249 passed / 0 failed |
| OpenSpec | `npx -y @fission-ai/openspec@2.4.1 validate --all --strict` | 8 passed / 0 failed |

新增 E2E（`apps/autov-app/tests/preview_frame_e2e.rs`，测试名 `preview_frame_renders_one_png_without_touching_project_facts`）使用真实 `autov-core-host` 进程与 worker（`AUTOV_WORKER=autov-worker`，字体缺省 `C:/Windows/Fonts/NotoSansSC-VF.ttf`，不可用时按 `not_run` 跳过）：

1. 创建项目并应用 `examples/m0-demo-commands.json`；请求 frame 45 @30fps。
2. 断言 `created=true`、Job `Succeeded`/`Operation`/1 节点、Plan 为 `purpose=Preview` + `OperationKind::Preview`、结果仅 1 个 `ArtifactKind::PreviewFrame` PNG（校验 PNG 魔数、640×360 IHDR 尺寸字节）。
3. 断言 project JSON 前后完全一致、无 AcceptanceReport、jobs 列表仅 1 条 Operation。
4. GC preview 中 preview hash 不在 `root_hashes` 且在 `candidate_artifacts`。
5. 同 key 复发断言 `created=false` 且 plan/job id 相同。
6. frame 90 @30fps 越界断言返回 `ErrorCode::InvalidInput` 且 message 含 `outside`。

### 3.1 失败项说明（既有环境问题，与本次改动无关）

全量测试唯一失败为 `autov-kernel` `host_transport::pipe_security_descriptor_is_owner_only`：

```
pipe DACL grants access to a non-owner SID:
O:S-1-5-21-...-1001D:P(A;;FA;;;S-1-5-21-...-1001)(A;;FA;;;S-1-5-1000-2002940792-1769172844-1)
```

- `kernel/autov-kernel` 本次未改动；单独重跑稳定复现，沙箱外重跑结果相同。
- 实现写入的是 `O:<user>SID D:P(A;;FA;;;<user>SID)`；实际读回的 DACL 额外包含当前机器环境附加的 `S-1-5-1000-...` ACE，测试断言因此失败。属本机环境/系统状态导致，不是本次引入的回归，也未采用跳过或伪造方式处理。

### 3.2 构建环境备注（不写入仓库）

- 本机 `skia-bindings v0.159.0` 预编译归档原下载因 TLS/LLVM 缺失失败后，使用已有缓存产物打包为本地归档并通过 `SKIA_BINARIES_URL='http://127.0.0.1:8765/0.159.0/skia-binaries-{key}.tar.gz'` 环境变量供 Cargo 构建（临时本地 http 服务已停止）。该措施仅为本机环境变量，未修改任何仓库文件。
- 一次 `cargo test --workspace` 链接出现 `LNK1104`，按既有排查结论（无 incremental lock 报错，属外部瞬时锁）以 `-j 2` 重试成功，未执行 `cargo clean`。

## 4. 边界与未完成项

- 仅实现单帧预览合同与后端/CLI 路径；**前端消费未接入**：`stage-canvas.mjs` 仍为近似预览，未改为请求/展示真实预览帧；缩略图生成未接入。
- 未新增缩放/分辨率参数、输出格式参数（当前固定 1x PNG）；未做预览缓存失效/淘汰策略；未引入通用字体注册表（请求内直接携带 `FontResource`）。
- 预览 Job 目前作为普通 Operation Job 出现在 jobs 列表；是否隐藏或独立分组留待 UI/ADR 决定。
- T04 仍待用户在交互式终端完成同名异内容第二次 `CONFIRM`；T06 仍缺真实本地模型/推理服务，本机无法由 Agent 补齐。
- 15.1 剩余（真实 analysis 聚合、完整权限投影）、14.6 剩余（公开 MCP 私有对象隔离——当前无公开 MCP 工具面；Tauri 完整映射）本轮未动。
- 未执行任何提交/推送（用户未下达提交指令）；工作区保持可审阅的未提交改动。

## 5. 下一步建议

1. 前端工作台接入 `preview frame`：在场景/时间轴变更后按需请求当前帧（防抖 + `request_key` 幂等），stage canvas 显示真实 PNG，并明确标示加载中/失败/降级为近似预览；随后补 R4-UI-34 真帧验收证据。
2. 视产品需要决定预览分辨率/缩放参数与缓存淘汰策略（需先补 ADR 或规格条目）。
3. 继续推进 T04（用户交互 `CONFIRM` 与清缓存/完整交付保留根复验）与 T06（具备本地模型后补真实推理质量/延迟/超时证据）。
4. 继续第 6/8/9/10 章与 S0/S0.5 注入测试等建议顺序中的后续项。

## 2026-12-24 后续：桌面 previewFonts 接线（审查 P1 修复）

- 后续修复见 [previewFonts desktop wiring](S1-2026-12-24-v096-preview-fonts-desktop-wiring.md)：`workbench_context.fonts` 提供 4 个系统字体 FontResource，bootstrap 已传 `previewFonts`。
- 全量重建 host/CLI/desktop（协议21）后真机验证：placement 内“新文本”场景从 loading 进入 `data-preview-source=frame`，`img.stage-frame` 1280×720；head 25/agg25 未变。
- 此报告开头“前端消费未接入/未提交”为当时阶段状态，已由后续提交更新。
