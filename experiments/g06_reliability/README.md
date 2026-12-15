# G06 可靠执行初始切片

本 crate 是 S0 G06 的隔离实验代码，只验证真实 SQLite 上的单事务、CAS、幂等重放与失败回滚语义。它不是正式存储实现，不会被生产 crate 引用。

## 已覆盖

- 跨表写入在同一个 SQLite 事务中完成：
  - `projects`（head revision）
  - `revisions`
  - `idempotency`
- `BEGIN IMMEDIATE` 事务、CAS 更新 `head_revision`、幂等重放、同键不同请求冲突。
- 通过 SQLite trigger 注入“更新 head 失败”“写入幂等记录失败”，验证所有先行写入回滚。
- 两个真实文件数据库连接竞争同一 base revision 时，只有一个成功；另一个收到 stale-base 错误。

## 使用的模式与边界

- **Unit of Work**：`apply_revision` 是一个事务边界，所有写入在提交前同属一个 SQLite 事务。
- **类型化结果与错误**：`ApplyOutcome`、`HarnessError` 显式区分应用成功、重放、CAS 冲突和幂等冲突。
- 刻意不引入 Repository trait、依赖注入框架或通用 UoW 抽象：当前实验只验证语义，生产端口与适配器需在 S0.5 契约冻结后实现，避免为假想替换提前抽象。

## 尚未覆盖（不能据此完成任务 1.6）

- 单写 Host、IPC、实例 epoch 与进程门闩；
- Lease 发放/心跳/过期、旧 epoch 迟到结果拒绝；
- 取消与最终提交竞争、Worker 进程树回收；
- Blob staging/rename、DB commit journal、启动恢复；
- 磁盘不足、损坏、远程状态未知与完整故障注入矩阵。

## 检查命令

```powershell
cargo fmt --manifest-path experiments/Cargo.toml --all -- --check
cargo clippy --manifest-path experiments/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path experiments/Cargo.toml
```

直接依赖 `rusqlite` 0.44.0（MIT，bundled libsqlite3-sys 0.41.0，SQLite bundled）；当前锁定的传递依赖许可证为 MIT、Apache-2.0、Zlib 与 Unicode-3.0 兼容组合。版本锁定见 `experiments/Cargo.lock`。
