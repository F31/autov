# Proposal

## Why
自动配音与自动转录能降低文档动画和长转短的人力门槛，但语音模型是独立风险：模型、资源、许可、真实时长和取消能力都必须单独证伪。V0.9.2 将 Speech 配置 S 定义为战略优先、独立验证的发布单元；它在 Base 之外，二者都不应互相阻塞。详见 [设计方案](../../../docs/多场景动画视频工具_V0.9.2完整技术设计方案.md) §30.1.1、§31、§33.2、§38.2。

## What Changes
- 引入一个经 G04 实测通过的中文 TTS Provider，支持音色、语速、真实时长、试听/局部重生成、采用/拒绝、取消与恢复。
- 引入一个经 G04 实测通过的 ASR/句段对齐实现，产生带时间码、来源和置信度的转录，并支持字幕修订、长音频分段恢复。
- 语音 Generate/准备沿用 Base 的 PreparationPlan、Policy、Job、Caption/Cue 与 Revision 采用语义；不新增 Runtime、数据库或第二项目事实。
- TTS 与 ASR 分别启用、分别验收，未通过的子能力不得被宣传；Base 的“导入旁白/作者字幕”路径始终可用。
- 不包含：多角色/多语言自动编排、声音克隆、未验证的词级时间、模型训练、多 TTS/ASR 默认实现同时维护。

## Capabilities

### New Capabilities
- `speech-enhanced`: 中文 TTS 与 ASR/句段对齐的准备、采用、字幕/Cue 绑定、授权、取消恢复与独立发布契约。

### Modified Capabilities
- 无。语音能力复用 Base 已定义的命令与计划合同，作为新能力独立引入。

## Impact
- 新增独立 change；不会改变或阻塞 Base 发布。若用户未启用或模型不可用，Base 仍可导入已授权音频或作者字幕完成生产。
- 影响未来 `providers/tts-default`、`providers/asr-default`、相关 Provider 合同、设置页与模型连接配置；不得在核心加入模型专有逻辑。
- 验收依赖 G04、V091-T05 的 TTS/ASR 子项、真实音频/转录与资源/许可记录；未运行前所有状态均为 not_run。
- 依赖一个经许可的模型/服务、可验证的取消与资源隔离；远程服务必须遵守 Base 的外发、费用与未知状态对账约束。
