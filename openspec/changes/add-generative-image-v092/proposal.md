# Proposal

## Why
生成式图像可以为标题背景、插画和创意候选提供素材，但它带来反复收费、模型权利、随机性与未采用像素混入生产等风险。V0.9.3 保留 V0.9.2 的 G01 P1 独立能力包定义：它不阻塞 Base 或 3D，首版只验证一个审核固定图像工作流，并严格走“授权准备→候选→采用→新 Revision”。详见 [设计方案](<../../../docs/多场景动画视频工具 V0.9.3 完整技术设计方案.md>) §30.3、§38.1、§38.1.1、§39.2。

## What Changes
- 引入一个经实测的图像生成 Provider（优先审核的 ComfyUI 固定工作流），接受固定 workflow、白名单参数、模型版本/hash、种子、目标尺寸、预算与授权输入。
- 生成结果作为候选 Artifact，经过内容/格式/来源/许可检查后才可通过采用命令进入 Composition Revision；未采用候选不进入交付。
- 复用 Base 的 PreparationPlan/Policy/Job/Lease、费用预留、取消、远程对账与缓存边界；不新增第二 Runtime 或项目事实。
- 不包含：生成视频/角色连续性/语音克隆、任意自定义节点、自动安装模型或自定义节点、自动公开发布、在逐帧渲染循环中调用模型。

## Capabilities

### New Capabilities
- `generative-image`: 审核固定图像工作流的受控准备、候选校验、采用、来源许可、取消对账与独立发布契约。

### Modified Capabilities
- 无。生成结果只通过 Base 已定义的资产/采用命令进入系统，不修改 Base 行为。

## Impact
- 独立 change；不阻塞 Base、Speech、D 或 DA。Base 不安装生成包时继续用授权导入素材完成全部路径。
- 影响未来 `providers/generator-comfyui`、Generator Provider 合同、设置与内容包管理；模型权重不进入基础包。
- 依赖实际工作流/模型、许可、硬件、价格与取消能力；未知状态按 Base 协议保留费用并对账，所有验收在运行前为 not_run。
