# 6.6 ExecutionRecord 存储切片（2026-12-25，partial）

- Schema v22 新增 job_execution_records 表（ExecutionRecord 全字段；PK job_id,node_id,attempt_no,lease_epoch,actual_cache_hit；实际 cache hit/miss 可各一条）
- ports 新增 ExecutionRecordRepository::insert_execution_record / list_execution_records，Repositories::execution_records() 访问器；SqliteRepositories 实现 JSON 数组/optional duration 持久化
- 测试 execution_record_repository_round_trips_miss_and_hit 通过：false/true 两种记录、重复 insert 幂等仍2条
- baseline 表数40→41、迁移同步；schema 与 v21 migration 测试通过
- **仍未写**：cache hit 时写 actual_cache_hit=true、正常 PreviewFrame 成功写 false；未接 render 最终缓存。6.6 不勾。