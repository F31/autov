# 6.6 PreviewFrame cache 审计记录接线（2026-12-25，partial）

- HostService::job_result 对成功的 preview：写 segment_cache + 写 ExecutionRecord(actual_cache_hit=false)（attempt/lease 取 latest succeeded attempt，provider 从 plan node_bindings，route=local，input refs+output hash）
- PreviewFrame cache hit：加载原 succeeded job 后写 ExecutionRecord(actual_cache_hit=true)（route=cache，duration=0ms），再返回 PreviewFrameStarted(created=false)
- helper record_preview_cache_audit：缺 succeeded attempt 时 no-op；失败/取消不写。
- e2e 现在打开 `.autov/autov.db` 并断言同 preview job 有 actual_cache_hit=false 1条、true 1条且 job_id 一致；`preview_frame_e2e` 1 passed（6.12s）
- **仍未完成**：render 最终路径缓存、跨段/字体/Provider/许可失效传播、观察依赖 audit、未声明依赖标记、cache diagnostics。6.6 不勾。