# 6.6 观察依赖审计与未声明标记（2026-12-25）

- `segment_cache::scoped_render_composition` 提取，`segment_spec_hash` 复用。
- 新增 `observed_dependencies_for_node`：从 RenderScene2D 的本次 scoped 输入收集 fonts + composition assets + plan input hashes；不参与 cache key。
- 新增 `has_undeclared_dependencies`：observed ref 未出现在 manifest.refs 即 undeclared。
- Worker：
  - observed 写入 hit/miss ExecutionRecord.observed_dependencies；
  - undeclared=true 时跳过 segment_cache lookup/login 不写缓存，写实际 miss record + cache_undeclared=true；
  - cache_undeclared=false 的正常 hit/miss 记录 observed。
- e2e：scene1 hit / scene2 miss 的记录 observed 非空且 cache_undeclared=false。
- compiler_contract：observed 非空；清空 declared refs 后 has_undeclared_dependencies=true。
- 通过：compiler_contract 10 passed；e2e 1 passed；全 workspace Rust passed=402（失败 0、ignored 2）。
- **仍未完成**：许可、跨段 Cue、全局品牌变化的完整失效矩阵逐项验证；6.6 不勾。