# 13.3 共享前置：独立执行输出一致与冷热 Plan hash 稳定（partial）

> 状态说明（2027-01-01）：本文件是 13.3 子审计的历史记录；文中“尚未完成/不勾选”描述当时状态。最终 Base 验收与架构取舍见 [13.3 最终验收汇总](S1-2027-01-01-v096-prerequisite-13.3-final-acceptance.md)。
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
4. 以新的幂等键对同一 Preparation Plan 启动第二个独立 Job：
   - 断言 job_id 与第一个不同；
   - 等待真实 Worker/FFmpeg 执行成功；
   - 读取第二个 MediaProbe 工件 JSON，断言与第一次真实执行结果完全相等；
   - 证明同一共享纯前置在不同真实执行中输出一致，且不依赖 Plan 冷热状态。

## 实测

- `cargo test --locked --release -p autov-app --test recipe_real_e2e shared_prerequisite_preparation_plan_runs_through_real_worker_and_ffmpeg -- --nocapture`：
  **1 passed**（3.91s）；
- `cargo test --locked --release -p autov-app --test recipe_real_e2e`：
  **5 passed**（12.71s，含真实 Agent/Worker/Skia/FFmpeg 成片与共享前置用例）；
- workspace `cargo check --locked --release --workspace --all-targets`：通过（0.88s）；
- OpenSpec strict：8 passed；依赖/约束门禁通过；
- 安全扫描：1364 text files / 179 production Rust files verified，exit 0；
- 未新增表、依赖、权限、Host API 或 MCP/CLI 工具。

## 尚未完成（13.3 不勾选）

- 本报告只验证同一共享节点被独立执行两次时输出相等；尚未让两条分支
  在同一 Plan/Job 中真实消费共享输出；
- 跨 Plan 的 Content/既有缓存复用（本测试只验证同一 Plan 的
  冷/暖重复编译身份稳定）；
- 共享前后 Plan hash 的对照（当前 Plan 仅包含共享前置单节点）；
- V09-T07/T09 与 M1 完整证据。
