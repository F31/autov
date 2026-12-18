# S1 证据：2.5D 等距示意标记与主 2D Renderer 渲染

> 日期：2026-12-18（UTC+08:00）
> 范围：为 Reviewed Component Pack 增加 2.5D 等距示意的显式声明，为 Composition/Compiler/RenderSpec 传播展示标记，并用唯一主 2D Renderer 验证等距旋转/缩放几何实际出帧；不新增三维引擎、相机、深度、遮挡、自由透视、专用叠层/路径模板或 UI 展示。
> 结论：2.5D 作为唯一主 2D Renderer 的有限示意子集；Pack v6 的 `illustration` 与 `2.5d` 特性一致，Composition v7 保存展示标记，Compiler/Detach 传播并保留，Skia 主 2D Renderer 对等距旋转/缩放板卡真实出帧。任务 5.18 已勾选；5.5、5.6 与 13.1 仍未完成。
>
> 后续进展：任务 5.19 将 Component Pack 升至 v7，增加 `IsoStack` 叠层/拆解示意模板并展开为多张原生 Rect 板卡；路径/流模板、UI 徽章/样片水印与完整视觉 golden 仍未实现。

## 实现

- [illustration.rs](../contracts/autov-contracts/src/illustration.rs)：
  - 新增 `IllustrationKind::Isometric2p5d`（序列化为 `isometric_2_5d`）与 `FEATURE_2_5D = "2.5d"`；
  - 模块注释明确 2.5D 是 2D Renderer 子集，不表示真实深度。
- [component_pack.rs](../contracts/autov-contracts/src/component_pack.rs)：
  - `COMPONENT_PACK_SCHEMA_VERSION = 6`，新增 `LEGACY_COMPONENT_PACK_SCHEMA_VERSION_V5 = 5`；
  - `ComponentDefinition` 增加 `illustration: Option<IllustrationKind>`；
  - `validate_illustration` 校验：2.5D 标记必须与 `required_features` 的 `2.5d` 一致，且 Pack `allowed_features` 必须允许；v1–v5 不得夹带 illustration；
  - v5 仍可读取其 Editability、命名 Style 与 animation intent；v6 才允许 illustration。
- [composition.rs](../contracts/autov-contracts/src/composition.rs)：
  - `COMPOSITION_SCHEMA_VERSION = 7`，新增 `LEGACY_COMPOSITION_SCHEMA_VERSION_V6 = 6`；
  - `Composition` 增加 `illustration: Option<IllustrationKind>`；
  - v1–v6 可无损迁移，v1–v6 不得夹带 illustration；v6 迁移保留覆盖属性锁等既有字段。
- [component_expand.rs](../components/autov-core/src/component_expand.rs)：
  - 展开组件实例时，从 Pack 的 `ComponentDefinition.illustration` 合并 2.5D 标记到派生 Composition；
  - 无组件的原生 Composition 直接把已有标记传给派生结果；源 Revision 不被修改。
- [compiler.rs](../components/autov-core/src/compiler.rs)：
  - 继续使用展开后的 Composition 构造唯一 `RenderSpec`，因此 2.5D 标记随 RenderSpec/Plan 输入传播；
  - 未新增 Renderer、Node 类型或真实三维能力。
- [component_detach.rs（合同）](../contracts/autov-contracts/src/component_detach.rs)、[component_detach.rs（核心）](../components/autov-core/src/component_detach.rs)：
  - `ComponentDetachPreview` 增加 `illustration` 标记；预览 digest 纳入该标记；
  - Detach 固化时把目标组件的 2.5D 标记保留到新 Composition，旧 Revision 保持原组件事实。
- 渲染路径：
  - 等距板卡由既有 `RectLayer`/`Transform` 表达；主 2D Renderer 通过旋转、缩放和层序完成真实像素输出，未新增 RenderSpec 语义或第三方引擎；
  - [skia_render.rs](../providers/autov-providers/tests/skia_render.rs) 增加真实 Skia 像素测试，验证旋转/缩放的等距板卡在源矩形内外、旋转几何内部的采样点。
- 未新增 SQLite 表、Host 请求或服务；SQLite 仍为 v15，Host API 仍为协议 4。

## 语义与边界

1. `ComponentDefinition.illustration = isometric_2_5d` 必须与 `required_features` 中的 `2.5d` 同时声明；Pack 必须允许该特性。
2. 2.5D 组件仍使用既有 Text/Rect/Image 模板、Slot、手动覆盖、Style、animation intent、Editability 与锁规则；未增加独立 2.5D 编辑模型。
3. 几何由 Pack 作者通过既有 2D 变换（例如旋转 45°、纵向缩放约 0.577）与层序表达；平台不自动推导任意 2.5D 几何，也不提供专用叠层/路径/拆解模板。
4. Compiler 把标记传播到派生 Composition/RenderSpec；Detach 保留标记；旧 Revision/Plan 不重定向。
5. 2.5D 不声明真实深度、遮挡、自由相机或三维后端；不通过与真实三维相关的门禁，也不以 2.5D 替代 D 验收。
6. 未实现界面徽章/样片水印等 UI 展示；上层可读取 `RenderSpec.composition.illustration` 并据此标注示意。

## 验证

- [component_pack_contract.rs（合同）](../contracts/autov-contracts/tests/component_pack_contract.rs)：**12 项通过**，新增 2.5D 标记/特性一致性、v5 legacy 读取、v5 夹带拒绝与 Pack 特性允许测试。
- [composition_contract.rs](../contracts/autov-contracts/tests/composition_contract.rs)：**18 项通过**，新增 v6→v7 迁移、v6 夹带 illustration 拒绝与标记序列化往返测试。
- [compiler_contract.rs](../components/autov-core/tests/compiler_contract.rs)：**7 项通过**，新增 RenderSpec 中 2.5D 标记传播测试。
- [component_detach_contract.rs](../components/autov-core/tests/component_detach_contract.rs)：**8 项通过**，新增 Detach 标记保留测试。
- [component_expand_contract.rs](../components/autov-core/tests/component_expand_contract.rs)：**11 项通过**，新增 2.5D 组件展开标记传播与原生 Composition 标记透传测试。
- [skia_render.rs](../providers/autov-providers/tests/skia_render.rs)：新增真实 Skia 等距板卡像素测试（旋转/缩放后几何内外采样）。
- 全量串行测试：**337 passed, 0 failed, 2 ignored**（见最终检查补充）。
- `cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、架构/依赖/质量/安全/供应链检查通过；OpenSpec strict 8/8。

## 最终检查补充

- 当前统计：**29 张 SQLite 表、10 个 Repository、7 个版本面、5 个手动检查点、95 个生产 Rust 文件、504 个文本文件、129 个依赖包**。
- 任务 **5.18** 已勾选；Base **53/110**，总体 **53/204**。
- 文档链接检查仍受工作区中未提交的用户历史设计文档删除影响：本次提交未删除文档；删除前最后一次成功检查为 914 links / 0 broken，当前工作区缺少 `docs/多场景动画视频工具 V0.9.3 完整技术设计方案.md` 导致完整 `check-docs` 无法通过。本次新增链接均指向本提交已包含或仓库现存文件。

## 边界

- **5.5 仍未完成**：更广图表/算子、数据集交互编辑、2.5D 叠层/路径/拆解专用模板、场景模板与真实视觉 golden 仍未实现；当前只提供 2.5D 示意标记、既有 2D 变换几何与主 Renderer 像素验证。
- **5.6 仍未完成**：Template/Brand/ScenarioKit 加载器、Pack 升级 diff/迁移、完整许可/SBOM/安装审计。
- **13.1 仍未完成**：Host 语义目标查询、Compiler 语义目标固定解析、Model 实体接入。
- 2.5D 没有真实深度/遮挡/相机/独立 Renderer；没有专用等距算子，几何由既有 2D Layer/Transform 表达；无 UI 徽章/样片水印实现；无与真实三维的替代验收。
- Legacy Component Pack v1–v5 与 Composition v1–v6 可读并迁移；illustration 标记只在 Pack v6/Composition v7 合法。
- 未做完整视觉 golden/性能门禁，不宣称 Base 的 E1/E2/E3 或发布门禁全部通过。

## 架构漂移自查

1. 架构偏移：未新增架构层、组件、Runtime、数据库、三维 Node、相机或 Renderer；2.5D 标记进入既有 Pack/Composition/Compiler/Detach 合同。
2. 职责越界：Pack 声明组件示意属性；Composition 保存/传播展示标记；Compiler 纯派生；Renderer 只执行既有 2D 语义；Detach 保留标记。
3. 状态双写：2.5D 标记在派生 Composition/RenderSpec 中传播；Detach 才写入新 Revision；不保存独立展开树或第二事实。
4. 循环/反向依赖：未直接访问他者私有表；Illustration 模块只含纯合同类型。
5. 重复实现：复用既有 Rect/Transform 渲染、Component Pack 特征校验、Composition 迁移、Detach 预览与 Skia 像素测试，不建立第二个 2.5D/3D 引擎。
6. 过度设计：只做显式示意标记与主 2D Renderer 验证；无任意深度/透视/路径/脚本或未批准引擎。
7. 技术路线变化：无新增依赖、渲染器或数据库；Pack/Composition Schema 因新增标记字段升级到 v6/v7。
8. 边界与证据：任务 5.18、合同/展开/Compiler/Detach/渲染测试与报告同步；5.5/5.6/13.1 保持未勾选，明确不冒充真实三维。
