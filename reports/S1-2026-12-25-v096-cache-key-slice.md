# 6.6 缓存 key 合同切片（2026-12-25，partial）

- 在 `contracts/autov-contracts/src/plan.rs` 为既有的 `DependencyManifest` 增加 `cache_key() -> CoreResult<String>`
- key 使用 canonical_hash；对 refs（kind,id,content_hash）与 upstream_hashes 排序规范化
- key 只来自声明依赖：schema_version/plan_node_id/refs/spec_hash/provider_fingerprint/output_contract_hash/upstream_hashes
- 单测：重排 refs/upstream 同 key；ref 内容、spec_hash、provider fingerprint、output_contract_hash、upstream hash 变化均产生不同 key
- 定向测试：`cargo test --locked -p autov-contracts --test plan_contract dependency_manifest_cache_key` → 1 passed
- **未实现**：段级缓存存储/命中记录、预览和最终执行使用 cache key、依赖收集/观察依赖、权限/合同/许可变化触发失效传播
- **6.6 仍未勾选**