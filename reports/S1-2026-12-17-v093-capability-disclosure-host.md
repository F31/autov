# S1 证据：Host 能力披露 L0/L1 接口与 CLI

> 日期：2026-12-17（UTC+08:00）  
> 范围：将 V0.9.3 能力披露子集接入现有 Core Host API 与 CLI：只读 `GetCapabilityDisclosure`、L0/L1 查询、版本/build hash 固定、L2 不可用显式拒绝。  
> 结论：Host 协议版本升级到 2；Host API 与 CLI 均使用 13.6 的核心适配，L0/L1 可用，L2 因 Provider 完整参数 Schema 未导出仍明确拒绝。任务 13.7 已勾选，13.2 仍保持未勾选。
>
> 后续进展：任务 13.8 已补齐 5 个 Capability 的 L2 输入 Schema；本报告中“L2 不可用”仅描述任务 13.7 当时的边界。最新证据见 [L2 输入 Schema 导出](S1-2026-12-17-v093-capability-schema-l2.md)。

## 实现

- **Host API**
  - [api.rs](../contracts/autov-contracts/src/api.rs)：新增 `HostRequest::GetCapabilityDisclosure(CapabilityDisclosureRequest)` 与 `HostResponse::CapabilityDisclosure(CapabilityDisclosure)`；`HOST_PROTOCOL_VERSION` 从 1 升到 2。
  - [service.rs](../apps/autov-app/src/service.rs)：复用 `capability_disclosure::capability_disclosure`，从当前声明目录与实时 registry 生成 L0/L1；请求固定版本/build hash，L2 返回结构化 `UnsupportedOperation`。
  - [capability.rs](../contracts/autov-contracts/src/capability.rs)：为 `CapabilityId` 增加规范名解析，供 CLI 与后续工具入口复用。
- **CLI**
  - [autov.rs](../apps/autov-app/src/bin/autov.rs)：新增
    `autov capability-disclosure <capability-id> --level l0|l1|l2 [--version <version>] [--build-hash <sha256>]`。
  - CLI 通过 `HostClient` 发送只读请求，不直接访问数据库或 Provider。
- **兼容性**
  - 所有仓库内 Host 客户端使用同一 `HOST_PROTOCOL_VERSION` 常量；旧协议版本握手被拒绝，不静默解析新增请求。
  - 本次未新增数据库表、Schema 迁移或持久化状态。

## 验证

- [capability_contract.rs](../contracts/autov-contracts/tests/capability_contract.rs)：新增规范名解析测试，**6 项通过**。
- [host_proxy_contract.rs](../apps/autov-app/tests/host_proxy_contract.rs)：新增 Host API L0/L1、版本/hash、L2 结构化拒绝测试，**2 项通过**。
- 全量串行测试：**249 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 28 张 Schema 表、10 个 Repository、84 个生产 Rust 文件、472 个文本文件、123 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **708 links / 0 broken**；CLI `--help` 包含新命令。

## 边界

- L2 完整 Provider 参数 Schema 仍未导出，Scene2DRender 的完整 RenderSpec Schema 尤其尚未形成；本任务没有伪造或降级 L2。
- `GetCapabilityDisclosure` 仅暴露当前声明目录与实时 registry 的只读说明；不授权、不安装、不调用 Provider、不写审计状态。
- 13.1 的 Host/Compiler 语义查询仍未接入；13.2 的真实 recipe/Slot、ToolGateway 与紧凑报告投影仍未接入。
- 本次只增加 Host API/CLI 查询与协议版本提升，不改变 Base B01–B10 范围或发布门禁。
