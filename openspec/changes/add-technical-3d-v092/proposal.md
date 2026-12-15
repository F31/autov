# Proposal

## Why
专业技术科普需要真实遮挡、相机与部件动作，但 3D 的主要瓶颈是有权、可信、可寻址的资产和可控的工程成本，而不是工具数量。V0.9.2 将 Technical 3D Pack（D301–D304）列为独立 P0-3D 战略优先单元：Base 只用 2.5D，D 必须以真实 3D 样片独立通过，不能由 2D 示意或预录素材冒充。详见 [设计方案](../../../docs/多场景动画视频工具_V0.9.2完整技术设计方案.md) §30.2、§31.3、§37、§39.2/39.3。

## What Changes
- 引入后端中立的 `Technical3DScene`、`ModelAsset/ModelManifest`、`ResolvedShot` 与 `BoundShotSpec`，统一模型部分、锚点、表示、时间与输出合同。
- 优先用限时 G3D-Lite-PoC 在 wgpu 与精简 Bevy 之间选一个 Native Lite3D 路线；不成立则由专项验证固定 Blender/Eevee 作为首个默认真实后端，始终只维护一个正式默认实现。
- 实现有限高层动作（explode/assemble/rotate/highlight/layer_explode/data_flow/camera/label）或经验证子集、真实分段渲染、确定性帧求值、RGBA/Alpha 输出、2D 统一合成与锚点/可见性输出。
- 实现 D304 的可信组件复用与有限参数化装配（受限 Geometry DSL、固定槽位、inside/aligned/equal_spacing/no_overlap）及 AI/无 LLM 共用入口。
- 实现按需安装/卸载、H1 设备探测、GPU/驱动/显存/许可/隔离/缓存与历史可读；不包含高级三维 DA01、AI 资产生成 DG01 或 Base 的 2.5D 交付。

## Capabilities

### New Capabilities
- `technical-3d`: 真实三维的公共语义、单一默认后端、可信模型/表示、有限动作渲染、统一合成、有限装配与独立发布契约。

### Modified Capabilities
- 无。2.5D 的 Base 行为由 `build-base-v092` 的 `composition-authoring` 定义，本 change 不修改它；D 使用独立能力并引用公共计划/Job/Composition 合同。

## Impact
- 独立 change，不阻塞 Base；Base 未安装 D 时仍完成 A/B/M1 与 2.5D。D 未通过黄金 C 时不得宣称真实三维。
- 影响 `providers/renderer-lite3d` 或选定的 Blender 适配器、模型样例包、3D Provider 合同、H1 设备探测与安装/卸载路径；不新增第二 2D Renderer。
- 依赖真实可信 GLB/ModelManifest、可验证 GPU/驱动/显存、许可/SBOM、渲染/读回/合成/编码真实测量；未运行项为 not_run。
- 无法满足隔离、许可、真实部件/锚点或取消/恢复的候选不发布；不能以预录视频、转台或 2.5D 代替黄金 C。
