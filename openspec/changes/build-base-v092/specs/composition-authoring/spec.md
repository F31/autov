# Spec Delta

## Purpose

定义 Base 的唯一创作事实：Project/Goal/Revision、Composition IR、字段级权威、精确时间、命令与预演、可编辑性，以及模板/组件/数据/2.5D 的创作语义。

## ADDED Requirements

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
Composition IR SHALL 为顺序、自由放置、口播、字幕、Cue、组件覆盖与交付意图各指定唯一写入字段；主场景轨放置模式 MUST 是互斥的 Sequential 或 Free，Scene 不得保存可写顺序、placement_mode 或重复全局位置；切换模式 MUST 固化当前解析结果，无法表达的转换必须拒绝。

#### Scenario: 旧字段被显式拒绝或迁移
- **GIVEN** 一个含 Scene.order 或 placement_mode 的旧式 IR fixture
- **WHEN** 新 Schema 校验或迁移运行
- **THEN** 系统拒绝该输入或经显式迁移生成无冗余字段的新 IR
- **AND** 不静默保留两套顺序事实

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

### Requirement: 视觉页覆盖编辑
文档视觉页 SHALL 通过 Composition 命令添加保留原页面 Blob 与裁剪区域的覆盖层，支持矩形遮罩、可编辑文字或图片、区域放大、高亮与撤销；界面与报告 MUST 标明为覆盖编辑而非源对象恢复，不承诺复杂背景无痕删除。

#### Scenario: 覆盖编辑不修改原页面
- **GIVEN** 项目引用了一张 visual_only 的课件页
- **WHEN** 用户添加遮罩和文字覆盖
- **THEN** 系统创建新 Revision 保存覆盖层参数
- **AND** 原页面 Blob 与导入报告保持不变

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
