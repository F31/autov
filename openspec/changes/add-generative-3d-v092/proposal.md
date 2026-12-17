# Proposal

## Why
AI 生成三维资产可以补充缺失的部件或示意模型，但生成网格不天然具备可寻址语义部件，也不自动获得真实内部结构或商用权利。V0.9.3 保留 V0.9.2 的 DG01 P1 独立单元：只选一条经验证路线，先生成候选、再做几何/语义/许可审核，最后经用户采用固定字节；它不阻塞 Base、D 或 DA。详见 [设计方案](<../../../docs/多场景动画视频工具 V0.9.3 完整技术设计方案.md>) §30.3、§37.3.3、§38.1.1。

## What Changes
- 从部件级或通用生成路线中选择一个初始候选（PartCrafter/PartPacker 或 Hunyuan3D/TRELLIS.2 等，按需求与许可择一），复用审核 ComfyUI 工作流或受控外部 Generator 适配。
- 生成输出必须经 Mesh/GLB 校验、部件候选映射、来源/权利与资源/取消/对账检查，才成为可审核候选；不能把候选网格自动作为已采用模型。
- 支持整体网格或有限部件/参数可编辑的显式声明；不承诺自动拆解，不将生成像素当作真实设备结构。采用后以固定 Blob/Manifest 进入新 Revision。
- 不包含：自动模型理解/分割、通用 CAD、材质生成、VLM 审查等可选子项；它们逐项另验，不阻塞 DG01。
- 程序化几何 MG01 不属于本 change；它是 Technical 3D Pack D 的可选 P1 条件子能力，只在 D304 真实缺口与独立 G3D-Geometry-PoC 通过后启用。

## Capabilities

### New Capabilities
- `generative-3d-assets`: 三维资产候选生成、几何/语义校验、来源权利、候选采用与独立发布契约。

### Modified Capabilities
- 无。采用后仍经 Base 的 Content/Project/Composition 命令进入 Revision；不改变 D/DA 的语义边界。

## Impact
- 独立 change；不阻塞 Base/D/DA/G01。缺少生成模型时用户可继续导入有权模型或使用 D304 有限装配。
- 影响未来 Generator Provider 的三维工作流、模型/权重/许可/资源、模型校验器与候选审核入口。
- 依赖实际模型效果、权重许可、硬件/显存、网格/部件映射质量与取消/对账证据；未运行项为 not_run。
