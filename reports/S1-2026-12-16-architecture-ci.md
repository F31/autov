# S1 证据：静态组件登记、目录边界与架构 CI

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 3.1 的 Rust 工作区目录边界、静态组件登记、依赖方向/反向依赖/循环依赖/实验隔离检查矩阵、违规 fixture 与 CI 接入。  
> 结论：工作区目录边界与组件登记已从脚本硬编码迁移到 `component-registry.json`；检查脚本验证登记、必需目录、禁止依赖、允许依赖、依赖环、实验目录和 OpenSpec；架构 workflow 已接入，本地等价命令全部通过。任务 3.1 按仓库内可验证项勾选；GitHub 托管 runner 未在本机执行。

## 实现

- **目录边界**
  - 保留 `apps/`、`kernel/`、`contracts/`、`components/`、`providers/`、`storage/`、`tests/`，并补齐 `adapters/`、`packs/` 边界说明：
    - [adapters/README.md](../adapters/README.md)
    - [packs/README.md](../packs/README.md)
  - `adapters` 不在 Base 内核中承载业务规则；`packs` 不嵌入可执行代码，后续包管理任务使用。
- **静态组件登记**
  - [component-registry.json](../docs/architecture/component-registry.json) 登记：
    - 6 个生产 workspace package 的目录、分层、允许的 workspace 依赖与禁止的外部依赖；
    - 必需目录列表；
    - 规则检查矩阵（目录、成员、domain 纯度、依赖方向、循环、实验隔离）。
- **自动化检查**
  - [check-dependencies.mjs](../tests/architecture/check-dependencies.mjs) 现在从组件登记读取规则并验证：
    - registry schema、必需目录、package 唯一性与依赖引用；
    - 生产 workspace 成员与目录匹配；
    - Domain/Application/Provider 禁止基础设施依赖；
    - workspace 反向依赖、越权依赖与依赖环；
    - 生产 package 不得位于 `experiments/`；
    - rule matrix 必填规则。
  - 违规 fixture 自检覆盖：
    - contracts → rusqlite；
    - core → infra；
    - providers → core；
    - providers → tauri；
    - kernel/core 依赖环；
    - app 位于 experiments 的目录违规；
    - 缺失必需目录的登记违规。
  - 自检输出：`detected 8 expected fixture violations`。
- **CI**
  - 新增 [architecture workflow](../.github/workflows/architecture.yml)：
    - 固定 Rust 1.100.1 与 Node 22；
    - 运行依赖检查自检、组件登记/依赖检查、实验边界检查和 OpenSpec strict。
  - 本机未启动 GitHub 托管 runner；workflow 中的等价命令全部以本地命令执行。

## 验证

- `node tests/architecture/check-dependencies.mjs --self-test`：通过，检测 8 个预期违规 fixture。
- `node tests/architecture/check-dependencies.mjs`：通过，6 个 workspace package 与组件登记一致。
- `node experiments/tools/check-boundary.mjs`：通过。
- OpenSpec strict：通过；Markdown 链接 583 links / 0 broken。
- 完整测试与架构检查的当前状态见 [Plan 观察证据](S1-2026-12-16-plan-observations.md)；本轮未修改 Rust 运行时。

## 边界

- CI workflow 已在仓库中配置，但本环境没有 GitHub 托管 runner，未声称远程 CI 已运行；本地等价命令与 fixture 已通过。
- 任务 3.8 的前端门禁仍未完成；3.6 的架构约束、3.7 的 Rust 质量门禁与 3.9 的供应链/安全基线已由 [架构约束证据](S1-2026-12-17-architecture-constraints.md)、[Rust 质量证据](S1-2026-12-17-rust-quality-gate.md) 与 [供应链与安全证据](S1-2026-12-17-supply-chain-security.md) 补齐。
- 7.7 的 Worker 输入句柄与租约过期迟到结果围栏已由 [Worker 输入句柄与迟到结果证据](S1-2026-12-17-worker-input-handles-late-result.md) 补齐；OS ACL/网络沙箱、更严格多 Worker 恢复矩阵仍未完成。7.8 的未知远程对账已由 [远程操作对账证据](S1-2026-12-17-remote-operation-reconciliation.md) 实现。
- 4.3、5.x、6.x、8.x、9.x、10.x、11.2–11.6 与 12.x 仍有未完成项。
