# 6.6 SegmentCache repository 切片（2026-12-25，partial）

- `autov-contracts::ports` 新增 `StoredSegmentCacheEntry`（cache_key, dependency_json, artifact_id, content_hash, plan_node_id, created_at_ms）与 `SegmentCacheRepository` get/insert/delete trait；`Repositories` 增加 `segment_cache()` 访问器。
- `SqliteRepositories` 实现 get/insert OR REPLACE/delete，row 转强类型；Schema v22 segment_cache 表通过 FK 引用 content_artifacts。
- SQLite 测试 `segment_cache_repository_round_trips_and_deletes`：插入真实 sample artifact + cache 读写/删除/再次 get None/delete false → 1 passed。
- workspace `cargo check --locked` 串行通过（LLVM_HOME/CURL_HOME）。
- **仍未做**：Job/Worker/PreviewFrame lookup、cache hit 跳过 Provider、ExecutionRecord.actual_cache_hit 写入、失效传播、观察依赖、cache diagnostics。6.6 不勾。