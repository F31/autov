# 6.6 多 Render 段 Compiler + Worker 合成（2026-12-25，partial）

- `compile_production_with_packs` 现在将连续覆盖整时间线的 scene placements 转成多个 RenderScene2D 节点（`n1-render`, `n1-render-01`...），每个节点 frame_range/output frame_count 按 scene；MediaCompose 仍单个全片 encode。
- 不连续/有 gap/单 scene 时保留原单 Render 节点 fallback。
- Worker `run_job`：rendered 从 Option 改为 Vec<RenderedFrames>；每个 Render 段 push。
- `combine_rendered_segments`：多段排序、校验宽度/帧范围连续且覆盖 MediaCompose spec；把每段帧以全局帧号复制到 stage combined-frames 目录，复用现有 FFmpeg 单段 compose。
- 新增 `examples/m0-two-scene-commands.json`（2场景各3s）并切换 preview_frame_e2e 使用；e2e 断言 production graph 恰有2个 RenderScene2D，实际渲染与 production cache hit/miss 通过。
- 全 workspace Rust tests exit0（passed 401 / failed 0 / ignored 2）；compiler_contract 9 passed。
- **仍未完成**：Worker 节点级 cache lookup/write、未变段复用、avoids same plan only；观察依赖/失效矩阵仍未做。6.6 不勾。