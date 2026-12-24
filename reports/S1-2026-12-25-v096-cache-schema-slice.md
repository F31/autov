# 6.6 Schema v22 segment_cache 切片（2026-12-25，partial）

- `SCHEMA_VERSION` 21→22；`schema_baseline.sql` 新表 segment_cache（cache_key PK、dependency_json、artifact_id FK、content_hash、plan_node_id、created_at_ms）
- 自动迁移 v21→v22：`MIGRATION_V21_TO_V22_SQL` + schema_migrations 记录22（`storage/autov-infra/src/sqlite/mod.rs`）
- v15 offline migration 仍以当前 baseline 运行（测试通过）
- Schema 单测表数从39→40，并断言 segment_cache 存在
- 迁移测试：v21 最小 DB → open 后 version22、segment_cache 存在
- **仍未完成**：cache repository、Job/Worker lookup、命中写入、失效传播、观察依赖接入；6.6 不勾