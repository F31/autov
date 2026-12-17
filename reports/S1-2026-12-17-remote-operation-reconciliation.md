# S1 证据：远程操作持久化与未知对账

> 日期：2026-12-17（UTC+08:00）  
> 范围：S1 任务 7.8 的远程调用 journal、超时未知状态、未知预算保护、启动恢复与离线对账。  
> 结论：生产路径 `source.fetch` 在调用前持久化远程 operation；超时进入 `reconciling`，预算保留为 `unknown`，未知状态不自动重复提交。确认后可明确 `retry` 或 `fail`。任务 7.8 已满足；付费/异步远程 Provider 与供应商任务 ID 仍为后续 Provider 的接入边界。

## 实现

- **契约与 Schema**
  - [job.rs](../contracts/autov-contracts/src/job.rs)：新增 `RemoteOperation`、`RemoteOperationState::{Submitted, Succeeded, Failed, Unknown}` 与 `RemoteOperationResolution::{Retry, Fail}`；校验 operation id、请求指纹、预算账本关联、状态转换与 resolved 时间。
  - [schema.rs](../storage/autov-infra/src/schema.rs)：Schema 升级到 v14，新增 `job_remote_operations`，持久化 `operation_id`、Job/节点/attempt/lease epoch、provider、请求指纹、可选供应商任务 ID、状态、所属预算条目与错误；外键关联 `job_attempts`，并为 Job 查询和 unknown 查询建立索引。
  - [constraint-checks.json](../docs/architecture/constraint-checks.json)：`job_remote_operations` 归 `JobRepository` 单一写入。
  - [ports.rs](../contracts/autov-contracts/src/ports.rs)、[repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs)：提供插入、读取、更新、按 Job 列表与 unknown 列表操作；状态与错误使用 typed token/JSON 编码。
- **远程调用提交路径**
  - [job.rs](../components/autov-core/src/job.rs)：对 `source.fetch` 在调用 Provider 前插入 `Submitted` operation；operation id 由 Job、节点、attempt 和 lease epoch 确定，请求指纹来自节点参数的 canonical hash，预算条目来自 Job/Plan 的确定性预算 id。
  - 成功路径在节点结果提交的同一 DB 事务中把 operation 置为 `Succeeded`、预算置为 `committed`；已知失败路径在同一失败事务中把 operation 置为 `Failed`、预算置为 `released`。
  - [mod.rs](../providers/autov-providers/src/source_fetch/mod.rs)：`source.fetch` 超时映射为 `remote_timeout`，标记为不可自动重试；其他连接/传输错误保持原有已知失败语义。
- **未知状态与预算保护**
  - 超时时 attempt 置为 `failed`，Job 从 `Running` 进入 `Reconciling`，operation 置为 `Unknown`，预算保持 `Unknown`，ImportSession 关闭为失败；节点 staging 被清理。
  - `reconcile_remote_operation` 只接受 `Unknown` 且 Job 为 `Reconciling` 的 operation：
    - `retry`：确认远端未执行，operation 置为 `Failed`，Job 重新排队，预算不释放并保持 `Unknown`，下一次执行成功后由 `Unknown -> committed` 收口；
    - `fail`：确认失败，Job 置为 `Failed`，operation 置为 `Failed`，预算 `Unknown -> released`。
  - 同一 Job 存在多个未知远程 operation 时，只有全部 unknown 都确认后才改变 Job/预算状态。
- **启动恢复**
  - `recover_expired_leases` 在过期运行租约上发现 `Submitted`/`Unknown` 远程 operation 时，不把 Job 重新排队，而是把 attempt 失败、operation 置为 `Unknown`、预算置为 `Unknown`、Job 进入 `Reconciling`；恢复报告新增 `reconciling_job_ids`。
  - `recover_on_start` 只生成/拉起 `Queued` Job，`Reconciling` Job 不会被自动重新提交。
- **离线对账入口**
  - 新增 [autov-reconcile.rs](../apps/autov-app/src/bin/autov-reconcile.rs)：在 Host 停止并取得工作区 Host 锁后列出 unknown operation，或按 operator 确认执行 `retry`/`fail`。命令不会因 `retry` 自行启动 Host；下次 Host 启动时由恢复流程拉起已重新排队的 Job。

## 验证

- `cargo fmt --all -- --check`：通过。
- `cargo clippy --locked --workspace --all-targets -- -D warnings`：通过。
- `cargo test --locked --workspace -- --test-threads=1`：**222 passed, 0 failed, 2 ignored**。
- 专项验证：
  - `source.fetch` timeout 到 `remote_timeout` 的映射与不可自动重试：1 项通过；
  - timeout 后保持 `reconciling`、预算 `unknown`、不自动重试、确认 `retry` 后再执行成功：通过；
  - timeout 后确认 `fail`、预算释放、Provider 只调用一次：通过；
  - 启动恢复发现已提交远程 operation 时进入 `reconciling` 而非重新排队：通过；
  - 已知失败仍关闭 Job 并释放预算：通过；
  - Schema v14 迁移测试覆盖新表。
- 架构约束、Rust 质量审计、依赖/文档检查、安全扫描与供应链检查通过；当前 28 张 Schema 表、10 个 Repository、80 个生产 Rust 文件、455 个文本文件、123 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **643 links / 0 broken**。

## 边界

- Blob staging/rename、SQLite 快照、Blob journal 与 DB 崩溃点仍由任务 3.4/3.5 的既有证据覆盖；本报告新增的是远程 operation journal 与远程状态恢复路径。
- Base 的 `source.fetch` 是同步直链下载，没有供应商异步任务 ID；`provider_task_id` 字段已持久化并保持可选，当前生产调用记录为 `None`。今后接入异步/付费远程 Provider 时必须写入真实供应商任务 ID，不能把本地 operation id 冒充供应商任务 ID。
- Base 当前没有付费远程生成 Provider；未知预算状态机通过 Job 预算账本和 `source.fetch` 路径验证，金额仍来自 Plan/预算模型，未使用真实收费服务。
- 对账入口为离线 `autov-reconcile`，要求 Host 停止；没有新增 Host IPC/UI 对账协议，避免在本次任务中变更 Host 协议版本。
- 每个 Job/Plan 仍只有一个预算条目；`retry` 复用同一预算并保持 `Unknown`，不按 attempt 拆分费用。多 Host/多 Worker 的完整收费对账矩阵不在本任务范围。
- 任务 7.7 的 OS 文件 ACL/网络沙箱、更严格多 Worker 恢复矩阵与图像 asset resolver 仍未完成；7.7 保持未勾选。
