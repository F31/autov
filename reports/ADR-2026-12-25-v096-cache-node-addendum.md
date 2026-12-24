# ADR-2026-12-25 V096 6.6 节点级（段级）缓存补充设计

状态：Proposed；本轮仅设计，不修改 Worker/执行器

## 背景

当前 already-implemented cache：

- PreviewFrame：按单帧编译 Plan 的 manifest 命中/写 segment_cache，返回原成功 job。
- Production：按整 plan canonical hash + provider/adapter/output/asset/font manifest 命中整片；写 ExecutionRecord hit/miss。
- `PlanEstimate.cache_candidates` 已填整 plan cache key。

这些是 **whole-plan** 复核；还不是任务 6.6 要求的“局部修改只复用独立段”。

## 节点级设计

1. `manifest_for_node(plan, node_id)`:
   - node parameters 的 canonical hash（RenderScene2D spec / MediaCompose spec / ...）
   - node output contract hash
   - node binding provider_id/version + provider_builds + adapter_hashes
   - node 声明输入：input_asset_hashes + fonts + referenced upstream node hashes
   - 不包含整 plan 的其他无关节点 hash
2. Worker `execute_node` 需要得到只读/事务性 `UnitOfWork`（或显式 `NodeCachePort`）；目前它没有 Repositories 参数。
3. `RenderScene2D` 的中间段结果需要落为可引用的 **NodeResultArtifact**（帧序列 manifest/段输出），否则命中后无法重建 rendered 状态。
4. 在 provider 调用前 lookup：命中→校验输出合同→将缓存节点输出交给下游→写 ExecutionRecord(actual_cache_hit=true)；miss→执行→成功后写节点结果与 cache。
5. 上游 hash 由已执行/已缓存上游 NodeResult 算出；未声明的观察读取（字体扫描、诊断等）只能进审计，不能进入 key。
6. 缺失必需依赖声明/无 upstream hash 时：bypass cache 并显式 `cache_undeclared` 诊断；不写 hit。
7. 失效：节点 key 变化；品牌/跨段 Cue/字体/Provider/许可变化通过相关声明 refs/spec hash 使受影响节点失效。

## 本轮未做

- 未改 Worker execute_node 签名/UoW；
- 未新增 NodeResult 段产物/持久化；
- 未实现 per-node key、lookup/write、复用 e2e；
- 未实现观察依赖审计/未声明依赖诊断。

需要评审此节点级边界后再开始实现。
