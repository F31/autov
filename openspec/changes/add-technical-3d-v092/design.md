# Design

## Context
Base 已定义唯一 Composition Revision、Plan/Job、精确时间、2D Renderer、FFmpeg 与 PublishKit。D 必须复用这些机制，不建立三维专属项目库、Agent Runtime 或时间轴；2.5D 仍由 Base 的主 2D Renderer 完成，不得通过 C 门禁。来源：[设计方案](../../../docs/多场景动画视频工具_V0.9.2完整技术设计方案.md) §10.3.3、§19、§30.2、§37。

## Goals / Non-Goals

**Goals:**
- 用一个固定默认后端把真实模型、部件、相机、动作、锚点和时间渲染为经验证的帧/段。
- 让 AI 负责资产检索与受限装配提案，让确定性程序负责几何、时间、权限与生产。
- 让 D 独立安装、探测、验收、卸载，且不破坏 Base 或历史 Revision。

**Non-Goals:**
- 不做通用建模器/CAD、任意 Blender 脚本或 Add-on、任意 .blend 导入、自由空间规划或完整游戏引擎。
- 不实现高级材质/粒子/Geometry Nodes（DA01）或生成模型（DG01）；不承诺跨后端像素一致、跨引擎深度混合或物理模拟。

## Decisions

### D1. 后端中立语义与资产合同
`Technical3DScene` 保存在 Revision；`ModelAsset/ModelManifest` 由 Content 登记，包含 stable part_id、层级、锚点、材质槽、表示映射、边界、许可与复杂度预算。世界统一右手系、Z 向上、米，旋转归一为四元数；glTF/Blender 表示在导入时记录坐标转换与部件映射，名称不得当 ID。`ResolvedShot` 与 `BoundShotSpec` 是编译器派生/Plan 锁定阶段，不成为独立可编辑实体。替代方案是把 LiteScene/BlenderScene 作为双权威或外部工程双向同步，会产生双事实，拒绝。

### D2. 单一默认后端的限时证伪
G3D-Lite-PoC 在同一 GLB、部件、动作、帧格与输出合同下比较 wgpu 与精简 Bevy，并预登记工程投入/质量/资源/维护上限；Blender 可作为参考。先小样排除不可行路线，仅对胜出候选做完整 30–60 秒混合 C；若 Native 两条均失败，用同一 D 合同验证固定 Blender/Eevee 作为首个默认。D 只发布一个默认，不默认安装另一个实现，跨后端切换必须新 Plan/hash 与授权，不能作为同 Plan 静默 fallback。

### D3. 有限语义动作与渲染合成
D 声明动作是受限高层语义，不是独立工具：explode、assemble、rotate、highlight、layer_explode、data_flow、camera_focus/orbit/dolly、label（按实际 FeatureSet 宣布子集）。局部时间用半开整数帧求值，动作使用初始/目标姿态的确定性插值，不依赖上一帧隐状态或物理。Native 输出 RGBA/RGB 段或经验证 mezzanine，并返回锚点与必要可见性；Core 验证帧范围/哈希/路径/格式，2D 标注与字幕在统一 Compositor 排版，不跨引擎深度混合。渲染 Worker 只接固定实现与受控 staging，不执行任意 WGSL/Python/Blender 脚本。

### D4. 资产复用与 D304 有限装配
优先检索 Content/ScenarioKit 中有权模型；不足时用版本化 ModelRecipe 与固定原语/审核组件做有限装配。ModelRecipe 参数与已采用几何分离；几何配方变更先生成候选 GLB/Manifest 并采用新 Revision，普通动画/相机参数直接改 IR，不重新调用生成模型。装配只支持固定槽位、变换/重复、有限材质预设与确定性 inside/aligned/equal_spacing/no_overlap 校验，不引入通用优化求解器；超出槽位或无法验证则拒绝。生成式资产属于 DG01，不作为 D 前提。

### D5. 安装、隔离与验收
D 包按需安装，声明容量、GPU/驱动/显存、许可、权限、哈希与 SBOM；卸载保留历史成品可读但重渲染报告缺口。Worker 使用独立进程、最小权限、staging 与资源限额；显存不足、设备丢失、GPU 驱动不兼容与取消结构化处理，不静默降质。H1 仅是能力支持矩阵，不保证任意设备；没有可用 GPU 时明确缺口，不虚构 CPU 真实三维替代。

## Risks / Trade-offs
- 自研 Native 成本失控 → 预登记投入上限、同规格对照、可切换成熟库，失败即退出；不把 Rust 比例当目标。
- 自研资产/部件语义不足 → 只接受有权且有稳定部件/锚点的可信模型，缺失显式拒绝，不将网格连通分量当语义部件。
- 读回/显存/磁盘吞吐 → 有限队列、分段、异步读回、背压与水位；渲染、读回、合成、编码分别计时。
- 让 2D/预录冒充 3D → 独立门禁、真实参数二改、帧/模型哈希与 D 专属证据。

## 待冻结决策
| 决策 | 关卡 | 影响 |
|---|---|---|
| Native 或 Blender 默认后端 | G3D-Lite-PoC/ADR | Provider、依赖与安装包 |
| 受控 GLB 子集与 PBR/Alpha 能力 | D 专项合同测试 | ModelManifest/合同 |
| 建模装配约束的几何容差与错误定义 | D 专项 | D304 装配 |
| H1 具体设备/驱动与性能预算 | G3D PoC 实测 | 验收与支持矩阵 |
