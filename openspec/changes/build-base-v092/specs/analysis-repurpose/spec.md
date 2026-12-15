# Spec Delta

## Purpose

定义 Base 的分析产物、可解释的剪辑候选、基础取景与长视频分段处理，使黄金 B 的候选可回溯、可恢复且不覆盖已采用的创作决定。

## ADDED Requirements

### Requirement: 分析产物只产生候选
Analysis SHALL 产生 TranscriptArtifact、ContentOutline、ClipCandidateSet、ReframePlan、VisualTagSet 与 PublishMetadataDraft 等候选或分析产物；候选 MUST 绑定源资产版本、分析版本、时间范围和转录 Cue，并保留评分理由与审阅状态；分析 MUST NOT 直接创建 SourceClip、修改 Composition 或启动生产，采用必须由命令创建新 Revision。

#### Scenario: 采用候选进入 Revision
- **GIVEN** 一个剪辑候选处于 pending 状态
- **WHEN** 用户在预览后确认采用
- **THEN** 系统通过创作命令创建 SourceClip 与新 Revision
- **AND** 候选的分数、理由与来源保持可追溯

#### Scenario: 分析不自动出片
- **GIVEN** 一次分析产生若干候选
- **WHEN** 分析 Job 成功完成
- **THEN** 不创建生产 Job 或交付物
- **AND** 未采用的候选不出现在正式生产图中

### Requirement: 作者字幕优先与真实候选
长视频分析 MUST 优先使用用户提供或已授权作者字幕，并支持从 SRT/VTT、用户标记、章节或静音与时间窗生成基础候选；自动 ASR/对齐仅在 Speech S 已验收并启用时可用，缺少可用字幕或语音能力时 MUST 明确报告限制，不得把手工选择伪装为智能候选，也不得伪造自动转录。

#### Scenario: 无字幕且未启用 ASR
- **GIVEN** 导入的长视频没有作者字幕，Speech ASR 未启用
- **WHEN** 用户请求自动候选
- **THEN** 系统报告缺少字幕/转录输入而不生成虚构转录
- **AND** 用户可导入字幕后重新运行时仍可走智能候选路径

#### Scenario: 作者字幕驱动智能候选
- **GIVEN** 一段长课程带有作者 SRT 字幕
- **WHEN** 分析执行
- **THEN** 系统产生带完整语义边界、时间码与理由的候选
- **AND** 候选可通过字幕回溯到源视频

### Requirement: 分段检查点与失效管理
对长视频的分析 MUST 按时间码分块并使用受控重叠语境，保存已处理范围与检查点，输出 coverage、partial/final 与可恢复进度；全局完成后 MUST 跨块合并、去重与排序。源版本或字幕修订变化时旧候选 MUST 标为 stale，已采用内容 MUST NOT 被后续分析覆盖，保留旧候选时须要求复核。

#### Scenario: 中断后恢复分段分析
- **GIVEN** 长视频分析处理到一半时 Worker 退出
- **WHEN** Job 在新 attempt 恢复
- **THEN** 系统复用校验通过的分块检查点并继续未处理范围
- **AND** 输出标明暂定候选与最终覆盖状态

#### Scenario: 字幕修订使候选过期
- **GIVEN** 某候选基于旧字幕版本生成
- **WHEN** 用户修订源字幕并重新分析
- **THEN** 旧候选被标为 stale 并关联原分析版本
- **AND** 用户选择继续使用旧候选时系统要求复核

### Requirement: 基础取景与多画幅复用
Base SHALL 支持按画面类型（人物、屏幕、课件、无人画面）进行手工或基础预设取景，并让 16:9 与 9:16 输出共享同一分析结果；自动跟踪、词级字幕与高级构图策略 MUST NOT 在 Base 宣称可用。不同画幅 MUST 分别校验关键内容不被遮挡，交付变体独立重试。

#### Scenario: 同一分析生成横竖两版
- **GIVEN** 一个含人物与课件的横屏长视频已完成分析
- **WHEN** 用户要求 9:16 与 16:9 两个变体
- **THEN** 系统复用分析与转录结果，并分别应用已确认的取景与安全区
- **AND** 两个交付变体独立生成、独立验证

#### Scenario: 关键屏幕内容被裁切
- **GIVEN** 9:16 取景预设把演示屏幕关键区域裁到画外
- **WHEN** 用户预览该变体
- **THEN** 系统提示受影响区域并允许手工调整取景
- **AND** 不静默接受遮挡后仍宣称合格
