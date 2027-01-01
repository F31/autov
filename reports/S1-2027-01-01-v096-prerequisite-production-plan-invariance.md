# 13.3 补充证据：共享前置执行/暖缓存不改变 Production Plan；分支消费缺口保持未完成

> 状态说明（2027-01-01）：本文件是 13.3 子审计的历史记录；文中“尚未完成/不勾选”描述当时状态。最终 Base 验收与架构取舍见 [13.3 最终验收汇总](S1-2027-01-01-v096-prerequisite-13.3-final-acceptance.md)。
- 日期：2027-01-01
- 状态：13.3 仍未勾选。
- 本轮目标：补上“共享前后 Production Plan hash 一致”这一可验证缺口，避免把冷/热缓存只验证到 Preparation Plan 的问题留作隐性假设。

## 新增断言

扩展真实 E2E
`shared_prerequisite_preparation_plan_runs_through_real_worker_and_ffmpeg`
（`apps/autov-app/tests/recipe_real_e2e.rs`）：

1. 在创建项目后、固定 Recipe 前，用真实 `ApplyCommands` 添加一个 1 秒场景并设为顺序主放置；
2. 将含两个 Recipe 分支（`existing-narration` / `note`）共享 MediaProbe 前置的 Recipe 固定到该 Revision；
3. 在同一固定 Revision 上先编译一次 Production Plan；
4. 执行共享前置的 Preparation Plan/真实 Worker/FFmpeg MediaProbe Job，并再次以新幂等键执行一次独立 Job，核对两次 probe JSON 完全一致；
5. 以相同请求再次编译 Preparation Plan，核对 `plan_id`、`canonical_plan_hash`、合同不变；
6. 以相同 Revision 再次编译 Production Plan，核对 `plan_id`、`canonical_plan_hash` 与完整合同与前置执行前完全一致。

该断言的边界是：

- 证明共享前置的执行、暖缓存与幂等重放不会修改固定 Revision 的 Production Plan；
- 不把共享前置注入 Production Render 图；当前 Plan 图的类型化边仍只有
  `RenderScene2D frames → MediaCompose frames`。

## 实测

- `cargo test --locked --release -p autov-core --test prerequisite_sharing_contract`：
  **4 passed / 0 failed**（共享纯计算节点、hash 稳定、副作用/未知实现不合并、
  能力/参数不一致拒绝、Recipe 分支引用投影）；
- `cargo test --locked --release -p autov-app --test component_pack_contract prerequisite`：
  **2 passed / 0 failed**（固定 Recipe pin 读出共享前置、不可执行 Provider/节点拒绝）；
- `cargo test --locked --release -p autov-app --test recipe_real_e2e -- --test-threads=1`：
  **5 passed / 0 failed / 34.02s**（含真实 Worker/Skia/FFmpeg 的 recipe 成片与共享
  前置 Preparation Job）；
- 新增 Production Plan hash 断言随真实测试通过；未修改生产代码、表、依赖、Host
  API 或 MCP 工具。

## 仍然未完成（13.3 不勾选）

- **同一 Plan/Job 的两分支消费者尚未存在**：当前 `create_revision_prerequisite_plan`
  生成的是只有单个共享前置节点的 Preparation Plan；两个分支只通过
  `CompiledRecipePrerequisiteNode.required_by` 记录依赖来源，没有可执行的
  分支消费者节点消费其固定输出。
- 当前 Plan 的图合同只接受 `RenderScene2D frames → MediaCompose frames`，
  MediaProbe 没有分支输入端口；若强行把前置塞入 Production 图或伪造
  consumer 节点，会改变核心 Plan 合同并制造不真实的数据流。
- 跨 Plan 的 Content/既有缓存复用尚未作为单独验收；当前仅证明同一固定
  Revision 冷/热重编译 hash 稳定，不宣称已有跨 Plan 缓存复用。
- V09-T07/T09 的完整证据与真实 M1/LLM 运行证据仍受 10.1/10.3 的 Agent
  Runtime 缺口影响；现有 Recipe/真实成片 E2E 只能保留为当前证据，不能替代。

因此，13.3 继续保留未勾选。后续若要让两个分支真正消费共享输出，需要先由
所有者批准并为 Plan 增加受控的共享前置消费者/输入端口合同，或明确在 M1/Compiler
中以 Preparation 工件引用实现，而不是仅用测试把现有独立 Preparation Plan 勾成完成。
