# 实验报告：G06 — Host 锁 / 实例 epoch / Lease 围栏切片

> 状态：in_progress（G06 整体未通过；本次切片通过）
> 对应任务：build-base-v092#1.6（未完成、未勾选）
> 计划与预登记阈值：experiments/plans/G06.md
> 日期/时区：2026-12-15（UTC+08:00）
> 执行者：G06 隔离夹具子任务（g06-host-reliability）
> 代码位置：experiments/g06_reliability/
> 基线：工作树 HEAD `4e3a0e5`；本次只改动 `experiments/g06_reliability/` 并新增本报告。

## 1. 目标与假设

在既有真实 SQLite UoW/CAS/幂等切片之上，向 M0 Critical Core Host 的可靠执行要求推进一个连贯、可测试的切片：

1. 单写工作区所有权 / Host 锁；
2. 持久化实例 epoch 及其轮转；
3. lease 发放、心跳、过期回收、旧 lease/旧 host epoch 迟到结果拒绝；
4. 取消与结果提交的原子竞争、终态不回退；
5. 进程级竞争与进程终止故障注入。

范围假设：

- 实验代码放在隔离的 `experiments/g06_reliability/`，不进入生产 Runtime、正式数据库或正式 Job 执行器。
- 用真实 SQLite 文件、真实 OS 文件锁、真实操作系统进程、真实线程竞争与 SQLite trigger 故障注入取证；不以内存 mock 充当恢复/围栏证据。
- 不把全量 Host/IPC、Worker 进程树、Blob/DB 崩溃一致性或完整 G06 矩阵纳入本次结论。

## 2. 环境与版本

- 操作系统/架构：Microsoft Windows 11 家庭版 中文版 10.0.26300（64 位）。
- CPU/RAM：Intel(R) Core(TM) Ultra 9 275HX；可见内存 31.4 GB。
- 构建工具与版本：`rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)`，`stable-x86_64-pc-windows-msvc`；LLVM 23.1.5。
- 直接依赖：`rusqlite 0.44.0`（`bundled` feature），`libsqlite3-sys 0.41.0`；锁文件 `experiments/Cargo.lock`。本次没有新增第三方依赖。
- 新增能力使用标准库：`std::fs::File::try_lock`/`unlock`（Rust 1.89+ 稳定 API）、`std::process`、`std::thread`、`std::sync`、`std::time`。
- 外部服务/模型：无。
- 网络/隔离：无网络访问；所有测试在系统临时目录下创建并清理独立工作区，不接触生产数据、密钥或真实素材。

### OS 原语探测

使用本机工具链探测了 Windows 上可用的互斥与 IPC 原语：

```text
File::try_lock 同进程双句柄探针：
first try_lock: Ok(())
second try_lock same process: Err("WouldBlock")
after drop first, second retry: Ok(())

命名管道命名空间：\\.\pipe\ 下可见 658 个条目
```

- `std::fs::File::try_lock` 在 Windows 上由 `LockFileEx` 字节范围锁实现，锁随打开的句柄/进程生命周期由 OS 释放；本切片据此实现 Host 锁，不把锁文件存在当作进程存活证明。
- Windows 命名管道在 OS 层可用，但本切片**未实现**用户私有命名管道 IPC、管道安全描述符/ACL 或 SDK 级握手。补充尝试的 PowerShell `NamedPipeServerStream` 回环探针在 30 秒内未返回并被终止；未据该探针得出任何 IPC 结论。

## 3. 输入与 Fixture

| Fixture | 来源/许可 | 哈希 | 参数 |
|---|---|---|---|
| 临时工作区目录 | 测试运行时在 `%TEMP%` 生成；测试结束删除 | 无静态文件（运行期生成） | 名称含 pid + 原子序号，避免并行冲突 |
| `.autov/host.lock` | 实验代码创建的空锁文件 | 无静态内容 | `File::try_lock` 独占锁；文件保留到释放后，内容不参与判断 |
| `.autov/workspace.sqlite` | 实验代码生成的 SQLite schema | 运行期生成 | `workspace_host`、`jobs`、`job_nodes`、`job_attempts` |
| `g06_host_probe` 子进程 | `src/bin/g06_host_probe.rs` | 见源码哈希表 | `hold` 模式：持锁/等待 gate；`submit` 模式：以指定 epoch token 提交 |
| SQLite 失败 trigger | 测试内 `CREATE TRIGGER` | 无静态文件 | 在 `UPDATE jobs` 时 `RAISE(ABORT, ...)` |
| 并发竞争 fixture | 两个真实连接 + `std::sync::Barrier` | 无静态文件 | 取消与提交同时发生，20 次迭代 |

执行时的源码哈希（SHA-256）：

| 文件 | SHA-256 |
|---|---|
| `src/lib.rs` | `07cf9ed5a1d79fe712f573d4d852248eea4bfb34b9634e4038b0a6440d22a968` |
| `src/workspace.rs` | `03bf8f628302c077d4792d91eb020d084b1346e2791210856df83828916cff4f` |
| `src/lease.rs` | `4105a4eb55d12620697089acc3ce4464c5821f5f4379fb8b76a4ae9c8682e0e7` |
| `src/bin/g06_host_probe.rs` | `b4c01fe04b42bd1f6ca86338db9bf46f2139a32069095c3348cecd00ab4ba498` |
| `tests/host_lock.rs` | `9fbce02037e4aaf01e005e81a3a8db3ac1cf8124c0d9ecd3682917d660a2643f` |
| `tests/lease_fencing.rs` | `6dffd82a3d312c1a3e4c13054b58c2dbc4c4a033674c2a67958dace1c5bb87f7` |
| `tests/unit_of_work.rs` | `73a77fde1807871213b549967df678409825eb20b123e6ec002ca59b758b3d4a` |

## 4. 预登记阈值与结果

G06 计划中的总体门禁（0 个部分提交、0 个重复有效产物、0 个未授权/伪成功、取消/进程树、Blob/DB 各崩溃点、远程未知等）仍需完整矩阵验证；下表只对本次切片逐项对照并明确未覆盖项。

| 指标 | 预登记口径 | 实际结果 | 判定 |
|---|---|---|---|
| 单写 Host | 同一 workspace 同一时刻只有一个可写 Host；第二 owner 被拒绝 | 同进程第二 `WorkspaceHost::open` 返回 `WorkspaceLocked`；两个真实子进程经 gate 竞争，结果恰好 1 个 `acquired 1`、1 个 `locked` | 通过 |
| Host 锁释放 | 持有进程被终止后 OS 释放锁，不得依赖锁文件存在 | 父测试 kill 持有子进程后，父进程成功获取锁且 epoch 从 1 到 2 | 通过 |
| 实例 epoch | 被拒绝的 Host 不推进 epoch；重新获取时严格递增 | 拒绝路径后数据库 epoch 仍为 1；drop 后重新获取为 2；旧 host 连接全部被 epoch 拒绝 | 通过 |
| 旧 epoch 拒绝 | 旧 host 连接/进程的 heartbeat、submit、cancel、claim 全部失败且不改变状态 | 旧连接 4 类操作均返回 `OldHostEpoch { supplied: 1, current: 2 }`；旧 epoch 的独立子进程提交返回 `error old_host_epoch`，job/attempt 保持运行、无结果 | 通过 |
| Lease 围栏 | 存活 lease 不可抢占；过期可回收；旧 attempt 迟到结果被拒绝、不覆盖当前结果 | 存活 lease 返回 `LeaseStillActive`；过期边界回收生成 attempt 2/lease epoch 2；旧 attempt 的 heartbeat/submit 返回 `LeaseSuperseded`；当前结果提交后旧结果仍被拒绝 | 通过 |
| 心跳与过期 | 仅当前 lease 可续租；`now >= expires_at_ms` 即过期；被拒绝的心跳不写库 | 到期边界心跳和提交均返回 `LeaseExpired`；expiry 保持原值；真实时钟 80 ms TTL + 220 ms sleep 后可回收并提交 | 通过 |
| 取消与提交竞争 | 只有一个终态；终态不回退；取消后迟到结果被拒绝 | 20 次 barrier 竞争 × 3 轮，两路径均出现；三轮输出 `submit_won=4, cancel_won=16`、`submit_won=7, cancel_won=13`、`submit_won=7, cancel_won=13`；每次均为 `succeeded` 或 `cancelled` 单一终态 | 通过 |
| 故障注入回滚 | 提交事务内注入失败后不得留下部分提交 | job 更新 trigger 中止后，attempt、node、job 均保持 running、结果为空；移除 trigger 后重试成功 | 通过 |
| 既有切片回归 | 保留原 UoW/CAS/幂等测试并继续通过 | `unit_of_work` 7 个测试全部通过 | 通过 |
| 真实多进程证据 | 至少两个真实 OS 进程竞争同一 workspace | `host_lock` 测试通过真实子进程 helper 完成锁竞争、终止释放、旧 epoch 提交拒绝 | 通过 |
| IPC/SDK 握手 | 用户私有命名管道/协议握手、取消消息 | 未实现 | `not_run` |
| Worker 进程树 | Job Object/进程树取消与资源回收 | 未实现 | `not_run` |
| Blob/DB 崩溃点 | staging/rename/DB journal 各崩溃点与启动恢复 | 未实现 | `not_run` |
| 磁盘不足/损坏、远程未知 | 安全失败、对账、未知费用保留 | 未实现 | `not_run` |

## 5. 执行命令与实际轨迹

最终验证命令（均在仓库根目录 `E:\projects\autov` 执行）：

```text
cargo fmt --manifest-path experiments/Cargo.toml --all -- --check
-> exit 0

cargo clippy --manifest-path experiments/Cargo.toml -p autov-g06-reliability --all-targets -- -D warnings
-> Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.27s
-> exit 0，无警告

cargo test --manifest-path experiments/Cargo.toml -p autov-g06-reliability
-> tests/host_lock.rs: 4 passed; 0 failed
-> tests/lease_fencing.rs: 8 passed; 0 failed
-> tests/unit_of_work.rs: 7 passed; 0 failed
-> 共 19 passed; 0 failed; 0 ignored
-> exit 0

cargo test --manifest-path experiments/Cargo.toml
-> 完整实验 workspace 测试：exit 0；除 G06 外 G01/G02 现有测试亦通过

node experiments/tools/check-boundary.mjs
-> Production manifests checked: 0
-> Experiment packages: g01-lumina-adapter-probe, g01-r1-text-probe, autov-g01-skia-spike, autov-g02-media, autov-g06-reliability, autov-glink-security, rustlsprobe
-> No production manifests exist yet; boundary check passes vacuously.
-> Experiment isolation check passed.
```

取消/提交竞态单独重复运行（`--nocapture`）的实际输出：

```text
cargo test --manifest-path experiments/Cargo.toml -p autov-g06-reliability --test lease_fencing cancel_and_submit_race_has_one_terminal_state -- --nocapture

cancel/submit race over 20 iterations: submit_won=4, cancel_won=16
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.65s

cancel/submit race over 20 iterations: submit_won=7, cancel_won=13
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.70s

cancel/submit race over 20 iterations: submit_won=7, cancel_won=13
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.68s
```

`File::try_lock` 原语探针的实际输出见第 2 节。OS 的命名管道回环探针未完成并已终止，见第 6 节。

## 6. 失败、异常与未测项

| 项 | 现象/原因 | 处置 | 是否保留 |
|---|---|---|---|
| 命名管道回环探针 | PowerShell `NamedPipeServerStream` 双向回环在 30 秒内未返回，后台作业被终止 | 不作为 IPC 可用性/实现证据；本切片不改用未经验证的 IPC 路径 | 是（失败记录保留） |
| 初次编译失败 | `WorkspaceHost` 派生 `Debug` 时 `HostLock` 未实现 `Debug`；测试中的 `Result<CancelOutcome, LeaseError>` 不能用 `assert_eq!` 比较 | 补充 `Debug` 派生、改用显式 match 断言后重新运行 | 是（过程记录） |
| Clippy 初次失败 | `OpenOptions` 同时使用 `create(true)` 但未显式声明 `truncate`，触发 `suspicious_open_options` | 增加 `.truncate(false)` 后重新运行 clippy 通过 | 是（过程记录） |
| 最终自动化测试失败 | 无 | 所有测试通过 | — |
| SDK/命名管道 IPC 握手 | 未实现；当前 helper 直接打开 SQLite 并通过 lease/host epoch 围栏模拟 Host 用例路径，不等同于生产 IPC，Worker 在生产中也不应持有 DB 写凭据 | 在 README、报告和总结中明确为未完成项 | 是（`not_run`） |
| Windows 进程树 | 未实现 Job Object/进程树回收、超时与资源限制 | 保留为 G06 阻塞项 | 是（`not_run`） |
| Blob/DB 崩溃一致性 | 未覆盖 staging/rename/commit journal/启动恢复；本次只覆盖 SQLite 事务失败回滚 | 保留为 G06 阻塞项 | 是（`not_run`） |
| 多节点调度与 checkpoint | 目前 fixture 是单 Job 单节点；未验证多节点完成判定、checkpoint、重试、取消传播 | 明确为切片简化，不据此宣称完整 Job 状态机 | 是（`not_run`） |
| 磁盘不足/损坏、远程未知 | 未注入磁盘配额/坏文件或远程未知状态 | 保留为 G06 阻塞项 | 是（`not_run`） |
| 跨平台与压力 | 仅在 Windows 11 上运行；未做长时间 soaks、高并发连接数、WAL 场景测试 | 保留为后续证据 | 是（`not_run`） |

## 7. 许可、安全与隐私

- 依赖/素材许可：直接依赖 `rusqlite 0.44.0`（MIT，`bundled`）与 `libsqlite3-sys 0.41.0`（MIT）；捆绑 SQLite 为 public domain。G06 依赖闭包中的传递依赖许可证核查结果为 MIT、MIT OR Apache-2.0、MIT/Apache-2.0 与 Zlib（包括 `bitflags`、`fallible-iterator`、`fallible-streaming-iterator`、`hashlink`、`hashbrown`、`foldhash`、`smallvec` 等；详见 `cargo tree`/`cargo metadata` 与 `experiments/Cargo.lock`）。本次未新增依赖。
- 安全隔离/权限：实验只在 `experiments/` 隔离 workspace 内；生产 manifest 检查 0 个且不引用实验包。未监听 TCP、未创建命名管道服务、未执行外部脚本/插件。
- 密钥与日志脱敏：测试只使用本地临时 SQLite、空的锁文件与合成哈希（`sha256:...`），不含密钥、令牌、真实用户数据；报告不包含敏感路径内容。
- 数据来源与授权：无外部素材、无网络下载、无付费/外发操作；锁文件与 SQLite 均为测试运行时生成并在测试结束清理。
- 已知安全边界：Host 锁只证明当前进程持有锁；它不等同于沙箱，不阻止同用户其他进程直接访问 SQLite 文件（生产需要文件权限/受控句柄与 IPC 路径）。helper 直接写 SQLite 仅存在于隔离实验。

## 8. 结论与下一步

- 结论：本次切片通过（部分结果，`in_progress`）。已取得单写 Host 锁、实例 epoch、lease/heartbeat/过期回收、旧 epoch 与旧 attempt 结果拒绝、取消/提交竞争、SQLite 失败回滚与真实多进程竞争证据。
- 不能据此宣称 G06 通过或任务 1.6 完成；G06 保持 `in_progress`，任务 `build-base-v092#1.6` 不勾选。按任务约束未修改 `experiments/registry.yaml`、`experiments/plans/G06.md`、G01/G02 目录与 OpenSpec tasks。
- 证据位置：`experiments/g06_reliability/`（源码、测试、helper 二进制与 README）及本报告。
- 需要 ADR/设计修订的事项：本切片未改变生产架构、Schema 或发布边界；后续若把命名管道 ACL、租约协议或 Job 状态机固化为生产契约，必须按设计/ADR 与 S0.5 契约冻结流程推进。
- 下一步任务与遗留问题：
  1. 实现用户私有 SDK 级 IPC 握手（命名管道安全描述符限制到当前用户、协议版本、连接认证、请求取消/超时、断线语义），替换 helper 的直连 SQLite 模拟写路径；
  2. 实现 Worker 进程树回收（Windows Job Object）、超时、资源限制与取消传播；
  3. 补齐多节点 Job 调度/checkpoint/重试、Blob staging/rename 与 DB commit journal、启动恢复、磁盘不足/损坏与远程未知对账；
  4. 扩展压力/并发与跨平台测试，并把生产实现前的契约、依赖与安全检查纳入 S0.5/后续 Base 任务。

## 9. 架构漂移自查（开发规范 §11）

1. **架构偏移**：未新增生产架构层、核心组件、Runtime、数据库、工作流引擎或独立服务；SQLite/锁/lease 都在隔离实验 crate 内，生产依赖为空。
2. **职责越界**：Host 锁、epoch、lease 围栏属于基础设施实验；未把业务规则放入 UI/Adapter，也未实现第二套生产 Job 状态机。helper 仅用于实验取证。
3. **状态双写**：`workspace_host` 是实验内唯一 epoch 记录；lease/attempt/job 状态通过 SQLite 事务单写；没有第二可写版本或私有生产表访问。
4. **循环与反向依赖**：仅依赖标准库与既有 `rusqlite`；实验 crate 不被生产 manifest 引用，边界检查通过。
5. **重复实现**：未在生产代码中新增第二套实现；实验中的 fencing 逻辑不冒充生产 Job/Host 实现。
6. **过度设计**：只增加类型化值/错误、一个最小 helper 二进制与真实测试；未引入 Repository trait、框架或通用服务。
7. **技术路线变化**：使用已批准技术基线（Rust + SQLite/文件系统）和标准库 OS 锁；未新增依赖、未切换渲染/存储/IPC 路线；生产 IPC 路线仍待设计。
8. **边界与证据**：范围限定为 G06 任务 1.6 的隔离子切片；G06 状态、任务勾选、OpenSpec 与共享 registry/plan 保持不变；未覆盖项明确标为 `not_run`，未伪造完成。
