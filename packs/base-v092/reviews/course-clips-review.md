# 课程/长视频切片 ScenarioKit 来源/示意审阅记录

- ScenarioKit：`kit-base-v092-course-clips@1.0.0`
- Review ref：`review:base-v092-course-clips-kit-2027-01-01`
- 审阅日期：2027-01-01
- 审阅性质：**构建代理内容自审**。真实课程素材、讲师/教育审阅与独立专家审阅仍待后续，不在本记录中冒充已完成。

## 来源与示意分层

| 内容 | 分类 | 说明 |
|---|---|---|
| 课程卡片 `title`/`caption`/`timecode` | 示意/自编 | 演示切片说明卡；不冒充真实视频切片画面 |
| 真实切片样片 | 真实 MediaOp 工件 | 源为仓库自编 `examples/golden-b/lesson.mp4`（6s/320×180/30fps H264+AAC 测试图案，sha256 `44d600ab…4c8b74`）；不是外部客户课程 |
| 字幕 | 作者字幕/测试夹具 | 源 `lesson.zh.srt`（sha256 `8d9377d8…dd1cde`）为仓库自编测试字幕；Cut 取 1500–4300ms，两个 cue 重定时为 100–1300ms、1500–2700ms |
| 字体 | 开源资源 | 卡片与字幕样片使用 Noto Sans SC（OFL）；字体文件不随包分发 |
| 知识与规则 | 自审内容 | `knowledge-base-v092-course-guide`、`rule-base-v092-course-check` 已登记 Reviewed |

没有声称真实课程、真实讲师、真实学员数据或已授权客户内容；没有把 2D 说明卡当作真实视频切片。真实切片为 MediaOp Cut（ReencodeExact、保留音频）→ MediaOp Subtitle（作者字幕烧录、保留音频）的真实工件。

## 真实样片与参数修改

### 课程卡片（组件参数化）

- 基线 Revision：`rev-39470fbaa742-2`，Job `job-2187460d42fad91e93f57c62`
  - [course-clip-card-baseline.mp4](../samples/course-clip-card-baseline.mp4)
  - sha256 `021edfee3601000a3d55a2f224afa5b540513e294e6a1051b9c7d885c3dfec79`；37517 bytes；6.0s/1920×1080/180 帧
- 修改后 Revision：`rev-39470fbaa742-3`，Job `job-73ee297276d41ed34042bab7`
  - 修改：`title`、`caption`、`timecode`、`emphasis` 通过 `set_component_slot` 修改
  - [course-clip-card-modified.mp4](../samples/course-clip-card-modified.mp4)
  - sha256 `2f750d1b23158a52ff9cb5a42bf11840ee590a44c17b52d0e6f2159e9f4d10fd`；31409 bytes

### 真实切片（MediaOp）

- 真实 Cut：计划 `plan-524a6c075944fd3bfbc6727e`，Job `job-8a49a522d8977e1a2ee7f4a5`，2.8s、377262 bytes、H264+AAC，artifact hash `1a7de94596a9fa343660360c702e0fb8e71621f0ac891c064bf1d7b3043f905c`。
- 真实字幕烧录：Job `job-3e3fe5d8d4ebcf081aaeb49a`，输出 [course-clip-real-cut-subtitled.mp4](../samples/course-clip-real-cut-subtitled.mp4)，sha256 `03b4d3bcae803828a993c3e45b9fabbc89ca1ceccb3b95c20a6df2fbf475bd1a`，388620 bytes，2.8s、84 帧、320×180、H264+AAC（音频保留）。
- 已导入示例资产：卡片两个 + 真实切片 + 源 `lesson.mp4`（`asset-5841c8a4…`、`asset-c2aa660d…`、`asset-84c91967…`、`asset-11aa3881…`），rights 均为本地导入 declared。

## 检查与边界

- 组件：`course-clip-card`，仅文本/数值 Slot；真实切片由 MediaOp 提供，不由 2D 卡片伪造。
- 规则：`rule-base-v092-course-check`（时间码/字幕来源、缺字幕限制、不伪造转录、来源工件保留）。
- **9.5/12.1 边界**：本 kit 的真实切片证据是 MediaOp Cut/Subtitle 工件；9.5 已由 [Golden B 关闭报告](../../../reports/S1-2027-01-01-v096-analysis-9.5-golden-b-closure.md) 关闭；12.1 的 Production SourceClip/音频合同仍未完成。11.5 内容通过不改变 12.1 状态。
- 审阅缺口：真实课程/作者字幕与独立教育/领域审阅未提供；当前是可复现的自编测试样片。
- 完整运行证据：[11.5 evidence](../../../reports/S1-2027-01-01-v096-scenario-kits-11.5-evidence.json)、[11.5 报告](../../../reports/S1-2027-01-01-v096-scenario-kits-11.5.md)。
