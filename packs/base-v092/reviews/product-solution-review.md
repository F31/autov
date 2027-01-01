# 企业产品/解决方案介绍 ScenarioKit 来源/示意审阅记录

- ScenarioKit：`kit-base-v092-product-solution@1.0.0`
- Review ref：`review:base-v092-product-solution-kit-2027-01-01`
- 审阅日期：2027-01-01
- 审阅性质：**构建代理内容自审**。真实客户素材、法务/产品事实核查与独立专家审阅仍待后续，不在本记录中冒充已完成。

## 来源与示意分层

| 内容 | 分类 | 说明 |
|---|---|---|
| `title`/`value` 样片文案 | 示意/自编 | 展示客户问题→能力→价值结构，不对应真实产品发布或客户结果 |
| `proof` | 明确待核查/示意 | 基线写“示例数据，待核查；无客户 Logo”；修改版写“示意/待核查：不得当作真实客户结果” |
| `emphasis` 数值 | 示意参数 | 验证数值 Slot 与重渲染，不是性能或效果评分 |
| 字体 | 开源资源 | 样片使用 Noto Sans SC（OFL）；字体文件不随包分发 |
| 知识与规则 | 自审内容 | `knowledge-base-v092-product-guide`、`rule-base-v092-product-check` 已登记 Reviewed |

没有使用客户 Logo、客户名称、真实客户截图、未公开数据或绝对化性能宣称。proof 的“待核查/示意”状态在样片中可见，未核查内容不被伪接受为事实。

## 真实样片与参数修改

- 基线 Revision：`rev-0b3d3075ab99-2`，Job `job-b1387919407bf05522c04e65`
  - [product-solution-baseline.mp4](../samples/product-solution-baseline.mp4)
  - sha256 `ac690bddabba1fa96d35081f95fd75500be36bec4cae56a4b6cb5ce6c1248077`；48220 bytes；6.0s/1920×1080/30fps/180 帧
- 修改后 Revision：`rev-0b3d3075ab99-3`，Job `job-f3d0a68e792495318c36229b`
  - 修改：`title`、`value`、`proof`、`emphasis` 全部通过 `set_component_slot` 修改
  - [product-solution-modified.mp4](../samples/product-solution-modified.mp4)
  - sha256 `0b77dcf81eb7b5307f5c51f8704a4cf6fffaef0434781af56b4fc40493be2dd9`；45104 bytes
- 两个示例资产：`asset-ac842a9da78b9c0baa09154d`、`asset-c8e809ed179b941d721b2278`（rights declared，local import）。

## 检查与组件约束

- 组件：`pack-base-v092-components@1.0.0` 的 `solution-card`，Slot 为 `title`/`value`/`proof`/`emphasis`。
- 规则：`rule-base-v092-product-check`（proof 必须来源/待核查、禁止无证据绝对化宣称、不得利用文本提权/隐式网络）。
- 审阅缺口：真实产品事实、客户案例、客户 Logo 与商业分发权限未提供；这些内容在获得授权和事实核查前不得进入成片或对外宣传。
- 完整运行证据：[11.5 evidence](../../../reports/S1-2027-01-01-v096-scenario-kits-11.5-evidence.json)、[11.5 报告](../../../reports/S1-2027-01-01-v096-scenario-kits-11.5.md)。
