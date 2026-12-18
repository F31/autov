# Spec Delta

## Purpose

定义 Base 的交付配置/版本、PublishKit、AcceptanceReport、Q0/Q1 质量闭环与来源审阅，确保技术成功、内容审阅和最终交付判定彼此分离。

## ADDED Requirements

### Requirement: 交付版本与独立变体
DeliveryProfile SHALL 版本化描述画幅、分辨率、帧率、编码、音频、字幕与封面约束；DeliveryRevision MUST 绑定 Composition Revision、profile 版本、变体覆盖、计划与最终 Artifact，且 MUST NOT 复制或改写创作事实。需要改变内容或镜头结构时 MUST 创建新的 Composition Revision 或显式分支；不同变体必须独立执行与重试。

#### Scenario: 交付变体不改变创作
- **GIVEN** 一个 Composition Revision 已确定，用户要生成横版与竖版交付
- **WHEN** 两个 DeliveryProfile 变体执行
- **THEN** 两个 DeliveryRevision 引用同一 Composition Revision
- **AND** 任一变体失败或重试不影响另一变体与原 Composition

#### Scenario: 需要改字幕内容
- **GIVEN** 用户希望在交付中改变字幕文本
- **WHEN** 系统校验该修改
- **THEN** 内容修改要求新的 Composition Revision，而非只改 Delivery 覆盖
- **AND** 旧的成品与交付记录保持不变

### Requirement: 完整且可追溯的 PublishKit
PublishKit SHALL 以版本化完整目录输出，包含 video.mp4、字幕文件（有字幕时必需；无字幕须显式 not_applicable）、封面、metadata.json、provenance.json、acceptance.json 与含哈希/版本/生成时间的 manifest.json；文案更新 MUST 复用已有视频 Blob并生成 changes.json，旧版保留；外部导出必须是可独立校验的完整目录。

#### Scenario: 修改文案不重渲视频
- **GIVEN** 一个已打包成片及其 metadata
- **WHEN** 用户只修改标题与说明并生成新版
- **THEN** 新版本目录包含完整文件与 changes.json，旧版保留
- **AND** 视频文件哈希与上一版相同，未重新编码

#### Scenario: 无字幕任务不得伪造空文件
- **GIVEN** 一个 Goal 不需要字幕产物
- **WHEN** PublishKit 生成
- **THEN** manifest 与验收信息将该必需项标为 not_applicable
- **AND** 不创建空字幕文件并标记为成功

### Requirement: 验收状态彼此分离
AcceptanceReport SHALL 记录 goal、Revision、Plan、Job、必需产物、技术检查、政策检查、转换损失、警告与证据，并分别给出 technical_status、review_status 与 delivery_status；Job 技术成功 MUST NOT 等于交付 accepted，Revision 修改后的旧报告 MUST NOT 继承到新产物，必需人工审阅不得由 Agent 文字声明或自动通过替代。

#### Scenario: 技术成功等待审阅
- **GIVEN** 所有技术检查通过但内容来源尚待审核
- **WHEN** Job 结束
- **THEN** Job 可为 succeeded，而 AcceptanceReport 的 review_status 为 pending、delivery_status 为 ready_for_review
- **AND** 在可信审阅记录前不得标记为 accepted

#### Scenario: 修改后需重新验收
- **GIVEN** Revision r1 的成片已有 accepted 报告
- **WHEN** 用户创建 r2 并重新生产
- **THEN** r2 需要独立的验收报告
- **AND** r1 的报告仍只适用于 r1 的产物

#### Scenario: 技术失败与未可信审阅不能 accepted
- **GIVEN** 一个技术检查失败或尚未完成报告
- **WHEN** Agent、普通 IPC 或非可信渠道尝试记录 accept
- **THEN** 审阅被拒绝，报告保持原有状态
- **AND** 严重技术失败只能进入 rejected/blocked，不能通过人工或 Agent 声明变为 accepted

### Requirement: 视频检查快照与验收证据
CheckIssue/CheckSnapshot SHALL 聚合校验器、分析、Policy、Job 与 Delivery 的只读结果，记录规则集版本、输入摘要、已执行与缺项范围、严重度与覆盖情况、稳定目标、证据、建议与定位；顶部计数与清单 MUST 来自同一快照并去重，草稿预检 MUST 单列。检查范围为当前已采用 Revision，修改后旧结论 MUST 标为过期并重查；未执行、不可用、已过期与不适用须分开，必检项缺证据不得通过。AcceptanceReport MUST 记录每项 rule_id/版本、expected/actual、evidence_ref、severity、verifier、status 与 missing reason，并标注 measured/sourced/illustrative 与 review_required；零计数、人工接受或 Agent 声明不得替代证据，严重技术/许可/授权失败 MUST 阻止交付。

#### Scenario: 检查计数与清单来自同一快照
- **GIVEN** 多个校验器返回了不同严重度与覆盖范围的问题
- **WHEN** 客户端读取视频检查
- **THEN** 顶部计数与唯一清单来自同一快照，每项包含规则、版本、范围、目标与定位
- **AND** 未执行、不适用与已过期分别显示，草稿预检不计入已采用版本计数

#### Scenario: 修订后旧检查过期并重查
- **GIVEN** r1 的视频检查曾全部通过
- **WHEN** 用户创建 r2 或修改输入后请求交付
- **THEN** r1 结论对 r2 标为过期并要求复查，不显示为全部通过
- **AND** 只有规则、输入摘要与依赖一致且可证明无关的证据才可复用并关联新快照

#### Scenario: 未生成首片不阻止首次渲染
- **GIVEN** 项目尚未生成任何成片
- **WHEN** 用户请求视频检查或成片后检查
- **THEN** 成片后项显示为待生成，不反过来阻止首次正式渲染
- **AND** 缺少生产所需资源或权限时阻止相应任务，不把未检查显示为通过

#### Scenario: 示意标记进入验收证据
- **GIVEN** 成片包含 2.5D 等距示意或生成媒体
- **WHEN** 验收与知识审阅生成
- **THEN** 相关 scene_checks/source_claim_reviews 标注 illustrative、sourced 或 measured 与 review_required
- **AND** 未审阅不等于失败，但不得把示意内容标记为真实结构或已核实

### Requirement: 外部路径导出
外部导出 SHALL 仅允许 accepted AcceptanceReport 中的必需产物；写入 MUST 使用目标目录内的临时文件、读写同步和原子替换，失败不得破坏已存在文件。目标位于受管 `.autov` 区域 MUST 被拒绝；覆盖已存在文件 MUST 由可信本地渠道显式确认。每次成功导出 SHOULD 记录包含产物 hash、字节数、覆盖标记、actor 与脱敏目标路径的 ExportReceipt，外部目录 MUST NOT 成为 Blob/Content 权威。

#### Scenario: 外部导出不成为第二事实源
- **GIVEN** 一个已 accepted 的成片产物
- **WHEN** 用户通过可信渠道导出到外部目录
- **THEN** 外部文件与受管 Blob hash 一致且写入成功
- **AND** 目标目录不新增 Content 记录，覆写已有文件需要可信确认，失败时已有文件保持不变

### Requirement: Q0 与 Q1 质量闭环
Q0 SHALL 执行确定性技术、合同、许可与授权检查，严重失败 MUST 阻止技术成功；Q1 MUST 在 Base 提供缺字、文本溢出、遮挡风险、缺失素材/部件与参数错误的定位与结构化 IssueRecord。修正 MUST 通过同 Plan 安全重试、新 Plan 或新 Revision 完成，Agent 与用户审阅都不能关闭已知严重问题或修改验收规则。

#### Scenario: 缺字被定位
- **GIVEN** 一段中文文本使用缺失字形的字体
- **WHEN** 技术检查运行
- **THEN** 系统生成带 scene/对象、期望/实际与证据的 IssueRecord
- **AND** 严重项阻止交付，界面给出字体替代或修改入口

#### Scenario: Agent 不得豁免严重问题
- **GIVEN** 一个成片存在严重字幕溢出
- **WHEN** Agent 提议把该问题标记为通过以完成交付
- **THEN** 系统拒绝修改验收规则与关闭严重项
- **AND** 只有修改、符合政策的确认或重验后才能继续

### Requirement: 完整安装与运行资源口径
发布证据 SHALL 分别记录压缩安装包、实际安装总量、增量 Pack、模型/额外运行时与下载量，以及全进程树内存、冷/热启动、空闲与任务资源；不得以单个二进制大小代表整套系统。Base MUST 在无 3D/重型模型时可安装并完成 A/B；引入新可选能力 MUST 有真实任务收益、总体维护/部署成本与失败退出证据，否则不进入发布包。

#### Scenario: Base 无 3D 仍可安装成片
- **GIVEN** H0 环境未安装任何 3D/生成模型
- **WHEN** 用户安装 Base 并完成黄金 A/B
- **THEN** 系统记录完整安装与运行资源口径且成片通过相应验收
- **AND** 不以缺少可选包为由阻断 Base，也不宣称 GPU 加速

#### Scenario: 候选没有净收益不引入
- **GIVEN** 一个新几何或研究候选只有公开演示数据，未证明本任务收益与维护成本
- **WHEN** 发布评审考虑加入默认安装或依赖
- **THEN** 候选保持研究状态或仅借鉴思想，不进入 Base/D 默认依赖
- **AND** 记录未引入理由与保留证据

### Requirement: 来源与示意审阅
创作中的知识主张 SHALL 通过 SourceEvidenceRef/claim_id 追溯来源并区分 measured、sourced 与 illustrative；无依据声称“真实内部结构”的内容 MUST NOT 通过知识审阅，审阅界面 MUST 能定位页/段/时码，审查标记是否烧录必须由交付规则决定；用户接受成片不构成事实正确性的证明。

#### Scenario: 真实结构缺少证据
- **GIVEN** 成片声称展示真实芯片内部结构但只有生成图片或示意模型
- **WHEN** 内容审阅执行
- **THEN** 该主张被标为未核实或 illustrative 并阻止“已核实”结论
- **AND** 用户可将其改为明确示意或补充来源后重新审阅
