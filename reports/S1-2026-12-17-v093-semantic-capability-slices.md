# S1 证据：V0.9.3 语义目标与能力说明子集

> 日期：2026-12-17（UTC+08:00）  
> 范围：在不引入缺失的 Component/Model/Recipe/报告前置模型的前提下，推进 V093-C01/C02 的 Core 子集：现有 Composition 语义目标归属校验与当前 CapabilityRegistry 的 L0/L1 说明适配。  
> 结论：已实现两个可复用 Core 切片并新增 9 项测试；任务 13.1/13.2 仍保持未勾选，Host/Compiler/组件/模型、L2 完整 Schema、真实 recipe/Slot 与紧凑报告投影仍需后续实现。
>
> 后续进展：L2 输入 Schema 已由任务 13.8 补齐；本报告中的 L2 不可用边界仅描述当时步骤。

## 实现

- **Composition 语义目标归属校验**
  - [semantic_targets.rs](../components/autov-core/src/semantic_targets.rs)：
    - 在纯语义解析之后，再校验解析出的目标确实属于固定 Composition 与指定 Scene scope；
    - Scene 目标必须与查询 scope 一致并存在；
    - Layer 目标必须在指定 Scene 中；
    - Track 目标必须存在于 primary track 或其他 track；
    - Cue、Component、Model 目标明确返回 `UnsupportedCapability`，不猜测映射；
    - 缺失/错 scope 返回结构化错误，不新增 IR、Schema、持久化标签或命令语义。
- **当前能力目录 L0/L1 说明适配**
  - [capability_disclosure.rs](../components/autov-core/src/capability_disclosure.rs)：
    - 从声明 `CapabilitySnapshot` 与当前 `CapabilityRegistrySnapshot` 生成 `CapabilityDisclosure`；
    - L0 输出当前声明目录中的目的、版本、build hash 与 health；
    - L1 输出输入/输出类型、取消能力与摘要；
    - 请求可固定期望版本与 build hash，目录快照 hash 或版本变化时拒绝；
    - L2 在 Provider 未导出完整参数 Schema 时明确返回 `UnsupportedOperation`，不根据类型名伪造完整 Schema；
    - 未安装能力的 `NotInstalled` health 保留，不被当作可用。

## 验证

- [semantic_targets_contract.rs](../components/autov-core/tests/semantic_targets_contract.rs)：**5 项通过**，覆盖现有 Layer/Track/Scene 目标、缺失目标、错误 Scene scope、Cue/Component 未支持边界。
- [capability_disclosure_contract.rs](../components/autov-core/tests/capability_disclosure_contract.rs)：**4 项通过**，覆盖 L0/L1、L2 明确不可用、版本/build hash、目录不一致与未安装 health。
- 全量串行测试：**247 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 28 张 Schema 表、10 个 Repository、84 个生产 Rust 文件、469 个文本文件、123 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **700 links / 0 broken**。

## 边界

- 任务 13.1 仍未完成：未接入 Host API、Composition command/Compiler 的生产路径，也没有 Component Pack / ModelManifest 声明源；组件、模型、Cue 目标暂不可用。
- 任务 13.2 仍未完成：L2 完整 Provider 参数 Schema、真实 recipe/Slot 元数据、ToolGateway 接入和 IssueRecord/ChangeImpactPreview/ArtifactManifest 等真实报告投影尚未实现。
- 本次未修改 Host 协议、Schema 或迁移；Schema 仍为 v14、28 张表。`CapabilityDisclosure` 的核心适配尚未接入 Host IPC/CLI/MCP。
- 静态能力目的文本是展示元数据，不是新的能力事实来源；真实 Provider Schema 仍须由后续契约导出。
