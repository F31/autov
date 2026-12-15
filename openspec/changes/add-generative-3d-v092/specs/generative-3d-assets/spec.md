# Spec Delta

## Purpose

定义 AI 三维资产生成能力：从授权输入产生候选 Mesh/GLB，经验证、语义映射、来源权利与人工采用后才进入固定资产，不把外观生成冒充真实工程语义。

## ADDED Requirements

### Requirement: 审核生成路线与授权输入
DG MUST 只使用经验证、版本化并审核的生成路线（ComfyUI 3D 工作流或受控外部 Generator），记录模型/权重、工作流、输入、seed、资源与实际运行；输入 MUST 有权使用，外部 URI、未审核节点、任意代码与隐式网络 MUST 被拒绝，调用 MUST 遵循授权、预算与未知远程对账。
#### Scenario: 未授权参考图
- **GIVEN** 用户希望用一张没有使用权的参考图生成模型
- **WHEN** 提交生成任务
- **THEN** 系统检查 RightsRecord 并拒绝或要求补充证据
- **AND** 不把图片发送给未授权服务

### Requirement: 候选网格校验与语义诚实
每个 DG 输出候选 MUST 经过有限拓扑/索引/变换/非有限值/材质/纹理/复杂度/安全路径校验，并记录部件候选映射与人工审核；只有能被证据确认的稳定部件才可进入 Manifest，无法确认时 MUST 声明整体网格及实际可编辑范围，不得声称自动拆解或真实内部结构。
#### Scenario: 只得到整体网格
- **GIVEN** 一个生成结果没有可靠部件边界
- **WHEN** 系统生成候选 ModelManifest
- **THEN** 它只声明经验证的有限操作（如整体旋转/可见性）
- **AND** 不包含可独立拆解的 part_id 或真实内部结构声明

#### Scenario: 非法几何
- **GIVEN** 一个生成 GLB 含非有限值、越界索引或超复杂度纹理
- **WHEN** 校验器检查候选
- **THEN** 候选被拒绝并保留诊断证据
- **AND** 不进入资产库或渲染

### Requirement: 固定字节采用与版本
DG 候选 MUST 经用户或受限策略显式采用后才写入固定 Blob/Manifest 和新 Revision；配方/seed 只用于溯源或再生成，MUST NOT 保证再次生成相同字节；未采用候选 MUST NOT 进入生产/D 的模型引用，拒绝 MUST NOT 改变项目，历史 Revision 必须保持旧版本。
#### Scenario: 采用后再次生成
- **GIVEN** 一个生成模型已被采用并被一个 Revision 引用
- **WHEN** 用户重新生成并得到不同候选
- **THEN** 旧模型与 Revision 保持不变
- **AND** 新候选必须再次审核/采用才能使用

#### Scenario: 拒绝不产生副作用
- **GIVEN** 一个生成候选不合规
- **WHEN** 用户拒绝该候选
- **THEN** 项目、模型引用和历史成片保持不变
- **AND** 相关记录保留用于审计
