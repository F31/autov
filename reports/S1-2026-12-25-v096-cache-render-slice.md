# 6.6 render 最终路径缓存切片（2026-12-25，partial）

- `manifest_from_production_plan`：全 plan canonical_plan_hash 作为 spec，含全 fonts/input assets/provider builds/adapters/compiler/rule/capability snapshot hash/all output contracts。
- `StartProduction` handler：在 start_production 前查询 segment_cache；命中且原 job succeeded → 返回原 JobStarted(created=false)，写 ExecutionRecord actual_cache_hit=true。
- `GetJobResult` 成功 Production 的 RenderedVideo → 写 segment_cache（job_id/artifact/content_hash/plan_node_id）+ ExecutionRecord false。
- e2e：在 AUTOV_FFMPEG 存在时创建两个相同生产 plan，第一次新 job，第二次 StartProduction 命中原 job（created=false，同 job_id）；1 passed 11.47s（无 AUTOV_FFMPEG 时跳过 production block，preview e2e 仍通过）。
- **仍未完成**：正式跨段/字体/Provider/许可/跨段 Cue 失效传播；观察依赖 audit；未声明依赖标记；cache diag；render 段级复用未验证。6.6 不勾。