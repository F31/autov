# Proposal

## Why
高级材质、复杂粒子与 Geometry Nodes 只在确有专业需求时有价值，且会显著提高依赖、许可、设备和维护成本。V0.9.3 保留 V0.9.2 的 DA01 独立扩展定义，不属于 Technical 3D Pack D 的默认承诺，也不得阻塞 Base 或 D。详见 [设计方案](<../../../docs/多场景动画视频工具 V0.9.3 完整技术设计方案.md>) §30.3、§37、§39.2。

## What Changes
- 以固定 Blender 版本与 Eevee 配置为候选，按需求验证高级材质、Geometry Nodes/复杂粒子等特性，并为每个特性建立独立合同、样片与许可/资源证据。
- 复用 D 的 Technical3DScene、BoundShotSpec、后端中立语义、Plan/Job/Lease 与安全边界；若 Blender 已是 D 默认，则复用同一受控 Worker 与安装，不另建第二套 Blender Worker。
- 提供独立的 DA 安装/启用/探测/禁用路径，历史项目在缺少 DA 时仍可读但重渲染明确报告缺口。
- 不包含：Cycles、复杂模拟、历史依赖 bake 等未单独验证的能力，也不修改 D 默认、不把高级特性默认安装。

## Capabilities

### New Capabilities
- `advanced-3d`: 固定高级三维后端的特性声明、独立验证、公共语义复用与独立发布契约。

### Modified Capabilities
- 无。高级特性作为新增 FeatureSet 引入，不改变 `technical-3d` 的默认能力与门禁。

## Impact
- 独立 change；不阻塞 Base 或 D。DA 未通过时不得宣传高级材质/粒子/Geometry Nodes。
- 影响未来 `providers/renderer-blender` 的高级配置与特性检测/安装路径；若 D 已选用 Blender，则应扩展同一 Worker 而非新建实现。
- 依赖真实高级样片、固定版本/配置、许可、隔离与 H1/H2 设备；未运行项为 not_run。
