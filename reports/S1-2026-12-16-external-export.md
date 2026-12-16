# S1 证据：accepted 产物的外部路径导出

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 11.7 的外部路径导出：accepted AcceptanceReport 约束、临时文件与原子替换、显式覆盖确认、ExportReceipt 与脱敏、失败保护与 Blob 权威边界。  
> 结论：只有 accepted AcceptanceReport 中的必需产物可以导出；导出经可信 `autov-approve` 渠道，目标目录必须存在且不能位于 `.autov` 受管区域。写入先使用目标目录临时文件并验证 hash/字节数，再原子替换；覆盖已有目标需要 `--overwrite` 和可信交互确认。成功导出记录脱敏目标的 ExportReceipt，外部目录不新增 Blob/Content 事实。任务 11.7 已按现有验收项勾选。

## 实现

- **契约与存储**
  - [delivery.rs](../contracts/autov-contracts/src/delivery.rs) 新增 `ExportReceipt`，记录 Job、Acceptance、Artifact、hash、字节数、脱敏目标、覆盖标记、actor 与时间。
  - [api.rs](../contracts/autov-contracts/src/api.rs) 新增 `ExportArtifact` 与 `ListExportReceipts`。
  - [schema.rs](../storage/autov-infra/src/schema.rs) 升级到 Schema v11，新增 `delivery_export_receipts` 及按 Job/时间的索引。
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 的 `DeliveryRepository` 增加导出回执插入与查询。
  - [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 在共享 UoW 中持久化 JSON 回执。
- **导出约束**
  - [delivery.rs](../components/autov-core/src/delivery.rs) 新增 `authorize_artifact_export`、`record_export_receipt`、`list_export_receipts`：
    - 报告必须是 accepted；
    - 请求的 artifact 必须是报告必需输出之一；
    - 重新读取 Artifact 并校验 hash 与报告证据一致。
- **原子写入与脱敏**
  - [export.rs](../apps/autov-app/src/export.rs) 实现：
    - 只接受绝对路径，父目录必须已存在；
    - 拒绝指向 `.autov` 受管区域的目标；
    - 目标是目录/非普通文件时拒绝；已存在目标且未显式覆盖时返回授权错误；
    - 目标目录内创建唯一临时文件，流式复制并同时校验 SHA-256 与字节数，`sync_all` 后原子替换；
    - Windows 使用 `MoveFileExW`（`REPLACE_EXISTING` + `WRITE_THROUGH`），非 Windows 使用 rename/hard-link；
    - 失败时清理临时文件，原子替换失败前不触碰原目标；
    - receipt 只保存将 home 前缀替换为 `~` 的脱敏目标路径。
- **Host / CLI**
  - [service.rs](../apps/autov-app/src/service.rs) 接入可信导出与回执查询；`ExportArtifact` 加入可信审批 mutation 集合。
  - [autov-approve.rs](../apps/autov-app/src/bin/autov-approve.rs) 新增 `export --job <job-id> --artifact <artifact-id> --target <absolute-path> --actor <actor> [--overwrite]`，交互确认后执行。
  - [autov.rs](../apps/autov-app/src/bin/autov.rs) 新增 `autov exports <job-id>`。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**193 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- 新增集成测试（[acceptance_report_contract.rs](../apps/autov-app/tests/acceptance_report_contract.rs)）：
  - 普通 IPC 导出返回 `AuthorizationRequired`；可信渠道成功导出 accepted 产物，目标内容与受管 Blob hash/长度一致；
  - `ListExportReceipts` 返回已持久化回执，脱敏目标非空；
  - 导出前后 Blob 列表数量不变，外部目标不成为 Blob 权威；
  - 已有目标未显式覆盖时可信导出仍被拒绝，原文件保持旧内容；
  - 覆盖参数存在但渠道不可信时仍被拒绝，原文件保持不变；
  - 可信覆盖成功后 receipt 标记 `overwritten=true`，目标内容替换为新产物；
  - 源 Blob 缺失导致导出失败时，已有目标文件内容保持不变；
  - 脱敏单元测试验证 home 前缀变成 `~`。
- 既有 AcceptanceReport、Job/Plan/Revision、Grant/预算与启动事务测试继续通过：
  - [acceptance_report_contract.rs](../apps/autov-app/tests/acceptance_report_contract.rs)
  - [start_transaction_contract.rs](../apps/autov-app/tests/start_transaction_contract.rs)
  - [approval_channel_contract.rs](../apps/autov-app/tests/approval_channel_contract.rs)
- Schema 测试覆盖 v11 表。
- 其他检查：
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 504 links / 0 broken；`git diff --check` 通过。

## 边界与未闭合项

- 导出仅支持 Production AcceptanceReport 中的 accepted 必需产物；未接受、技术失败或未完成报告都不能导出。
- 当前没有队列/后台重试；每次导出是同步可信操作。若文件原子替换成功但随后 receipt 数据库写入失败，文件已替换但没有回执；此路径未声明为崩溃一致。
- PublishKit 的版本化完整目录、字幕/封面/metadata/provenance 与 changes.json 仍属于任务 11.4；本轮只完成单个外部路径导出。
- 目标覆盖需要可信渠道与显式标志，尚未实现桌面 UI 的覆盖确认对话框；当前可信入口是 `autov-approve`。
- 导出当前要求 accepted AcceptanceReport 和可信渠道，但尚未调用 RightsRecord 的商用/分发/署名检查，也未自动登记为已交付保留根；相关 Rights 集成缺口保留在 [Rights/GC 证据](S1-2026-12-16-rights-gc.md) 的边界中。
- 11.2 Q0/Q1 质量检查、11.3 DeliveryProfile/变体、11.4 PublishKit、11.5 ScenarioKit 与 11.6 来源审阅仍未完成。
- 4.3（PPTX/PDF）、5.x 创作、6.x 媒体/编译器、7.3/7.6–7.9 剩余项、8.x 桌面/MCP 与 12.x 发布验收仍未完成。
