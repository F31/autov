# 6.6 PreviewFrame cache lookup/write 切片（2026-12-25，partial）

- `autov_core::segment_cache::manifest_from_plan`：从编译后的 Plan 只读派生 declared-dependency manifest（RenderScene2D 节点、fonts、input_asset_hashes、provider builds/adapters、spec/output contract、capability-provider 字段）；不含观察依赖。
- PreviewFrame handler：创建 plan 后按 manifest.cache_key 查 segment_cache；命中且原 job state=succeeded 时返回原 `PreviewFrameStarted { created:false, plan_id/job 原值 }`，不 start 新 job。
- `HostService::job_result`：对 succeeded preview 的 PreviewFrame artifact + plan manifest 写 StoredSegmentCacheEntry（含 job_id/artifact/content_hash/plan_node_id）。
- e2e：首次 preview → wait → GetJobResult → 再次 PreviewFrame（不同 request_key、相同依赖）→ created=false、同 plan_id/job、job list 仍1。`preview_frame_e2e` 1 passed（5.82s）。
- **仍缺**：`ExecutionRecord.actual_cache_hit` 未写；miss 的显式未命中记录；失效传播/观察依赖/cache diagnostics；`render` 最终路径尚未接。6.6 不勾。