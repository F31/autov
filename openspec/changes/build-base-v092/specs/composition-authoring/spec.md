# Spec Delta

## Purpose

定义 Base 的唯一创作事实：Project/Goal/Revision、Composition IR、字段级权威、精确时间、命令与预演、可编辑性，以及模板/组件/数据/2.5D 的创作语义。

## ADDED Requirements

### Requirement: 视频目标元数据 CAS 更新
Project SHALL provide an `UpdateProjectGoal` HostRequest that updates the project's `VideoGoalSpec` using `expected_metadata_version` CAS, without creating a Revision or changing Composition, `aggregate_version` or the head revision. `VideoGoalSpec` SHALL accept optional `target_duration`, `audience`, `style`, `narration_enabled` and `subtitle_enabled` fields; every optional field MUST round-trip when set and remain unset when omitted.

#### Scenario: 目标更新不改变 Revision
- **GIVEN** 一个 project 的 metadata_version 为 1、head Revision 为 r11
- **WHEN** 客户端以 expected_metadata_version=1 调用 UpdateProjectGoal，提供合法的扩展目标
- **THEN** Host 返回新 goal、metadata_version=2，aggregate_version 和 head Revision 保持原值
- **AND** 既有 Revision r11 及其 Composition 仍不可变可读

#### Scenario: 过期 metadata_version 拒绝覆盖
- **GIVEN** 另一个客户端已经把项目 metadata_version 更新为 2
- **WHEN** 客户端仍以 expected_metadata_version=1 提交 UpdateProjectGoal
- **THEN** Host 返回 project_metadata_conflict，并且不修改 goal 或任何项目 metadata

#### Scenario: 非法目标被拒绝
- **GIVEN** 目标标题为空、帧率/画布尺寸非法，或 target_duration 不是正时长
- **WHEN** 客户端提交 UpdateProjectGoal
- **THEN** Host 返回 validation_failed，且不修改 goal 或 metadata_version

#### Scenario: 非可写项目不能更新目标
- **GIVEN** 项目处于 archived 或 recycled 状态
- **WHEN** 客户端尝试 UpdateProjectGoal
- **THEN** Host 按既有项目只读约束拒绝更新，不修改 goal

### Requirement: Resolved Timeline 只读合同
Host SHALL provide read-only `ResolveTimeline` scoped by workspace, project, actor and optional revision (default head). Response SHALL include revision_id, total_duration, primary placements/gaps, and real track clips with stable ids, source, start, end and duration. It MUST be computed on demand, MUST NOT mutate a Revision, and MUST NOT invent absent audio/caption clips. Callers MUST NOT use it as writable.

#### Scenario: 主场景轨解析包含 gap 与 track clips
- **GIVEN** 一个 Revision 的 sequential primary placement 为 4s + 2s gap + 6s，且 audio track 有真实的 10s–14s clip
- **WHEN** 客户端请求 ResolveTimeline（省略 revision_id）
- **THEN** 响应的 placements 为 0–4s 与 6–12s，gaps 为 after_scene 开始的 2s gap，track clip 保留 stable item_id/source/start/end/duration
- **AND** total_duration 覆盖 primary 与 track clip 的最大结束时间 14s
- **AND** 不创建或修改 Revision

#### Scenario: 指定 revision 与作用域失败
- **GIVEN** 客户端指定该 project 的某个真实 revision_id
- **WHEN** 请求 ResolveTimeline
- **THEN** Host 返回该 revision 的只读解析结果；workspace 不匹配时返回 workspace_mismatch，其他项目/缺失 revision 被拒绝

### Requirement: 时间轴前端消费 Host 解析结果
前端 SHALL call ResolveTimeline for the current project revision. It MUST NOT recompute placement, gap or authoritative start/duration from Composition. It MUST show loading or localized error+retry until ready, reuse the result for the same project+revision, ignore stale responses, and clear on project switch.

#### Scenario: 时间轴前端不重复解析权威时间
- **GIVEN** 前端进入时间轴视图
- **THEN** 它调用 ResolveTimeline 并只在 ready 后把 placements/gaps/tracks 格式化为显示行
- **AND** 请求中/失败时显示 loading 或本地化错误与重试，不退回本地 placement/gap 计算
- **AND** 同一 project+revision 的重复渲染复用结果，迟到响应不覆盖较新的 revision，切换项目清空结果

### Requirement: 时间轴片段时点命令
CompositionCommand SHALL include `SetTrackItemTiming { track_id, item_id, start, duration }` to change an existing non-primary track item's placement time. It MUST require project-root preview targets, reject locked tracks, missing items and non-positive duration, and leave source_range and the previous Revision unchanged.

#### Scenario: 时间轴片段移动裁切生成新 Revision
- **GIVEN** 一个 audio track item 为 start=0s、duration=2s
- **WHEN** 预览并采用 SetTrackItemTiming start=1.5s、duration=2.25s（target project_root）
- **THEN** 新 Revision 的该 item 时间变为 1000 分秒基准的 1500ms/2250ms，changed_objects 含该 track_item
- **AND** 上一 Revision 的该 item 仍为原时间，source_range 不变

#### Scenario: 锁定或非法片段时间拒绝
- **GIVEN** 轨道 locked=true，或 duration<=0，或 track/item 缺失
- **WHEN** 应用 SetTrackItemTiming
- **THEN** 返回 validation_failed/not_found，且不产生部分修改

### Requirement: 时间轴素材范围命令
CompositionCommand SHALL include `SetTrackItemSourceRange { track_id, item_id, source_range: Option<TimeInterval> }`. Some SHALL set a non-empty half-open source interval; None SHALL clear it. It MUST require project-root preview target, reject locked tracks and missing items, and leave previous Revision and item timing unchanged.

#### Scenario: 设置与清除素材裁切范围
- **GIVEN** 一个 audio track item 的 source_range 未设置
- **WHEN** 以 project_root target 预览并采用 SetTrackItemSourceRange [0.5s,2s)
- **THEN** 新 Revision 的 source_range 为 start=500/1/1000、end=2000/1/1000，item start/duration 与旧 Revision 不变
- **AND** 以 source_range=None 预览采用后该 range 清空

#### Scenario: 裁切非法范围或锁定轨道拒绝
- **GIVEN** source_range 的 start>=end，或轨道 locked=true，或 track/item 缺失
- **WHEN** 应用 SetTrackItemSourceRange
- **THEN** 返回 validation_failed/not_found，且不产生部分修改

### Requirement: 时间轴轨道属性命令
CompositionCommand SHALL include `SetTrackFlags { track_id, muted, locked }` to update both boolean flags on the primary or an existing track. It MUST require project-root preview target, MUST be allowed on a locked track so it can be unlocked, and MUST NOT alter any track item.

#### Scenario: 静音锁定与解锁
- **GIVEN** 一个 audio track muted=false、locked=false
- **WHEN** 预览并采用 SetTrackFlags muted=true、locked=true
- **THEN** 新 Revision 的 track 两 flags 均为 true，items 与旧 Revision 不变
- **AND** 对该 locked track 再采用 SetTrackFlags muted=true、locked=false 可以解锁

#### Scenario: 不存在轨道或作用域不符
- **GIVEN** project_root target 的 track_id 不存在，或 preview target 不是 project_root
- **WHEN** 预览或应用 SetTrackFlags
- **THEN** 返回 not_found / validation_failed，不产生部分修改

### Requirement: 时间轴轨道增删命令
CompositionCommand SHALL include `AddTrack { track }` and `RemoveTrack { track_id }`. Add SHALL reject duplicate track ids; Remove SHALL reject missing or locked tracks. Both MUST require project-root preview targets and MUST leave prior Revisions unchanged; new tracks start as real Composition track facts, not UI-only rows.

#### Scenario: 添加空字幕轨与删除
- **GIVEN** 一个 Composition 只有 primary track，没有非 primary track
- **WHEN** 以 project_root 预览并采用 AddTrack {id:"caption-track",kind:"caption",items:[]}
- **THEN** 新 Revision 的 tracks 包含该 caption track，旧 Revision 仍无该 track
- **AND** 再以 RemoveTrack 删除它后新 Revision 不再含该 track

#### Scenario: 重复 ID、缺失与锁定拒绝
- **GIVEN** 已存在同 id 的 track，或 RemoveTrack 的 id 缺失/对应 locked track
- **WHEN** 应用对应命令
- **THEN** 分别返回 already_exists、not_found 或 validation_failed，且不产生部分修改

### Requirement: 时间轴轨道片段绑定命令
CompositionCommand SHALL include `AddTrackItem { track_id, item }` to add a TrackItem to an existing non-primary track. It MUST reject locked tracks, missing tracks, duplicate item ids and non-positive durations, MUST require project-root preview targets, and AssetRef items MUST pass existing project asset usability checks. Prior Revisions MUST remain unchanged.

#### Scenario: 绑定真实素材为轨道片段
- **GIVEN** 一个已存在空 audio track 且项目有可用的 asset reference
- **WHEN** 以 project_root target 预览并采用含该 AssetRef、0–5s 的 AddTrackItem
- **THEN** 新 Revision 的 track.items 含该 item 且 changed_objects 记 track_item，旧 Revision 不变

#### Scenario: 绑定被锁轨或非法数据拒绝
- **GIVEN** 轨道 locked=true，或重复 item id，或 start/duration 非法，或 track 缺失/AssetRef 无权限
- **WHEN** 应用 AddTrackItem
- **THEN** 返回 validation_failed/already_exists/not_found 或既有资产权限错误，且不产生部分修改

### Requirement: 时间轴轨道片段移除命令
CompositionCommand SHALL include `RemoveTrackItem { track_id, item_id }`. It SHALL remove only the matching item from an existing non-primary track, MUST reject locked tracks or missing tracks/items, MUST require project-root preview targets, and MUST leave other items and prior Revisions unchanged.

#### Scenario: 移除真实轨道片段
- **GIVEN** audio track 含 clip item
- **WHEN** 以 project_root target 预览并采用 RemoveTrackItem 的 track_id/item_id
- **THEN** 新 Revision 的该 track.items 不再含此 item，其他轨道/items 与旧 Revision 不变

#### Scenario: 移除被锁轨或不存在的目标拒绝
- **GIVEN** 轨道 locked=true，或 track_id/item_id 不存在
- **WHEN** 应用 RemoveTrackItem
- **THEN** 返回 validation_failed 或 not_found，且不产生部分修改

### Requirement: 组件实例移除命令
CompositionCommand SHALL include `RemoveComponentInstance { instance_id }` for reversing an InstantiateComponent. It MUST remove only an existing component instance, reject missing or manually locked instances, bind only to project_root / its instance / its scene targets, and leave prior Revisions unchanged.

#### Scenario: 移除实例恢复实例化前状态
- **GIVEN** 一个已实例化且未锁定的 ComponentInstance
- **WHEN** 以 project_root 预览并采用 RemoveComponentInstance 的 instance_id
- **THEN** 新 Revision 的 components 不再含该实例，旧 Revision 保留

#### Scenario: 移除实例的缺失与锁定拒绝
- **GIVEN** instance_id 不存在，或实例被 manual lock 引用
- **WHEN** 应用 RemoveComponentInstance
- **THEN** 返回 not_found 或 validation_failed，且不产生部分修改

### Requirement: 可逆编辑的撤销与重做
The workbench SHALL provide toolbar and keyboard Undo/Redo for reversible edits. Each action MUST replay inverse/forward commands through PreviewChange and AdoptProposal with the current base revision, creating a new Revision without deleting history. History hints are client-local, persist per workspace/actor/project, are discarded on invalid data/revision mismatch or unsupported adopted changes, and MUST NOT intercept text-input undo.

#### Scenario: 撤销并重做一次时间轴时点修改
- **GIVEN** 一个已采用的 set_track_item_timing 修改（RevN → RevN+1），且当前连接的是 RevN+1
- **WHEN** 点击撤销并以 RevN+1 为 base 预览、采用其逆命令
- **THEN** 创建含先前 start/duration 的 RevN+2，旧 Revision 保留；重做再创建含新时点的 RevN+3，且工具条禁用/启用状态与 revision 同步，UI 草稿字段从新加载的 Revision 重同步
- **AND** 时间轴可逆集合为 set_track_item_timing、set_track_item_source_range、set_track_flags、add_track、remove_track、add_track_item、remove_track_item；场景/图层/动画可逆集合为 set_layer_text、set_scene_duration(fixed)、add_layer、remove_layer、set_layer_opacity、set_layer_transform、set_layer_asset、add_animation、remove_animation、set_primary_placement、set_canvas、add_manual_lock、remove_manual_lock、add_scene(sequential batch)、remove_scene(fixed，含 layers/animations 完整恢复)
- **AND** 组件属性可逆集合为 set_component_slot（仅旧值存在时）、set_component_data_ref、set_component_override、clear_component_override、set_component_style_override、clear_component_style_override、set_component_animation_intent、clear_component_animation_intent；InstantiateComponent 逆为 RemoveComponentInstance，DetachComponent 无安全逆命令，必须返回 null

#### Scenario: 不可逆操作与漂移阻止错误撤销
- **GIVEN** 最近一次 adopt 的命令没有已知逆操作，或当前 Revision 与栈顶记录的期望 Revision 不同
- **WHEN** 用户尝试撤销/重做
- **THEN** 前一情况清空 undo/redo 栈，后一情况按钮禁用，不向旧 base 发送命令，也不自动改历史

#### Scenario: 键盘快捷键不抢占文本输入撤销
- **GIVEN** undo/redo 栈有可用项且焦点在非可编辑区域
- **WHEN** 按下 Ctrl/Cmd+Z、Ctrl/Cmd+Shift+Z 或 Ctrl+Y
- **THEN** 分别触发工具栏同样的 undoLast/redoLast；焦点在 input、textarea、select 或 contenteditable 时不得 preventDefault，保留原生文本撤销

#### Scenario: 重启只在 Revision 匹配时恢复历史提示
- **GIVEN** 当前 head Revision 为 rN，且本地保存的 undo/redo 栈顶 afterRevisionId 为 rN
- **WHEN** 应用重启并重新加载该项目
- **THEN** 顶部 Undo/Redo 按保存的栈恢复可用状态，点击后仍通过 PreviewChange/AdoptProposal 生成新 Revision
- **AND** 若当前 head 与保存栈顶不匹配或数据无效，则丢弃保存的提示并禁用，不向旧 base 发送命令

### Requirement: Revision 单写与原子命令
Project SHALL 唯一持有 Project、VideoGoalSpec、Revision 与分支头；创作修改 MUST 经 composition 纯命令批次，在同一事务中验证 base_revision、权限、Schema 与不变量，写入完整 IR 快照、CAS 更新 head 并记录幂等结果；批次要么全部生效要么全部失败，撤销/重做 MUST 创建新 Revision 而不删除历史。

#### Scenario: 并发提交发生 CAS 冲突
- **GIVEN** 两个客户端都以 Revision r1 为基准修改同一场景
- **WHEN** 第一个提交成功而第二个随后提交
- **THEN** 第二个返回 revision_conflict 且不写入任何部分修改
- **AND** 客户端保留其草案以供重放或显式分支

#### Scenario: 撤销是新增修订
- **GIVEN** 当前 head 为 r3，用户撤销 r3 中的一次修改
- **WHEN** 撤销命令提交
- **THEN** 系统创建 r4，其内容等价于撤销后的状态
- **AND** r3 及其历史仍然可读、可追溯

### Requirement: 单一权威字段与互斥模式
Composition IR SHALL 为顺序、自由放置、口播、字幕、Cue、组件覆盖与交付意图各指定唯一写入字段；主场景轨放置模式 MUST 是互斥的 Sequential 或 Free，Scene 不得保存可写顺序、placement_mode 或重复全局位置；切换模式 MUST 固化当前解析结果，无法表达的转换必须拒绝。当前 V0.9.6 基线 Schema MUST 是唯一活跃合同，旧字段与逐版本兼容 MUST NOT 作为运行时长期路径。

#### Scenario: 当前基线拒绝旧式冗余字段
- **GIVEN** 一个含 Scene.order 或 placement_mode 的旧式 IR fixture
- **WHEN** 当前 V0.9.6 基线 Schema 校验或一次性离线迁移运行
- **THEN** 运行时直接拒绝该输入，离线迁移只能生成无冗余字段的新 IR 或保留只读原件
- **AND** 不保留逐版本运行时兼容分支，不静默保留两套顺序事实

#### Scenario: 自由模式转顺序模式存在不可表达差异
- **GIVEN** 自由轨道上的 Scene 存在重叠或间隙
- **WHEN** 用户请求切换为顺序模式
- **THEN** 系统展示无法保留的差异并拒绝静默转换
- **AND** 只有用户确认或可表达时才生成新 Revision

### Requirement: 精确时间与手工锁
时间 MUST 使用整数 Tick 与有理 Timebase，区间为半开 `[start,end)`；场景内动画用局部时间，轨道放置用全局时间，同一属性同一时间域不得双写；固定时长优先于自动建议，手工锁 MUST NOT 被 AI 或模式转换覆盖，冲突必须结构化报告而不是静默截断。

#### Scenario: 口播超出固定场景时长
- **GIVEN** 场景锁定为 5 秒而实际旁白为 6 秒
- **WHEN** 时间求解器运行
- **THEN** 返回 timeline_constraint_violation 并指出受影响对象
- **AND** 不截断旁白、不自动压低手工锁

### Requirement: 投影联动与修改预演
Scene、Timeline、Storyboard 与 Script 视图 SHALL 是同一 Revision 的只读投影并通过稳定 ID 关联；拖拽先形成 UI 草稿、提交时生成同一命令；preview_commands MUST 在纯计算中返回受影响对象、时序冲突、过期 Cue、可能复用段与最终编码要求，且不得写入项目或执行收费操作。

#### Scenario: 预演基于旧版本失效
- **GIVEN** 用户基于 r2 获取了预演结果
- **WHEN** head 已变为 r3 后用户仍尝试采用该预演
- **THEN** 提交校验 base_revision 与命令摘要并返回 stale 冲突
- **AND** 不把过期预演当作已确认影响

#### Scenario: AI 修改不越过手工锁
- **GIVEN** 某字幕的时间和某对象的不透明度已手工锁定
- **WHEN** Agent 提出修改这些属性的命令
- **THEN** 命令预演标记受影响对象并拒绝或要求显式解锁
- **AND** 其他未锁定场景可正常提出局部修改

### Requirement: 草稿、提案与命名版本
Project SHALL 唯一持有 EditingDraft、ProposalRecord 与 NamedVersion：草稿按工作区/项目/作者/类别/目标与 base_revision 保存，使用 draft_seq 条件写入，保存请求以 request_key 幂等且同键重试返回原回执，只有事务提交回执后显示已保存；载荷 MUST 限制类型/大小并拒绝可执行代码、原始凭证与任意本地路径，保存失败 MUST 保留调用方输入和旧稿；提案绑定输入草稿序号/摘要、目标与 base_revision，处置为 pending/adopted/dismissed/superseded，取消提案 MUST NOT 删除手稿；preview_change MUST 只登记候选而不创建 Revision；采用 MUST 在同一 UoW 复验 base/head、目标、锁与输入草稿序号/摘要，只创建一个 Revision，只消费匹配草稿，失败全部回滚，同键重试返回原结果；命名版本只引用不可变 Revision，不包含未采用草稿。三者 MUST NOT 成为正式生产输入。

#### Scenario: 草稿回执与并发冲突
- **GIVEN** 两个窗口同时编辑同一工作区、项目、作者、目标和类别的草稿
- **WHEN** 二者以同一 base_revision 和相同 draft_seq 写入
- **THEN** 只有一个写入成功并获得新增序号的回执，另一个返回 draft_conflict 并保留本地输入
- **AND** 保存失败或迟到回执不覆盖较新输入，界面不显示已保存

#### Scenario: 重启恢复与同键重试
- **GIVEN** A 项目已保存含中文、表情和空字段的草稿，B 项目另有独立草稿
- **WHEN** 应用重启后按同工作区/项目/作者/目标读取，或用原 request_key 重试保存
- **THEN** A 草稿恢复原内容、序号、目标和基版本，B 项目不出现 A 的内容
- **AND** 同键重试返回相同回执，不新增序号、修订或草稿

#### Scenario: 不安全载荷与缺失目标被拒绝
- **GIVEN** 草稿载荷包含可执行代码、原始凭证、绝对本地路径或超限内容，或目标不存在于 base_revision
- **WHEN** 客户端提交保存
- **THEN** 系统返回验证失败或 target_missing，不写入新草稿，旧稿与调用方输入保持不变
- **AND** 恢复代理不能把不安全内容当作可执行计划或正式生产输入

#### Scenario: 陈旧或锁定目标拒绝采用
- **GIVEN** 一个提案基于 r2、输入草稿序号 3，随后目标被锁定、head 前进到 r3，或输入草稿序号前进到 4
- **WHEN** 客户端调用 adopt_proposal
- **THEN** 系统返回 stale_proposal、target_locked 或 target_missing 的结构化拒绝
- **AND** 草稿和候选保持可取回，必须重新预演或重新选择目标

#### Scenario: 采用只消费匹配草稿
- **GIVEN** 一个提案消费草稿序列 5，同一项目还有无关草稿序列 6
- **WHEN** 采用候选成功
- **THEN** 系统只创建一个新 Revision 并只移除序号 5 的草稿，序列 6 保留
- **AND** 同键重试返回原 Revision，不新增修订或重复清理草稿

#### Scenario: 取消候选保留手稿并取代依赖它的待处理提案
- **GIVEN** 同一输入草稿存在多个待处理候选和另一份未匹配手稿
- **WHEN** 一个候选被显式取消，随后另一个候选被采用并消费匹配草稿
- **THEN** 取消的候选处置为 dismissed，采用的候选为 adopted，依赖已消费草稿的其他待处理候选为 superseded
- **AND** 未匹配手稿仍可取回，取消候选不创建 Revision 或生产输入

#### Scenario: 命名版本恢复为独立副本
- **GIVEN** 项目已有命名版本 V1，随后继续编辑到 r5 并保留了草稿与交付
- **WHEN** 用户从 V1 恢复为新项目
- **THEN** 新项目以 V1 的已采用内容为初始 Revision，原项目、草稿和交付保持不变
- **AND** 新项目不继承来源的未采用草稿、运行任务、审批、费用授权、验收或交付记录

### Requirement: 项目生命周期与版本恢复
Project SHALL 管理 active/archived/recycled 状态与独立 metadata_version；改名、归档、移入回收站与恢复 MUST 以 expected metadata_version 条件写入且不得推进 Composition aggregate_version。复制、从命名版本恢复与从项目备份恢复 MUST 记录来源项目/Revision 关系。归档或回收站 MUST 阻止新的项目写入与生产，在途任务按原授权继续；回收前 MUST 检查活动任务与未知远端状态，存在时拒绝并保留数据；恢复 MUST 重新校验权限、引用与外部文件。复制或恢复 MUST NOT 继承来源项目的未采用草稿（显式选择除外）、运行任务、审批、费用授权、验收或交付记录。

#### Scenario: 复制项目生成独立引用
- **GIVEN** 项目 A 有一个已采用 Revision r3、草稿、运行中任务与已交付记录
- **WHEN** 用户复制项目 A 的 r3 创建项目 B
- **THEN** 项目 B 以 r3 内容为初始 Revision 并建立独立引用，记录来源项目/Revision 关系，原项目与交付不变
- **AND** B 不附带 A 的草稿、审批、Job、验收或交付记录

#### Scenario: 归档只读与回收站恢复
- **GIVEN** 项目 A 有草稿与按原授权运行中的任务
- **WHEN** 用户归档或移入回收站
- **THEN** 归档后新的手工编辑与生产被拒绝，在途任务仍可完成；存在活动任务或未知远端时移入回收站被拒绝且数据保留
- **AND** 恢复时重新校验项目权限、引用与外部文件，不自动联网补齐缺失内容

#### Scenario: 项目元数据版本独立于 Revision
- **GIVEN** 项目当前 metadata_version 为 2、head aggregate_version 为 5
- **WHEN** 用户以 expected 2 改名并成功，或提交先后的状态变更
- **THEN** 只有 metadata_version 递增为 3，Composition aggregate_version 与 head Revision 保持不变
- **AND** 以过期 expected metadata_version 提交的改名/状态变更返回 project_metadata_conflict

### Requirement: 有限语义目标寻址
Composition 查询 SHALL 仅支持显式存在的对象 ID、组件 stable_subobject_ids、ModelManifest part_id/anchor_id 及作用域内已声明 Slot/Group/Role 语义键，绑定固定 Revision、scope 与模型/Pack 版本；单对象命令 MUST 唯一命中，多选必须合同许可并预演。空、歧义、越权、锁定、过期或不支持的目标 MUST 结构化拒绝，机器匹配成功不得改变权限或成为结构真实性的证明。

#### Scenario: 语义键解析后仍提交具体 ID
- **GIVEN** 一个审核组件声明 slot=title 且当前 Revision 解析到 layer_17
- **WHEN** Agent 与用户分别发起标题颜色修改
- **THEN** 两侧先解析到同一稳定 ID，再提交同一原子命令并经过 CAS 与预演
- **AND** IR 不保存第二份可写目标结果

#### Scenario: 歧义或换版映射缺口被拒绝
- **GIVEN** 查询命中多个对象，或模型换版后旧部件 ID 无法证明为同一对象
- **WHEN** 用户或 Agent 请求单对象修改
- **THEN** 系统返回结构化歧义或映射缺口并保留旧 Revision/Plan
- **AND** 不猜测对象、不把旧 ID 分配给不同对象，也不在 Worker 中动态解析

### Requirement: 可编辑性合同
每个场景或对象 SHALL 声明可执行操作集合与 E1/E2/E3 可编辑性；已采用生成媒体的固定像素为 E3、再生成配方为 E2；从 E1/E2 退化为仅 E3 等语义退化 MUST 经确认并创建新 Revision；Detach、升级与迁移 MUST 展示损失，历史 Revision 保持原解释。

#### Scenario: Detach 组件前展示损失
- **GIVEN** 一个参数化组件实例拥有稳定子对象与人工覆盖
- **WHEN** 用户请求 Detach
- **THEN** 系统预览将转为原生对象的内容、丢失的参数关系与不可恢复项
- **AND** 只有确认后才以新 Revision 提交，旧修订仍可重新展开

### Requirement: 原生画面视觉覆盖编辑
原生 Scene/Layer、图片或视频帧的视觉覆盖 SHALL 通过 Composition 命令添加独立覆盖层，支持裁剪/遮罩、可编辑文字或图片、区域放大、高亮与撤销；不依赖文档页面视觉导入，不改变底层场景、图片或视频 Representation；界面与报告 MUST 标明为覆盖编辑而非源对象恢复。

#### Scenario: 覆盖编辑不修改底层素材
- **GIVEN** 项目中的一个原生 Scene 引用了背景图片或视频帧
- **WHEN** 用户添加裁剪、遮罩和文字覆盖
- **THEN** 系统创建新 Revision 保存覆盖层参数
- **AND** 底层 Scene、图片或视频 Representation 的内容哈希保持不变

### Requirement: 创作包、数据组件与 2.5D
Template、Brand、Component 与 ScenarioKit 包 MUST 版本化并带哈希、Slot Schema、许可与允许特性；实例覆盖与数据快照由 Revision 持有，升级须 diff 与显式采用。数据组件 MUST 使用类型化数据快照与稳定键，并对缺失、重复、单位、NaN 返回诊断；2.5D MUST 复用主 2D Renderer 并标明示意，不得声称真实深度或通过 3D 门禁。

#### Scenario: 数据更新保留稳定键
- **GIVEN** 一个图表组件绑定带产品 ID 的 CSV 数据
- **WHEN** 新数据版本缺少一行或出现重复键
- **THEN** 系统报告行级诊断并保留可解释的绑定结果
- **AND** 不静默伪造缺失值或改写单位

#### Scenario: 无三维包时 2.5D 仍可成片
- **GIVEN** 系统未安装任何真实三维 Provider
- **WHEN** 用户使用等距板卡或叠层组件出片
- **THEN** 主 2D Renderer 完成渲染并在界面标明示意
- **AND** 该成片不被记为真实 3D 或黄金 C 通过

### Requirement: 受限 DSL 不是第二事实
高层创作 DSL 仅用于提案，处理链 MUST 为 Parse、Schema/权限/引用/时间校验、CompositionCommand[]、CAS 提交 Revision；未采用提案只作为 AgentRun 诊断，不能被生产编译读取；非法输入返回 JSON pointer 与修复建议且批次不部分提交。

#### Scenario: DSL 引用未解决 Cue
- **GIVEN** 一个 DSL 提案引用尚不存在的 cue_id
- **WHEN** 系统解析并校验提案
- **THEN** 提交被完整拒绝并返回具体指针与错误
- **AND** 不生成部分场景或隐式创建 Cue
