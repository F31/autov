# S1 证据：2.5D 叠层/拆解示意模板

> 日期：2026-12-18（UTC+08:00）
> 范围：为 Component Pack 增加 Isometric Stack 叠层/拆解示意模板，按固定参数把一组等距板卡展开为原生 Rect Layer；继承既有 2.5D 示意标记、主 2D Renderer、Style/覆盖/锁/Detach 语义；不新增三维引擎、相机、深度、遮挡、自由透视、专用路径/流模板或完整视觉 golden。
> 结论：Component Pack Schema v7 增加 `IsoStack` Layer 模板；堆叠板数、板尺寸与间距由 Slot 或字面量控制，拆解通过非零 `plate_gap` 表达；Compiler 展开为稳定层 ID 的等距 Rect 层，支持 Transform/Opacity/Color/Width/Height 覆盖与 Style；模板/意图不可把叠层当作单层动画；Detach 固化板卡并保留示意图标记。任务 5.19 已勾选；5.5、5.6 与 13.1 仍未完成。

## 实现

- [component_template.rs](../contracts/autov-contracts/src/component_template.rs)：
  - 新增 `ComponentIsoStackTemplate { plate_count, plate_width, plate_height, plate_gap, color }`，支持 `TemplateNumber` 字面量或 Number Slot 绑定；
  - 新增常量 `MAX_ISO_STACK_PLATES = 8`、`ISO_STACK_ROTATION_DEG = 45.0`、`ISO_STACK_SCALE_Y ≈ 0.57735026`；
  - `ComponentLayerContent::IsoStack` 仅在当前 Pack Schema v7 合法；
  - 校验：`plate_count` 为 1..=8 的整数、板宽/板高为正、间距非负；叠层不得声明父层、不得作为其他层的父层、不得成为模板动画或 animation intent 目标；
  - `validate_animation_templates` 增加不可动画子对象集合，模板与意图共用。
- [component_pack.rs](../contracts/autov-contracts/src/component_pack.rs)：
  - `COMPONENT_PACK_SCHEMA_VERSION = 7`，新增 `LEGACY_COMPONENT_PACK_SCHEMA_VERSION_V6 = 6`；
  - v6 仍允许 illustration 标记与既有编辑能力，但不得夹带 IsoStack 模板；
  - 使用 IsoStack 的组件必须声明 `illustration = isometric_2_5d` 与 `2.5d` 特性；
  - 模板/实例校验纳入 IsoStack：OverrideTransform/Opacity/Color/Width/Height 可声明，Text/Asset/CornerRadius 不支持；`override_uses_slot` 支持叠层板宽/板高 Slot 依赖；
  - Style 的 Color/Opacity 与 manual_override 对叠层生效。
- [component_expand.rs](../components/autov-core/src/component_expand.rs)：
  - 叠层展开为 `plate_count` 个原生 Rect Layer，层 ID 为 `component-iso-<sha256前32位>`，由实例 ID、子对象 ID 与板序号确定，重复/碰撞失败关闭；
  - 板序号 0 为底层，向上逐层 `y -= plate_gap`（非零间距即拆解示意）；
  - 每层使用既有 2D Transform 表达等距：`rotation_deg = base + 45`，`scale_y = base.scale_y × 0.57735026`，`x/y/scale_x` 继承基础变换；
  - 应用顺序：模板/Slot → Style → manual_override；manual transform 作用于叠层基础变换而不是替换单板等距几何；
  - 叠层不能被父层或子层引用；动画目标校验在 Pack 阶段拒绝。
- [component_detach_contract.rs](../components/autov-core/tests/component_detach_contract.rs)、[component_detach.rs](../components/autov-core/src/component_detach.rs)：
  - Detach 通过 Compiler 展开把叠层板卡固化为原生 Rect 层，保留 `illustration` 标记；旧 Revision 保留参数化组件。
- [illustration.rs](../contracts/autov-contracts/src/illustration.rs)：
  - 为 UI/样片元数据增加 `label()`、`notice()`、`is_real_3d()`；示意标记永不声称真实 3D；
  - 本切片只提供稳定标记文本，不在 Renderer 画面中绘制水印，也不实现桌面/Web UI 徽章。
- 未新增 SQLite 表、Host 请求或服务；SQLite 仍为 v15，Host API 仍为协议 4，Composition Schema 保持 v7。

## 语义与边界

1. 叠层是 Pack 模板层的受控复合图元：展开结果只包含既有 `RectLayer`，不产生新的原生 Layer 类型。
2. 叠层参数 `plate_count`/`plate_width`/`plate_height`/`plate_gap` 可绑定 Number Slot；布局由字面量或 Slot 值确定，不从 Dataset、表达式或脚本推导。
3. 叠层位置与朝向由所在模板层 Transform 加固定等距变换表达；非零 `plate_gap` 表示拆解/展开示意，零间距表示叠层。
4. manual_override 可控制叠层整体 Transform、Opacity、Color、Width、Height；不支持 Text/Asset/CornerRadius；Style 仅 Color/Opacity。
5. 叠层不能作为单层动画目标；需要动画时，Pack 应使用独立板层或对叠层做整层组动画（当前仅支持外层 Scene 层动画范围，不在本切片扩展）。
6. 叠层组件必须带 2.5D 示意标记；不声称真实深度、遮挡、自由相机或三维门禁通过。
7. 未实现黄金像素/成片视觉门禁、UI 徽章/样片水印渲染；主 2D Renderer 已有等距板卡像素测试，叠层复用同一路径。

## 验证

- [component_pack_contract.rs（合同）](../contracts/autov-contracts/tests/component_pack_contract.rs)：**14 项通过**，新增 IsoStack 模板合法性、v6 夹带拒绝、标记必需、参数边界、父子/动画目标拒绝、叠层覆盖支持与不支持属性测试。
- [composition_contract.rs](../contracts/autov-contracts/tests/composition_contract.rs)：**18 项通过**（Composition Schema 未变更）。
- [component_expand_contract.rs](../components/autov-core/tests/component_expand_contract.rs)：**13 项通过**，新增叠层板卡数量/稳定 ID/等距变换/间距测试，以及 Style 与 manual_override 优先级测试。
- [component_detach_contract.rs](../components/autov-core/tests/component_detach_contract.rs)：**9 项通过**，新增叠层 Detach 固化板卡与标记保留。
- [compiler_contract.rs](../components/autov-core/tests/compiler_contract.rs)：**8 项通过**，新增叠层展开进入 RenderSpec 测试。
- [component_pack_contract.rs（应用）](../apps/autov-app/tests/component_pack_contract.rs)：**15 项通过**，新增生产计划展开叠层板卡测试。
- 全量串行测试：**344 passed, 0 failed, 2 ignored**。
- `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、架构/依赖/质量/安全/供应链检查通过；OpenSpec strict 8/8。
- 当前统计见最终检查补充。

## 最终检查补充

- 29 张 SQLite 表、10 个 Repository、7 个版本面、5 个手动检查点、95 个生产 Rust 文件、506 个文本文件、129 个依赖包。
- 任务 **5.19** 已勾选；Base **54/111**，总体 **54/205**。
- 安全扫描在提交前通过（506 text files / 95 production Rust files）；文档链接检查仍受工作区中未提交的用户历史设计文档删除影响：本次提交未删除文档，删除前最后一次成功检查为 914 links / 0 broken，当前工作区缺少 `docs/多场景动画视频工具 V0.9.3 完整技术设计方案.md` 导致完整 `check-docs` 无法通过。本次新增链接均指向本提交已包含或仓库现存文件。

## 边界

- **5.5 仍未完成**：更广图表/算子、数据集交互编辑、2.5D 路径/流/拆解专用模板的更多形态、UI 徽章/样片水印、完整视觉 golden 与真实性能门禁仍未实现；当前叠层只是等距板卡模板。
- **5.6 仍未完成**：Template/Brand/ScenarioKit 加载器、Pack 升级 diff/迁移、完整许可/SBOM/安装审计。
- **13.1 仍未完成**：Host 语义目标查询、Compiler 语义目标固定解析、Model 实体接入。
- 叠层不支持 Text/Asset/CornerRadius 覆盖；不支持嵌套叠层、叠层作为父层、叠层作为单层动画目标、任意表达式或脚本；样片水印尚未绘制。
- Legacy Component Pack v1–v6 可读并迁移；IsoStack 仅在 v7 合法；Legacy Composition v1–v7 可读并迁移。
- 未做真实成片/黄金/性能验收，不宣称完整 E1/E2/E3、2.5D 全面交付或 Base 发布门禁通过。

## 架构漂移自查

1. 架构偏移：未新增架构层、Runtime、数据库、三维 Node/相机或 Renderer；叠层只是既有 Component Pack 模板图的受控复合图元。
2. 职责越界：Pack 声明与约束叠层模板；Composition 保存参数化实例；Compiler 纯计算展开为既有 Rect 层；Renderer 不读取 Pack/数据库。
3. 状态双写：展开板卡只存在于派生 Composition/RenderSpec；Detach 时才写入新 Revision；旧 Revision 保持参数化事实。
4. 循环/反向依赖：只使用既有 Contracts/Compiler/Detach 路径；Illustration 模块只含纯类型。
5. 重复实现：复用 Slot 解析、Panel 模板校验、Transform、manual_override、Style、Editability、Detach 预览与主 2D Renderer，不建立第二个等距引擎。
6. 过度设计：只实现当前需要的叠层/拆解板卡模板与少量参数；无表达式、脚本、任意路径/流、嵌套或新 DSL。
7. 技术路线变化：无新增依赖、渲染器或数据库；Component Pack Schema 升级到 v7 以容纳新模板类型。
8. 边界与证据：任务 5.19、合同/展开/Detach/Compiler/应用测试与报告同步；5.5/5.6/13.1 保持未勾选，明确不冒充真实三维。
