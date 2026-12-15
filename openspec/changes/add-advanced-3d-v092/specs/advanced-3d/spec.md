# Spec Delta

## Purpose

定义高级三维扩展的行为边界：以固定 Blender/Eevee 配置逐项验证高级特性，复用公共创作语义与 Worker，独立于 D 发布，且禁止默认安装或静默替代。

## ADDED Requirements

### Requirement: 高级特性逐项声明与验证
DA SHALL 只在固定版本/配置并经审核的后端上，对每个高级特性（如高级材质、复杂粒子或 Geometry Nodes 子集）建立独立 FeatureSet、合同、样片、许可与资源/设备证据；未被探测确认的特性 MUST NOT 声明支持，Cycles、复杂模拟及其他未验证能力 MUST NOT 被暗示为默认包含。
#### Scenario: 高级材质未通过验证
- **GIVEN** 用户请求一个高级材质特性但该特性没有通过 DA 样片与合同测试
- **WHEN** 编译或执行该镜头
- **THEN** 系统返回 unsupported_3d_feature 与安装/替代说明
- **AND** 不把它默认为 D 能力，也不静默降级材质

### Requirement: 复用公共语义与单一 Worker
DA MUST 使用与 D 相同的 Technical3DScene、部件/锚点、BoundShotSpec、ResolvedShot、Plan/Job/Lease 与统一合成边界；若 Blender 已是 D 默认，DA MUST 复用同一受控 Worker/安装，不得新建第二套 Blender Worker；跨后端切换 MUST 遵守新计划、授权与缓存隔离，不能在原计划内静默替换。
#### Scenario: DA 与 D 同用 Blender
- **GIVEN** D 已验证并选择 Blender 作为默认后端
- **WHEN** 用户安装需要高级材质特性的 DA 扩展
- **THEN** 系统在现有 Blender Worker 上启用经过验证的高级 FeatureSet 与配置
- **AND** 不新增第二个 Blender 安装、Worker 或渲染执行路径

### Requirement: 独立安装、回退与安全
DA MUST 以按需安装/启用方式提供，声明版本、哈希、许可、权限、资源与兼容性，并禁止任意脚本、未审核 Add-on 或网络；禁用或卸载 DA 后 D、Base 与历史成片 MUST 保持可用/可读，涉及缺失特性的重渲染 MUST 明确报告缺口；DA 的失败或缺失 MUST NOT 阻塞 D 发布。
#### Scenario: 卸载 DA 后 D 仍工作
- **GIVEN** 一个同时包含 D 基础镜头与 DA 高级镜头的项目
- **WHEN** 用户卸载 DA 后重新打开 D 基础镜头
- **THEN** D 基础镜头仍可读取、预览与重渲染
- **AND** DA 镜头明确提示缺少高级能力，不以低质量结果冒充
