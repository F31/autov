# 技术知识/培训解说 ScenarioKit 来源/示意审阅记录

- ScenarioKit：`kit-base-v092-tech-training@1.0.0`
- Review ref：`review:base-v092-tech-training-kit-2027-01-01`
- 审阅日期：2027-01-01
- 审阅性质：**构建代理内容自审**。独立领域专家/目标受众审阅与真实培训素材仍待后续，不在本记录中冒充已完成。

## 来源与示意分层

| 内容 | 分类 | 说明 |
|---|---|---|
| `title`/`body` 样片文案 | 示意/自编 | 为主题演示而自编，不引用外部事实，不代表客户或课程内容 |
| `emphasis` 数值 | 示意参数 | 用来验证 120–1600px 数值 Slot 与重渲染，不是质量评分 |
| 字体 | 开源资源 | 样片使用 Noto Sans SC（OFL）；字体文件不随包分发 |
| 知识/规则 | 自审内容 | `knowledge-base-v092-tech-guide`、`rule-base-v092-tech-check` 均由 `packs/base-v092/knowledge/KNOWLEDGE.md` 支撑并已登记 Reviewed |

没有客户名称、客户 Logo、性能数字或内部数据；不把示意样片当作真实培训结论。

## 真实样片与参数修改

- 基线 Revision：`rev-5315bca1572d-2`，Job `job-1802a00d9d9fa2c0463965c8`
  - [tech-training-baseline.mp4](../samples/tech-training-baseline.mp4)
  - sha256 `410bff3e11f5c12d6439a3635896b512e066e8d4635d958911fe8fda1d69add1`；44241 bytes；6.0s/1920×1080/30fps/180 帧
- 修改 Slot 后 Revision：`rev-5315bca1572d-3`，Job `job-283d5f1fbaf096ea8e0eebf6`
  - 修改：`title` 文本、`emphasis` 数值 1200→760
  - [tech-training-modified.mp4](../samples/tech-training-modified.mp4)
  - sha256 `7c855f286d61113a5021dbe8c0c06fefb987f64b4de6b24d06cbfaa94522c28a`；42644 bytes
- 两个示例资产已导入并作为 kit examples：`asset-53ee7edf90b4d62f18419f1e`、`asset-b260f44a85fa7cf3a0317984`（rights declared，local import）。

## 检查与组件约束

- 组件：`pack-base-v092-components@1.0.0` 的 `training-card`，Slot 为 `title`/`body`/`emphasis`；E1/E2，可编辑 Slot 与覆盖，无脚本/表达式/网络。
- 规则：`rule-base-v092-tech-check`（来源/示意、一个镜头一个重点、未核查不伪装事实）。
- 审阅缺口：尚未由独立培训/领域审阅者复核；真实讲师样片替换前只能作为 Base 内容样例，不作事实性宣称。
- 完整运行证据：[11.5 evidence](../../../reports/S1-2027-01-01-v096-scenario-kits-11.5-evidence.json)、[11.5 报告](../../../reports/S1-2027-01-01-v096-scenario-kits-11.5.md)。
