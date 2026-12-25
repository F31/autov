# Spec Delta

## Purpose

定义 Base 中内容的事实权属与入口：不可变资产/表示/血缘/权利、受控导入与文档损失报告、授权直链安全、保留清理，以及可追溯的最小知识条目。

## ADDED Requirements

### Requirement: 不可变内容与表示
Content SHALL 以 SourceAsset、MediaAsset、DatasetAsset、Artifact、Representation 与 AssetUsage 表达内容事实，Blob 一旦提交即不可变并以哈希标识；替换素材 MUST 显式 rebind，转码、Proxy 或生成结果 MUST NOT 覆盖原件，血缘记录 MUST 支持失效、追溯、许可审计与安全清理。

#### Scenario: 替换素材不改变历史
- **GIVEN** 一个 Revision 引用了某视频的原始 Blob
- **WHEN** 用户用另一个文件替换素材并提交新 Revision
- **THEN** 原 Blob 与历史 Revision 保持不变
- **AND** 新 Revision 明确引用新资产版本并记录替换关系

#### Scenario: Proxy 不能被用于正式高质量生产
- **GIVEN** 某视频只有用途为预览的 Proxy
- **WHEN** 正式 ProductionPlan 请求使用该素材输出交付规格
- **THEN** 编译器要求 Original 或合格 Mezzanine
- **AND** 不以 Proxy 冒充正式输入

### Requirement: 显式导入与文档内容提取报告
导入 SHALL 以 ImportSession 完成安全检查、类型识别、哈希、解析和必要表示登记，并产生 ImportReport；导入 MUST NOT 自动创建项目、Revision、分析或生产 Job。PPTX/PDF 仅作为内容来源：提取正文、标题/大纲层级、备注、页码/段落来源定位与未能提取的内容；MUST NOT 生成原页面视觉、逐页 visual_only/editable/mixed 标记或依赖 PDF/PPTX 页面渲染器。文档版式、字体、动画、图表/复杂对象与媒体不进入原生可编辑对象，未提取内容 MUST 明确报告为内容损失。

#### Scenario: 仅导入不启动生产
- **GIVEN** 用户导入一个 PPTX 文件
- **WHEN** 导入完成
- **THEN** 系统登记 SourceAsset、必要表示与 ImportReport
- **AND** 不创建项目、Revision、AgentRun 或生产 Job

#### Scenario: 本地媒体导入登记必要预览与格式报告
- **GIVEN** 用户选择一个大小在上限内且可解码的本地 PNG/JPEG 或 H.264 MP4 文件
- **WHEN** 本地导入完成
- **THEN** 系统登记 SourceAsset、Original 表示、必要的 Thumbnail 或 Proxy 与 ImportReport
- **AND** ImportSession 进入 ready，导入不创建项目或 Revision

#### Scenario: 本地损坏或超大文件不登记 ready 资产
- **GIVEN** 用户选择一个超过大小上限或内容损坏的本地文件
- **WHEN** 本地导入执行
- **THEN** ImportSession 记录失败，系统不登记 SourceAsset、表示或 ImportReport
- **AND** staging 临时内容被清理，且不创建项目或 Revision

#### Scenario: 类型化 CSV/JSON 数据快照登记
- **GIVEN** 用户选择带稳定键与列 Schema 的合法本地 CSV 或 JSON 数据
- **WHEN** 数据导入完成
- **THEN** 系统登记 DatasetAsset、数据快照与包含行数/列 Schema/来源的 ImportReport
- **AND** 导入不创建项目、Revision、AgentRun 或生产 Job

#### Scenario: CSV/JSON 异常行进入诊断而不静默丢弃
- **GIVEN** 数据包含缺失或重复稳定键、单位不一致或 NaN 值
- **WHEN** 数据导入校验
- **THEN** 导入以包含行号/列名的结构化诊断失败，不登记 DatasetAsset 或 ImportReport
- **AND** 不静默删除异常行或把异常行当作成功快照

#### Scenario: 文档内容提取保留层级与备注
- **GIVEN** 一份 PPTX 包含多级标题、正文、备注、SmartArt 与动画
- **WHEN** 用户导入文档内容并查看报告
- **THEN** 系统产出正文、标题/大纲层级、可定位到页/段落的来源与备注
- **AND** 不生成页面图片或 visual_only/editable/mixed 标记
- **AND** 未提取的版式、SmartArt、字体与动画列为内容损失，不宣称完整支持

### Requirement: 授权直链安全导入
用户主动输入的 HTTP/HTTPS 文件直链 SHALL 仅在确认下载目的与访问/使用权后，经受控 OperationPlan 下载、探测和登记；系统 MUST 拒绝非 HTTP(S)、私网/环回/链路本地/元数据地址、未授权重定向与 DNS rebinding，并在每次重定向和重连时复验目的地；失败、取消或超限 MUST NOT 登记 ready 资产，签名 URL 与凭据 MUST NOT 进入普通日志。

#### Scenario: 私网地址被拒绝
- **GIVEN** 用户提交一个最终解析到环回或私网地址的 URL
- **WHEN** 系统在授权前解析并验证目标
- **THEN** 导入以结构化安全错误拒绝
- **AND** 不发起下载，不创建 ready 资产或项目

#### Scenario: 下载失败不留下空壳资产
- **GIVEN** 一个已授权直链在下载中途超过大小上限或被取消
- **WHEN** Job 结束
- **THEN** 临时内容被清理，SourceAsset 不标记为 ready
- **AND** 用户可查看失败原因，且不自动创建 Revision

### Requirement: 权利、保留与清理
外部内容、字体、模板、模型与转换产物 SHALL 各有 RightsRecord；公开可访问、持有 URL 或用户上传 MUST NOT 自动等同于商用或分发权，未知保持未知。GC MUST 以活动 Job、未过期计划、历史 Revision、保留策略与用户锁定为根，先预览再清理；原件、已交付物与审计记录 MUST 按独立策略保留。

#### Scenario: 上传不自动提升商用权利
- **GIVEN** 用户上传了一份来源不明的图片
- **WHEN** 系统登记 RightsRecord
- **THEN** 商用、分发与署名状态保持 unknown
- **AND** 需要这些权利的计划或交付被阻断或要求确认

#### Scenario: 按用途检查权利并保持保守
- **GIVEN** 一个 RightsRecord 只确认访问与使用，商用/分发/署名仍为 unknown
- **WHEN** 系统检查商用、分发或署名用途
- **THEN** 这些用途被拒绝，未知值不会自动放行，包含旧布尔字段的 RightsRecord 被拒绝
- **AND** 署名用途还要求提供非空署名文本

#### Scenario: 清理不删除活动引用
- **GIVEN** 一个 Blob 被活动 Job 或用户锁定 Revision 引用
- **WHEN** 缓存清理任务运行
- **THEN** 该 Blob 不进入删除集合
- **AND** 清理结果只包含预览中列为可回收的不可变中间产物

#### Scenario: GC 根集覆盖活动执行与保留根
- **GIVEN** 内容被活动 Job、未过期计划、历史 Revision、用户锁定资产或已交付 Artifact 引用
- **WHEN** 系统生成 GC 预览
- **THEN** 这些引用内容不进入候选集合，用户锁定资产的全部表示也被保留
- **AND** 只有无根引用的 Artifact/Blob 进入候选，已交付 Artifact 作为独立保留根

#### Scenario: 清理先预览并绑定预览哈希
- **GIVEN** 系统已生成一个 GC 预览
- **WHEN** 根集或候选集合变化后仍用旧预览哈希执行清理
- **THEN** 执行被拒绝且不删除任何 Artifact、表示或 Blob
- **AND** 只有使用当前预览哈希执行时才删除候选，删除后保留根可继续读取

### Requirement: 素材库、项目引用与保留根
Base SHALL 以 asset_id 与不可变版本从工作区授权内容检索素材，同内容复用 Blob 仅限授权域内，内容相同不等于许可相同。项目 MUST 通过显式、幂等的项目资产引用登记 asset_id/不可变版本与用途；引用到项目 MUST 校验目标项目可写、来源许可、用途与可访问范围，项目私有资产 MUST NOT 被其他项目引用或经复制/恢复继承。项目复制、命名版本恢复与归档 MUST 保持独立引用与权限。草稿、提案、命名版本、项目资产引用、归档/回收站项目、有效计划、在途任务与已交付物 MUST 是保留根；移除单项目引用只减少本项目持有量，撤权 MUST 阻止新使用但保留历史只读与已交付记录。

#### Scenario: 同名不同内容与越权引用可区分
- **GIVEN** 资产库有两个同名但内容不同的资产，以及另一项目的私有资产
- **WHEN** 用户搜索并通过项目资产引用登记素材
- **THEN** 两个同名资产按 asset_id/版本区分，引用私有资产被拒绝
- **AND** 界面显示项目名与用途，仅登记授权引用；请求键重试返回同一引用，不同参数复用请求键被拒绝

#### Scenario: 删除单方引用不删除共享资产
- **GIVEN** 项目 A 与 B 都引用同一不可变 Blob
- **WHEN** A 移除自己的项目资产引用并运行 GC
- **THEN** A 的持有量减少，B 的独立引用仍可读取该资产，Blob 不进入删除候选
- **AND** 保留根与跨项目权限不被破坏

#### Scenario: 草稿与提案引用进入保留根
- **GIVEN** 某资产只被一个活动草稿或待处理提案引用
- **WHEN** 系统生成 GC 预览
- **THEN** 该资产与引用不被清理，候选从可回收集合排除
- **AND** 草稿被放弃、提案被取消或取代且确无其他根后，资产才可成为候选

#### Scenario: 撤权后阻止新使用
- **GIVEN** 某素材的访问权被撤销但历史 Revision 仍引用其已采用内容
- **WHEN** 撤权后新的草稿、候选/命令或生产计划尝试引用该素材，或另一项目尝试新增引用
- **THEN** 新使用被拒绝并提示受影响位置，历史只读与已交付记录保留
- **AND** 不因缓存或跨项目去重绕过许可限制

### Requirement: 可追溯的最小知识条目
Content SHALL 为授权知识文档维护可重建索引的 KnowledgeEntry，记录来源、版本、定位、权利、状态与适用范围；查询 MUST 先按工作区/项目权限过滤，并支持标签、关键词或直接引用检索，撤销、过期或无权限条目不得作为有效依据。

#### Scenario: 检索返回可核对出处
- **GIVEN** 项目中有带页码来源的授权技术资料
- **WHEN** Agent 按术语检索知识
- **THEN** 返回引用包含来源、版本与页/段定位
- **AND** 未授权项目或已撤销条目不出现在结果中

#### Scenario: 项目知识隔离与可信撤销
- **GIVEN** 工作区与项目 A、项目 B 分别登记了带中文关键词的知识条目
- **WHEN** 项目 A 检索知识或访问项目 B 的条目
- **THEN** 项目 A 只召回工作区条目与项目 A 条目，跨项目读取与撤销被拒绝
- **AND** 知识登记与撤销只接受可信本地确认渠道，登记条目状态为 reviewed

#### Scenario: 知识检索索引可重建
- **GIVEN** 已登记知识条目的派生检索索引缺失或损坏
- **WHEN** 系统重建知识索引
- **THEN** 固定中文术语的检索重新返回对应条目与其来源/定位
- **AND** 已撤销或过期条目仍不进入有效检索结果
