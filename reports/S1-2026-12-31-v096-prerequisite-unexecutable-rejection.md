# 13.3 不可执行共享前置的结构化拒绝（partial）

> 状态说明（2027-01-01）：本文件是 13.3 子审计的历史记录；文中“尚未完成/不勾选”描述当时状态。最终 Base 验收与架构取舍见 [13.3 最终验收汇总](S1-2027-01-01-v096-prerequisite-13.3-final-acceptance.md)。
## 新增验证

新增 Host 测试
`revision_prerequisite_plan_rejects_unavailable_provider_and_unsupported_nodes`：

### 1. 未安装 Provider 的纯 MediaProbe 前置

- 注册并固定 Recipe `recipe.prerequisite.uninstalled`：
  - optional branch `note` 引用一个 MediaProbe 纯计算前置；
  - effects = { LocalCompute }；
  - provider_id = `uninstalled-provider`（不在当前 default ProviderBuilds）。
- `CompileRevisionPrerequisites`：
  - 声明本身可编译，节点 pure_compute=true；
- `CreateRevisionPrerequisitePlan`：
  - 因 provider 未安装返回 `ErrorCode::UnsupportedCapability`；
  - 不生成 Preparation Plan，不伪造 provider 绑定。

### 2. 非 MediaProbe（MediaCompose）前置

- 注册并固定 Recipe `recipe.prerequisite.compose`：
  - optional branch `note` 引用一个 MediaCompose 前置；
  - 参数与输出合同为合法 MediaCompose 形状；
- `CompileRevisionPrerequisites`：
  - 节点 pure_compute=false（不属于纯计算可共享类别）；
- `CreateRevisionPrerequisitePlan`：
  - 因节点不是纯 MediaProbe 返回 `ErrorCode::UnsupportedCapability`；
  - 不把不可单节点执行的图伪造成 Preparation Plan。

测试辅助函数 `register_pinned_prerequisite_recipe` 负责：
- 写 Recipe JSON；
- 经 Host 受信任通道注册 PackDocument；
- 通过 `upgrade_pack_document(kind=Recipe)` 固定到新 Revision；
- 连续两次固定时在 base Revision pins 上追加新 Recipe pin。

## 实测

- `cargo test --locked --release -p autov-app --test component_pack_contract revision_prerequisite_plan_rejects_unavailable_provider_and_unsupported_nodes`：
  **1 passed**（0.06s）；
- workspace `cargo check --locked --release --workspace --all-targets`：通过。
- 未新增表、依赖、权限、Host API 或 MCP/CLI 工具。

## 尚未完成（13.3 不勾选）

- 两条分支在同一 Plan/Job 中真实消费共享输出；
- 跨 Plan Content/缓存复用与共享前后 Plan hash 一致的真实验证；
- 更完整的副作用/未知实现/未授权共享拒绝覆盖；
- V09-T07/T09 与 M1 完整证据。
