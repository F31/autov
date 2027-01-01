# 13.3 共享前置 Preparation Plan 经真实 Worker/FFmpeg 执行（partial）

> 状态说明（2027-01-01）：本文件是 13.3 子审计的历史记录；文中“尚未完成/不勾选”描述当时状态。最终 Base 验收与架构取舍见 [13.3 最终验收汇总](S1-2027-01-01-v096-prerequisite-13.3-final-acceptance.md)。
## 新增真实验证

在 `apps/autov-app/tests/recipe_real_e2e.rs` 新增
`shared_prerequisite_preparation_plan_runs_through_real_worker_and_ffmpeg`：

1. 真实 `WorkerProcessClient::from_env()`、`worker_providers`、
   `HostService::new_with_worker_heartbeats`；
2. 使用真实视频样例 `examples/golden-b/lesson.mp4` 作为 MediaProbe 输入
   （路径、ContentHash、byte_len 均来自真实文件）；
3. 注册审核 Recipe：
   - 两条 optional branch：`existing-narration` / `note`；
   - 两条分支声明同一个纯计算 MediaProbe 前置：
     - LocalCompute、相同参数/输入哈希/FFmpeg 默认 ProviderBuild/输出合同；
   - 使用当前默认 FFmpeg provider id/version/build_hash；
4. 通过 `upgrade_pack_document(kind=Recipe)` 将 Recipe 固定到新 Revision；
5. `CompileRevisionPrerequisites`：
   - 结果为 1 个共享节点；
   - required_by=[existing-narration, note]；
6. `CreateRevisionPrerequisitePlan`：
   - Preparation Plan graph 仅含 1 个节点；
   - node_id 与共享节点一致；
7. `StartPreparation` 启动真实 Preparation Job；
8. 轮询至 `JobState::Succeeded`；
9. `GetJobResult`：
   - 返回真实 `ArtifactKind::MediaProbe` 工件；
   - byte_len > 0 且 artifact 文件真实存在；
   - 读取工件 JSON，断言 `has_video == true`；
10. 用同一 idempotency key 再次 `StartPreparation`：
    - 返回同一 job_id（不重复执行）。

## 实测

- 环境：Windows x64；真实 FFmpeg / FFprobe 8.1.3；
  真实 `autov-worker`；
- `cargo test --locked --release -p autov-app --test recipe_real_e2e shared_prerequisite_preparation_plan_runs_through_real_worker_and_ffmpeg -- --nocapture`：
  **1 passed**（1.59s）；
- workspace `cargo check --locked --release --workspace --all-targets`：通过。
- 未新增表、依赖、权限或 MCP/CLI 工具。

## 尚未完成（13.3 不勾选）

- 两条分支尚未在同一 Plan/Job 中真实消费该共享输出
  （当前为共享前置单节点 Preparation Plan，分支引用由
  compiled required_by 记录）；
- 尚未验证共享前后 Plan hash 一致（当前验证为
  Creation/重放确定性：同 plan_id / canonical_plan_hash / contract）；
- 跨 Plan 的 Content/既有缓存复用未验收；
- 非 MediaProbe / 不可执行共享节点的结构化拒绝测试未补；
- V09-T07/T09 与 M1 完整证据未补。
