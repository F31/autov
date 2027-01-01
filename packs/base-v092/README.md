# Base V0.9.6 三套 ScenarioKit（11.5）

本目录是 `build-base-v092#11.5` 的正式 Base 内容样例：技术知识/培训解说、企业产品/解决方案介绍、课程/长视频切片。它们复用同一套 2D 基础组件，不新增模板数量门禁，不授予权限，不修改 Core。

## 内容

- `components/component-pack.json`：`pack-base-v092-components@1.0.0`，三个有限参数化组件（`training-card`、`solution-card`、`course-clip-card`），仅文本/数值 Slot、E1/E2 可编辑项、无脚本/网络。
- `recipes/`：三套固定拓扑 Recipe，各 1 个镜头、6 秒、仅 `2d`。
- `knowledge/knowledge-pack.json` + `KNOWLEDGE.md`：三份内容指南与三份 Reviewed 检查规则。
- `skills/`：三份审核 Playbook、SBOM、HostSkill 安装记录（Enabled）。
- `scenario-kits/`：三套 ready ScenarioKit manifest，包含组件/Recipe/Skill/知识与检查规则 pin、合法示例 AssetRefs。
- `samples/`：三套真实样片（每套基线/参数修改；课程另含真实 MediaOp Cut+字幕后切片）。
- `reviews/`：每套来源/示意审阅记录。

## 三套

| Kit | 固定 Recipe | 组件 | Host Skill | 审阅 ref |
|---|---|---|---|---|
| `kit-base-v092-tech-training@1.0.0` | `recipe.base-v092.tech-training@1.0.0` | `training-card` | `skill.base-v092.tech-training@1.0.0` | `review:base-v092-tech-training-kit-2027-01-01` |
| `kit-base-v092-product-solution@1.0.0` | `recipe.base-v092.product-solution@1.0.0` | `solution-card` | `skill.base-v092.product-solution@1.0.0` | `review:base-v092-product-solution-kit-2027-01-01` |
| `kit-base-v092-course-clips@1.0.0` | `recipe.base-v092.course-clip@1.0.0` | `course-clip-card` | `skill.base-v092.course-clip@1.0.0` | `review:base-v092-course-clips-kit-2027-01-01` |

## 验证

可复现 Harness：`experiments/s11_5/verify-scenario-kits.mjs`。真实注册组件/Recipe/知识/Skill（PTY 批准 `autov-approve`，只用 target 中 node-pty，不进入 Base）、创建项目、MCP `plan_recipe`、adopt、真实 Worker/Skia 渲染、同 Revision 上 `set_component_slot` 后重渲染、真实 MediaOp Cut/Subtitle、示例导入并注册 ready ScenarioKit。

证据：

- [11.5 验收报告](../../reports/S1-2027-01-01-v096-scenario-kits-11.5.md)
- [11.5 运行证据](../../reports/S1-2027-01-01-v096-scenario-kits-11.5-evidence.json)

## 边界

- 三份来源/示意审阅记录是构建代理自审；真实客户/课程素材、独立领域审阅与用户研究未完成，不冒充已获外部认可。
- 课程真实样片来自 MediaOp Cut/Subtitle；9.5 已由 [Golden B 关闭报告](../../reports/S1-2027-01-01-v096-analysis-9.5-golden-b-closure.md) 关闭；12.1 的 Production SourceClip/音频合同仍未完成。
- 字体 Noto Sans SC（OFL）不随包分发；样例由本机渲染。
- 示例资产 rights 为本地导入 declared；商业/分发权仍为 unknown，不据此宣称可对外发行真实客户内容。
- 这不是完整 Base 发布包；安装/分发机制沿用 5.6/8.5 等既有任务。
