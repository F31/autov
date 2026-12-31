# 13.3 缓存/执行状态冷热不改共享前置 Plan hash（partial）

## 新增验证

扩展真实测试
`shared_prerequisite_preparation_plan_runs_through_real_worker_and_ffmpeg`：

1. 初次编译并创建真实 Preparation Plan：
   - 固定 Recipe pin → 共享节点 → Preparation Plan；
   - 记录 plan_id / canonical_plan_hash / contract；
2. StartPreparation 并等待真实 Job 完成：
   - 真实 Worker + FFmpeg/FFprobe；
   - 产出真实 MediaProbe 工件，读取 JSON 验证 has_video=true；
3. Job 完成、工件已存在（暖状态）后，再次调用
   `CreateRevisionPrerequisitePlan`，请求完全相同：
   - 断言 plan_id 相同；
   - 断言 canonical_plan_hash 相同；
   - 断言 contract 完全相同；
   - 证明 Job 执行/工件存在等“暖状态”不改变不可变 Plan 身份。

## 实测

- `cargo test --locked --release -p autov-app --test recipe_real_e2e shared_prerequisite_preparation_plan_runs_through_real_worker_and_ffmpeg -- --nocapture`：
  **1 passed**（0.51s）；
- workspace `cargo check --locked --release --workspace --all-targets`：通过。
- 未新增表、依赖、权限、Host API 或 MCP/CLI 工具。

## 尚未完成（13.3 不勾选）

- 两条分支在同一 Plan/Job 中真实消费共享输出；
- 跨 Plan 的 Content/既有缓存复用（本测试只验证同一 Plan 的
  冷/暖重复编译身份稳定）；
- 共享前后 Plan hash 的对照（当前 Plan 仅包含共享前置单节点）；
- V09-T07/T09 与 M1 完整证据。
