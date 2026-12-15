# Spec Delta

## Purpose

定义可独立启用的 Speech 语音增强配置：中文 TTS 与 ASR/句段对齐如何作为受控准备能力产生真实音频、转录、字幕与 Cue，并可授权、取消、恢复与独立验收。

## ADDED Requirements

### Requirement: 语音能力独立启用
TTS 与 ASR/对齐 MUST 作为两个可分别启用、分别验收的子能力；未启用或失败的任一子能力 MUST NOT 阻塞 Base 的导入旁白/作者字幕路径，也 MUST NOT 产生新的 Agent Runtime、Job 系统或项目数据库。发布清单 MUST 分别标记 S01、S02 的真实通过状态。
#### Scenario: 只启用 TTS
- **GIVEN** 用户只安装并启用了 TTS，ASR 未启用
- **WHEN** 用户导入无字幕视频并请求长转短
- **THEN** 系统提供手工标记或作者字幕后处理路径，并明确报告 ASR 不可用
- **AND** 不宣称已支持自动转录或完整自动语音配置

#### Scenario: 语音服务不可用
- **GIVEN** 已配置的语音服务离线
- **WHEN** 用户打开 Base 向导
- **THEN** 导入音频/字幕与手工编辑仍可用
- **AND** AI 语音入口显示不可用与恢复方式，不阻塞成片

### Requirement: 中文 TTS 真实时长与采用
TTS Provider SHALL 在受控授权下生成 supports 指定语言/音色/速率的真实音频，候选必须先试听并可局部重生成、采用或拒绝；采用 MUST 经命令写入新 Revision 并绑定当时的 ScriptSegment 与脚本版本，音频时长 MUST 由实际样本数与有理采样率计算，脚本文本变化后旧 Cue MUST 标为过期。
#### Scenario: 采用新配音形成修订
- **GIVEN** 项目已有口播文本和旧配音 Revision
- **WHEN** 用户生成新配音并确认采用
- **THEN** 系统创建引用新音频的新 Revision，并更新相关 NarrationSpec/Cue 引用
- **AND** 未采用的候选不进入正式生产计划

#### Scenario: 修改台词使 Cue 过期
- **GIVEN** 一个已采用音频与句段 Cue 绑定到旧脚本版本
- **WHEN** 用户修改 ScriptSegment 的口播文本
- **THEN** 系统将受影响 Cue 标为 stale 并展示重配或重对齐入口
- **AND** 不静默裁短音频或保留错误时间的字幕

### Requirement: ASR 与句段对齐
ASR/对齐 MUST 产生带时间码、来源、模型/策略指纹与置信度的真实转录，支持字幕修订、句段拆分与长音频分段恢复；已有作者字幕 MUST 优先采用，自动 ASR 只在用户启用时运行；未达质量门槛时 MUST 使用句段 Cue 或人工对齐，不得伪造词级时间。
#### Scenario: 长音频中断后恢复
- **GIVEN** 一段长音频的 ASR 已处理若干分块后有可用检查点
- **WHEN** Worker 失败后任务恢复
- **THEN** 系统从检查点继续并合并带来源的转录
- **AND** 不重复对已确认分块收费或丢失已处理结果

#### Scenario: 词级对齐未达标
- **GIVEN** 一个模型只能提供低置信度的词级时间
- **WHEN** 系统生成字幕
- **THEN** 输出保持可校正的句段 Cue
- **AND** 不把低置信度结果标为精确词级时间

### Requirement: 语音授权、取消与隔离
TTS/ASR 的远程、收费或不可逆步骤 MUST 在执行前获得与 Base 一致的授权、数据范围与预算校验；取消 MUST 传播到可取消的 Worker 与远程 Provider，未知远程状态 MUST 保留费用并先对账，模型/权重、声音与输出 MUST 记录来源和许可，外部服务不得被 Core 强行卸载。
#### Scenario: 远程配音未授权
- **GIVEN** 项目只允许本地处理，TTS 默认指向远程服务
- **WHEN** 用户启动自动配音
- **THEN** Policy 阻止外发并给出本地导入或改配本地服务的下一步
- **AND** 不发送文本、不产生费用

#### Scenario: 取消远程合成
- **GIVEN** 一个远程 TTS 请求已发送但服务端取消能力未知
- **WHEN** 用户取消任务
- **THEN** 系统停止等待并进入对账/未知状态流程
- **AND** 在确认前不自动重复提交同一合成请求
