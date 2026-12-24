# 6.6 cache_candidates 诊断切片（2026-12-25，partial）

- `plan_observation::refresh_plan_estimate`：按 purpose 生成 manifest（Preview=manifest_from_plan, Production=full）并填 `PlanEstimate.cache_candidates` 为真实 cache_key 的 ContentHash；其它 purpose 保持空。
- 仅观测记录，不改 PlanContract/PlanHash；refresh 前后 hash 不变。
- 测试：estimates_refresh_without_changing_plan_hash → 1 passed，candidates 非空且两次估计一致。
- **仍未完成**：观察依赖审计、完整 token/逐段失效、未声明依赖标记、Worker 段级缓存。6.6 不勾。