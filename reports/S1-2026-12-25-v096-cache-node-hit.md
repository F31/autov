# 6.6 段级缓存真实命中与局部修改复用（2026-12-25）

- `manifest_for_node` 的 RenderScene2D spec hash 改为按本段 frame_range 过滤 scenes/placements；移除 revision_id，避免只换 revision 就全部 miss。
- Worker `execute_node` 已接 UoW/plan，Production RenderScene2D 在 provider 前查 segment_cache：
  - hit：读取段 manifest JSON（每帧 blob content_hash），从 blobs 复制到 stage cached-segment-frames，返回 RenderedFrames，并写 ExecutionRecord(actual_cache_hit=true)。
  - miss：正常 render，逐帧 `blobs.put_file` 落段 blob；写 render-segment-cache.json manifest artifact、segment_cache 条目录与 ExecutionRecord(false)。
  - 测试桩无帧文件时 best-effort 跳过 cache，不阻塞 lease recovery。
- e2e：两 scene 生产首次成功 → apply `SetLayerOpacity(scene2, card-2, 0.5)` → 新 revision → whole-plan miss → Worker:
  - scene1 `n1-render` actual_cache_hit=true
  - scene2 `n1-render-01` actual_cache_hit=false
  - 最终 Production 成功出片
- e2e passed；全 workspace Rust tests passed=401 failed=0 ignored=2；lease_recovery 单测重新通过。
- **仍未完成**：观察依赖 audit、未声明依赖显式标记、许可/跨段 Cue/全局品牌完整失效矩阵。6.6 不勾。