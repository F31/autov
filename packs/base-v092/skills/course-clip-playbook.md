# Skill：课程/长视频切片 Playbook

- Skill ID：`skill.base-v092.course-clip`
- 版本：`1.0.0`
- 许可：Apache-2.0
- 审核引用：`review:base-v092-kits-selfreview-2027-01-01`（本次内容自审；真实长课程素材与独立专家审阅仍待后续）

## 适用

从已授权的课程长视频与作者字幕中选出可独立理解的片段，生成可追溯的切片说明卡；真实切片通过 MediaOp Cut/Subtitle 工件交付。该 Skill 不授予语音识别、下载或外部服务权限。

## 步骤

1. 确认源视频、字幕/转录的权利引用与内容 hash；缺少作者字幕时报告限制，不静默编造。
2. 选一个学习目标，片段尽量在完整句子边界开始/结束；记录源时间范围（毫秒）和课程标题。
3. 用作者字幕生成切片字幕（按源时间轴裁剪并重定时），不补造未出现的语音。
4. 将课程标题、字幕与时间码写入 `course-clip-card` 的 `title`、`caption`、`timecode` 与 `emphasis` Slot；该卡片是说明层，不冒充真实切片画面。
5. 真实切片使用 MediaOp Cut（`reencode_exact`，保留音频）与 MediaOp Subtitle（作者字幕烧录）生成；保留源文件、区间、SRT 与输出 hash。
6. 修改 `title`/`caption` 或源区间形成新 Revision/新工件；按 `rule-base-v092-course-check` 检查时间码、字幕来源、音频保留和不伪造。

## 边界

- 当前 Base 9.5 未完成 Production AcceptanceReport/Producer SourceClip 闭环；本 Playbook 的真实切片样片只是 MediaOp 工件证据，不宣称正式 Production 验收完成。
- 不把标题卡样本当作视频切片；示例资产 `lesson.mp4`/SRT 是仓库自编测试素材，不冒充真实客户课程。
