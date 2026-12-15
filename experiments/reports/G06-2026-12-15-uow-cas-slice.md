# G06 初始切片报告：SQLite UoW / CAS / 幂等

- 实验：G06 — 可靠执行初始切片
- 状态：in_progress（G06 整体未通过）
- 对应任务：`build-base-v092#1.6`（未完成）
- 计划：`experiments/plans/G06.md`
- 日期：2026-12-15（UTC+08:00）

## 目标与假设

用真实 SQLite 文件验证：跨表写入是否共享同一事务并在失败时全部回滚；base revision 的 CAS 是否只允许一个提交成功；重复请求是否返回原结果且不重复写入；同键不同请求是否冲突。

## 环境与版本

- Windows 11 64 位，32 GB RAM，Intel Ultra 9 275HX，RTX 5090 Laptop + Intel Graphics。
- `rustc 1.100.1` / `cargo 1.100.1`，stable-x86_64-pc-windows-msvc；`clippy`、`rustfmt` 已安装。
- 直接依赖：`rusqlite 0.44.0`（bundled）；`libsqlite3-sys 0.41.0`。锁文件：`experiments/Cargo.lock`。
- 测试使用本地临时 SQLite 文件，测试结束清理；未使用生产数据或网络。

## 输入与 Fixture

- 代码生成的 schema：`projects`、`revisions`、`idempotency`。
- 故障注入：SQLite trigger 在 head 更新或幂等记录插入时 `RAISE(ABORT)`。
- CAS 竞争：两个真实 SQLite 连接、同一 `base_revision`。

## 预登记阈值与结果

| 指标 | 预登记口径 | 实际结果 | 判定 |
|---|---|---|---|
| 失败回滚 | 失败后 0 个部分 revision/幂等记录 | 两个失败注入用例均为 0 | 通过 |
| CAS | 相同 base 仅一个提交成功 | 两个连接测试只有一个成功 | 通过 |
| 幂等重放 | 同键同请求返回原结果且不新增写入 | 重放返回 revision 1，行数不变 | 通过 |
| 幂等冲突 | 同键不同请求返回冲突 | 返回 `IdempotencyConflict` | 通过 |
| 可重复 | 测试可重复执行 | 7 个测试全部通过 | 通过 |

## 执行命令与实际结果

```text
cargo fmt --manifest-path experiments/Cargo.toml --all -- --check
-> exit 0

cargo clippy --manifest-path experiments/Cargo.toml --all-targets -- -D warnings
-> exit 0

cargo test --manifest-path experiments/Cargo.toml
-> 7 passed; 0 failed; 0 ignored

node experiments/tools/check-boundary.mjs
-> production manifests checked: 0; isolation check passed (vacuous)
```

## 失败、异常与未测项

- 本次切片未出现测试失败。
- 未测：单写 Host/IPC 与实例 epoch、Lease/心跳/旧 epoch 迟到结果、取消与提交竞争、Worker 进程树、Blob staging/rename、DB commit journal、启动恢复、磁盘不足/损坏、远程未知状态、WAL 与完整故障注入矩阵。
- 事务/崩溃证据不是跨进程强杀证据；不能替代完整 G06。

## 许可、安全与隐私

- 直接依赖 `rusqlite`（MIT）、捆绑 `libsqlite3-sys`（MIT）与 SQLite；锁定传递依赖许可证为 MIT/Apache-2.0/Zlib/Unicode-3.0 兼容组合。
- 测试只使用本地临时数据和合成请求，无真实素材、密钥或网络访问。

## 结论与下一步

- 结论：初始切片通过，仅证明真实 SQLite 上的 UoW/CAS/幂等基础语义；G06 整体保持 `in_progress`，任务 1.6 不勾选。
- 下一步：补 Host/IPC、租约围栏、取消/进程树、Blob/DB 崩溃点、并发竞态与 WAL/磁盘故障测试，再形成完整 G06 证据。
