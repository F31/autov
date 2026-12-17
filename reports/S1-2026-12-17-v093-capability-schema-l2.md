# S1 证据：L2 Capability 输入 Schema 导出

> 日期：2026-12-17（UTC+08:00）
> 范围：为当前 5 个 Base Capability 导出实际请求参数 JSON Schema，并接入 L2 能力披露与 Host/CLI。
> 结论：L2 输入 Schema 已从与 Provider 使用同一套 Rust 请求合同生成；RenderSpec/Composition 等嵌套类型、ID 与 ContentHash 语义均包含在 Schema 中。任务 13.8 已勾选；13.2 仍因真实 recipe/Slot、紧凑报告投影和 ToolGateway 接入保持未勾选。

## 实现

- [capability_schema.rs](../contracts/autov-contracts/src/capability_schema.rs)：按 `CapabilityId` 导出 `RenderSpec`、`MediaProbeRequest`、`MediaComposeRequest`、`SourceFetchRequest` 与 `LocalImportRequest` 的 JSON Schema。
- 依赖固定为 `schemars = "=1.2.3"`（MIT）；Schema 从实际 Rust 请求合同派生，不维护第二份手工 Schema。
- [capability.rs](../contracts/autov-contracts/src/capability.rs)、[composition.rs](../contracts/autov-contracts/src/composition.rs)、[time.rs](../contracts/autov-contracts/src/time.rs)、[content.rs](../contracts/autov-contracts/src/content.rs) 增加 `JsonSchema` derive；ID 新类型保持字符串 Schema。
- [capability_disclosure.rs](../components/autov-core/src/capability_disclosure.rs)：L2 分支返回完整输入 Schema；L0/L1 与版本/build hash 约定不变。
- Host `GetCapabilityDisclosure` 与 CLI `capability-disclosure --level l2` 现在返回 L2；Host 协议版本仍为 2。
- [Cargo.lock](../Cargo.lock) 与 [SBOM](../reports/sbom.cdx.json) 已更新，当前依赖包 129 个。

## 验证

- [capability_schema_contract.rs](../contracts/autov-contracts/tests/capability_schema_contract.rs)：**1 项通过**，覆盖 5 个 Capability 的 Schema 顶层字段、嵌套定义、ID/ContentHash 字符串语义。
- [capability_disclosure_contract.rs](../components/autov-core/tests/capability_disclosure_contract.rs)：**4 项通过**，覆盖 L0/L1/L2、版本/hash、目录不一致与未安装 health。
- [host_proxy_contract.rs](../apps/autov-app/tests/host_proxy_contract.rs)：**2 项通过**，覆盖 Host API L0/L1/L2。
- 全量串行测试：**250 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 28 张 Schema 表、10 个 Repository、85 个生产 Rust 文件、476 个文本文件、129 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **723 links / 0 broken**。

## 边界

- 13.2 仍未完成：真实 recipe/Slot 元数据、`IssueRecord`/`ChangeImpactPreview`/`ArtifactManifest` 等紧凑报告投影、ToolGateway 与 MCP 稳定目录尚未实现。
- L2 当前覆盖的是 Provider 输入请求 Schema；未导出输出 Schema，也未把内部 IR 类型自动升级为 Agent Tool 协议。
- 13.1 仍未完成：Component Pack / ModelManifest 语义声明源与 Host/Compiler 语义查询仍未接入。
- Schema 生成依赖 `schemars` 固定版本以保证可复现；未来升级该依赖需要重新验证 Schema 兼容性。
