# S1 证据：受管 Blob journal、恢复与一致性备份

> 日期：2026-12-17（UTC+08:00）  
> 范围：S1 任务 3.4 的受管 Blob 发布 journal、启动恢复、损坏/截断处理、Blob/工作区一致性备份与恢复。  
> 结论：Blob 发布现在先写 intent、原子 rename 后写 commit marker；启动恢复按内容地址决定清理或隔离 journal，且从不静默删除文件。新增经哈希校验的 Blob 备份/恢复，以及使用 SQLite `VACUUM INTO` 快照与工作区 manifest 的离线备份/恢复。任务 3.4 已按本地可验证项勾选。

## 实现

- **发布协议**
  - [blob.rs](../storage/autov-infra/src/blob.rs) 在 staging 文件和 `staging/` 内临时名之后：
    1. 写入 `journal/<token>.intent.json`，包含内容哈希、字节数、staging 文件名与记录时间；
    2. 原子 rename 到 `blobs/<sha256>`；
    3. 写入 `journal/<token>.commit.json`；
    4. 刷新目录并删除 intent/commit 记录。
  - 重复内容仍只校验并复用已发布 Blob；损坏的已存在内容不会被覆盖。
  - 没有新的数据库 schema；本任务收口时 schema 为 v13（后续任务 7.8 升级到 v14，见[远程操作对账证据](S1-2026-12-17-remote-operation-reconciliation.md)）。
- **启动恢复**
  - 内容地址已有效时，残留 intent/commit 被清理并计入恢复报告；不会把有效 Blob 变成候选垃圾。
  - 内容地址缺失或损坏、以及尚未发布但 intent/staging 存在时，journal、staging 文件移动到 `quarantine/`，并记录在 `BlobRecoveryReport`。
  - 格式错误或未知 journal 文件同样隔离；文件不会在恢复过程中被删除。
- **Blob 备份/恢复**
  - `FileBlobStore::backup_to` 先校验每个已提交 Blob，再写 `blobs/` 数据与带哈希的 `manifest.json`。
  - `FileBlobStore::restore_from` 先校验 manifest 哈希、Blob 清单和每个源文件，再写入目标 store；缺失或损坏时不会开始目标写入。
  - 备份会拒绝存在未清理 publish journal 的 store，避免把未提交内容混入一致性副本。
- **工作区备份/恢复**
  - [backup.rs](../storage/autov-infra/src/backup.rs) 使用 SQLite `VACUUM INTO` 生成一致性数据库快照，并组合 Blob 备份与工作区 manifest。
  - 工作区 manifest 记录 schema、数据库哈希、Blob manifest 哈希、Blob 数量与总字节数；恢复先核对数据库哈希和 Blob 清单，再写入新的 `.autov` 目录。
  - 备份拒绝存在非终态 Job 或活动 Lease 的工作区。
  - 离线入口 [autov-backup](../apps/autov-app/src/bin/autov-backup.rs)：`backup` 会先取得单写 Host 锁，要求 Host 停止；`restore` 只接受不存在 `.autov` 的新工作区。
- **故障注入**
  - Blob 测试构建提供受限的存储耗尽注入，验证 staging 写到中途失败时不会发布 Blob，且恢复会隔离残留。

## 验证

- `cargo fmt --all -- --check`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过。
- `cargo test --workspace -- --test-threads=1`：**213 passed, 0 failed, 2 ignored**。
- 新增或覆盖的测试：
  - Blob 发布后 journal 清理、commit marker 崩溃点、rename 后 intent 残留、rename 前 staging 残留；
  - 存储耗尽注入不发布 Blob；
  - Blob 备份/恢复、损坏源、损坏备份、未清理 journal 拒绝备份；
  - SQLite `snapshot_to` 一致性副本；
  - 工作区备份/恢复往返、数据库快照损坏拒绝、缺失 Blob 拒绝且备份中其他对象保留；
  - 既有 GC 根集测试 `gc_root_set_protects_jobs_plans_revisions_locks_and_delivered_artifacts` 继续保护活动 Job、锁定 Revision、保留根与已交付产物。
- `node tests/architecture/check-dependencies.mjs --self-test`、`node tests/architecture/check-dependencies.mjs`、`node experiments/tools/check-boundary.mjs`：通过。
- OpenSpec strict：通过；Markdown 链接 588 links / 0 broken。

## 边界

- “磁盘不足”由测试构建的写入耗尽注入模拟，不是对真实卷进行物理耗尽；生产 `io::Error` 路径与注入路径使用同一失败处理。
- Blob 备份清单包含全部已提交受管 Blob，是数据库引用集合的安全超集；未按数据库逐引用裁剪。
- 备份前需要停止 Host；离线 CLI 通过 Host 锁保证这一点，直接调用库 API 的调用者必须自行静默执行。没有在线恢复入口；恢复目标必须是新的 `.autov`。
- 本次没有新增 Host 在线备份命令；备份是离线运维能力，不改变单写 Host 与 Revision 权威。
