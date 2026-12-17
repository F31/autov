# Spec Delta

## Purpose

定义 Technical 3D Pack 的可观察行为：以后端中立的模型、场景、镜头与动作合同生成真实三维帧，并由唯一默认后端、可信模型/表示、有限装配和独立门禁保证不冒充、不扩大范围。

## ADDED Requirements

### Requirement: 后端中立的三维创作语义
真实三维镜头 MUST 以 Technical3DScene 作为 Revision 中唯一创作语义，引用已采用的 ModelAsset/版本、稳定部件与锚点、参数、动作、相机/灯光/标注与质量约束；ModelManifest MUST 声明部件树、锚点、材质、表示映射、坐标/单位转换、许可和限制。系统 MUST 拒绝循环层级、缺失/重复部件、未知扩展与声明不支持的表示，不得把几何生成当第二创作事实。
#### Scenario: 两个表示指向同一逻辑资产
- **GIVEN** 一个有权模型提供 GLB 与 Blender 模板且已声明部件映射
- **WHEN** 系统导入并校验两种表示
- **THEN** 两种表示分别验证坐标转换、部件与锚点映射及差异
- **AND** 只有能确认同一逻辑资产的表示才可被登记为同一资产版本

#### Scenario: 部件 ID 缺失
- **GIVEN** 一个模型 Manifest 缺少某动作需要的 part_id 或锚点
- **WHEN** 编译对应镜头
- **THEN** 系统返回 model_part_missing 或 unsupported_3d_feature 与可核实缺口
- **AND** 不按名称猜测部件，不把整网格当可拆解部件

### Requirement: 唯一真实三维默认后端
D MUST 只发布一个经过证的默认真实后端（优先 Native Lite3D；失败后可经验证采用 Blender/Eevee）；Native 默认预选为 wgpu 与精简 Bevy，正式候选冻结前经 ADR 预筛只可替换其一，不得增加第三正式候选。后端选择 MUST 基于预登记预算、同一资产/动作/帧格/输出合同与真实设备证据，并记录 Native 与 Blender 的失败/取舍。跨后端改绑 MUST 创建新计划/hash 并重新授权或匹配有效 Mandate，不得静默 fallback；未安装 D 时系统 MUST 以缺口说明而不是用 2D 冒充。
#### Scenario: 已批准计划遇到后端缺失
- **GIVEN** 一个 ProductionPlan 绑定了已批准的默认 3D 后端
- **WHEN** 该后端被禁用或设备不再支持所需特性
- **THEN** 系统停止相关执行并返回结构化缺口
- **AND** 不建议在同一计划内改用另一个 3D 后端，也不自动切到 2D

#### Scenario: 2.5D 不被计为三维通过
- **GIVEN** 一个需求只得到 2.5D 等距组件路线
- **WHEN** 系统评估真实三维目标与发布门禁
- **THEN** 该路线被标为 2D/2.5D 并需要用户确认目标变化
- **AND** 不能作为 D 或黄金 C 的通过证据

#### Scenario: 候选预筛不增加默认数量
- **GIVEN** 正式候选冻结前出现一个可能降低投入的 Native 替代候选
- **WHEN** 执行预筛并提交 ADR
- **THEN** 仅在相同合同、许可、设备与实验预算证据下替换 wgpu 或精简 Bevy 之一
- **AND** 仍保持最多两个 Native 候选、一个正式默认，不新增第三路线

### Requirement: 有限动作与统一混合合成
D SHALL 支持声明并经探测的受限动作子集（拆解/组装、旋转、高亮、分层、数据流、运镜与标注），以整数帧和半开区间确定性求值；渲染 MUST 输出约定的 RGB/RGBA 或经验证中间段、帧范围、色彩/Alpha 与可选锚点/可见性数据，由统一 Compositor 处理 2D 标注、字幕、转场、音频与最终 FFmpeg 编码，不得在三维后端复制全片业务时间轴或声称跨引擎深度混合。
#### Scenario: 参数修改只重渲染相关镜头
- **GIVEN** 一个混合成片含多个独立 3D 与 2D 镜头
- **WHEN** 用户只修改一个 3D 镜头的相机参数
- **THEN** 系统重新编译并渲染该镜头，其他依赖未变段可复用
- **AND** 帧范围/模型/输出合同与最终编码记录实际变化

#### Scenario: 透明镜头合成
- **GIVEN** 一个 3D 镜头输出带 Alpha 的帧序列
- **WHEN** 它与 2D 字幕/图形及音频合成
- **THEN** 系统按声明的预乘/直通与色彩合同处理并在黑/白/彩底检验边缘
- **AND** 不把不透明 H.264 当作透明中间格式

### Requirement: 有限参数化装配与 AI 辅助
D SHALL 允许 Agent 与无 LLM 表单使用同一审核组件库提出/填写有限 ModelRecipe，支持受限原语、固定槽位、变换/重复与 inside/aligned/equal_spacing/no_overlap 等约束；D304 MUST NOT 依赖 MG01 或 DG01。AI MUST NOT 执行任意 Rust/WGSL/Python/Blender 脚本或直接提交几何，装配 MUST 经确定性校验生成不可变候选 GLB/Manifest 并由用户采用新 Revision，失败时给出结构化理由。
#### Scenario: 约束冲突被拒绝
- **GIVEN** 一个装配配方要求两个 GPU 模块占据同一位置空间
- **WHEN** 确定性装配校验运行
- **THEN** 系统返回约束冲突及受影响组件/参数
- **AND** 不生成部分模型，不让 AI 重写坐标绕过约束

#### Scenario: 几何改版与动画修改分离
- **GIVEN** 一个已采用模型的场景只改变 GPU 拆解距离
- **WHEN** 用户提交修改
- **THEN** 系统只修改 Composition 参数并重渲染，不重新执行几何装配或新模型采用
- **AND** 若改变 GPU 数量则需要新的候选模型与采用记录

### Requirement: 可选程序化几何 MG01 不扩大 D304
若启用程序化几何 MG01，它 MUST 仅作为 D 的可选 P1 条件子能力，针对 D304 与可信资产复用无法满足的有限几何缺口；必须复用 ModelRecipe、PreparationPlan、Job、Blob 与采用边界，只执行审核固定操作白名单，MUST NOT 执行自由 Sculta-Pipe、eval/tx/export、任意命令、文件或网络。MG 未验收、未启动或失败 MUST NOT 阻塞 D304、D、Base 或黄金 C。

#### Scenario: D304 已满足需求
- **GIVEN** 一个任务可由有限参数化装配或已有可信模型完成
- **WHEN** 系统选择几何路线
- **THEN** 不安装或启动 MG，使用现有 D304 路径
- **AND** 不因缺少可选几何包产生缺口

#### Scenario: 条件启用 MG 的采用边界
- **GIVEN** MG 已通过 G3D-Geometry-PoC 且用户确认有限几何缺口
- **WHEN** 准备生成候选 GLB/Manifest
- **THEN** 只使用固定适配器与审核操作白名单，并校验几何/部件/来源/限额
- **AND** 通过显式采用创建新 Revision，失败不改变旧资产、Revision 或 Plan

### Requirement: 候选许可与减法纪律
任何研究或可选几何候选 MUST 在进入发布包前完成锁定版本/commit、LICENSE/NOTICE、传递依赖、SBOM 与资产权利审查；许可不允许或商业分发未明确时 MAY 仅借鉴思想、独立实现或舍弃，不得链接或预装。关联项目各自核验，不视为同一许可；预筛候选只能经 ADR 替换既有候选，不得增加正式默认数量。

#### Scenario: GPL 候选不能预装
- **GIVEN** 一个程序化几何候选仓库标示 GPL-3.0-or-later 且商业分发方式未明确
- **WHEN** 评估是否集成到发布包
- **THEN** 不在正式包链接或预装该工具，并记录再许可讨论不等于授权
- **AND** 只有独立实现或明确许可审查通过后才可进入实现

#### Scenario: 关联项目不共享许可结论
- **GIVEN** 一个几何候选关联多个渲染、动画或网格项目
- **WHEN** 候选评估涉及这些项目
- **THEN** 逐项记录 URL、commit、LICENSE、依赖与用途
- **AND** 不因同一作者或讨论将其视为同一许可或默认依赖

### Requirement: 真实三维的安装、隔离与独立验收
D 包 MUST 按需安装并声明容量、GPU/驱动/显存、许可、权限、哈希/SBOM 与版本兼容，支持探测、禁用、卸载与回滚；渲染 MUST 由受控 Worker 以最小权限执行并结构化处理 GPU 丢失、显存不足、超时、取消与恢复。D MUST 独立通过真实黄金 C（含部件/相机参数二改、H1 支持矩阵、无 LLM 与 Agent 路径），不受 Base、DA01 或 DG01 阻塞，也不得用预录素材或 2.5D 代替。
#### Scenario: 卸载后历史可读
- **GIVEN** 一个用 D 生成的成片和其 Revision
- **WHEN** 用户在 H1 环境卸载 D
- **THEN** 历史 Revision、模型引用和成片保持可读
- **AND** 新渲染明确报告缺少原真实三维能力
    
#### Scenario: 缺少 GPU 或显存不足
- **GIVEN** 目标设备不满足选定 D 后端的最低 GPU/驱动或当前显存不足
- **WHEN** 用户尝试渲染
- **THEN** 系统给出设备/资源缺口、安装或排队/替代建议
- **AND** 不静默降低到 2D 或预录结果完成验收
