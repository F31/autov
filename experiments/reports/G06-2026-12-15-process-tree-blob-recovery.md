# 实验报告：G06 — Worker 进程树取消与 Blob 恢复切片

> 状态：in_progress（G06 整体未通过；本轮两个切片通过）
> 对应任务：build-base-v092#1.6（未完成、未勾选）
> 计划与预登记阈值：experiments/plans/G06.md
> 日期/时区：报告文件名按任务约定为 2026-12-15；实际执行时间为 2026-12-16 00:20–00:36（UTC+08:00）
> 执行者：G06 隔离夹具子任务（g06-host-reliability）后续切片
> 代码位置：experiments/g06_reliability/
> 基线：工作树 HEAD `27ea000`（期间存在其他并行实验改动；本次未触碰共享 registry/plan/G01/G02 或 OpenSpec tasks）
> 前置证据：experiments/reports/G06-2026-12-15-host-lease-slice.md
> 依赖锁变更：experiments/Cargo.lock 仅增加 G06 的直接依赖边 `sha2` 与 `windows-sys`

## 1. 目标与假设

在保留既有 Host 锁/epoch/lease/UoW/CAS/幂等切片的前提下，继续完成两个任务 1.6 剩余区域：

1. **Windows Worker 进程树取消**：使用真实 child/grandchild 进程和 OS Job Object，验证超时、kill、
   kill-on-close 与部分失败场景下的整树回收。
2. **Blob 提交与启动恢复**：使用真实文件与 SQLite，验证 staging -> 原子 rename -> DB
   commit journal/intent -> artifact 登记，并在各崩溃点后运行启动恢复。

范围假设：

- 两个区域都做成隔离实验切片，不进入生产 Host/Worker/Blob 实现；不提升任何任务或 OpenSpec 状态。
- 进程树使用真实 OS 进程与 Windows Job Object；Blob 使用真实磁盘文件、真实 SQLite 文件、真实
  子进程硬退出（`process::exit(70)`，不运行 Rust Drop 清理）模拟崩溃点。
- 不使用 mock 替代恢复/围栏/进程终止证据。
- 报告只对实际执行并记录的项作通过判断，未完成或未运行的项明确保持 `not_run`。

## 2. 环境与版本

- 操作系统/架构：Microsoft Windows 11 家庭版 中文版 10.0.26300（64 位）。
- CPU/RAM：Intel(R) Core(TM) Ultra 9 275HX；可见内存 31.4 GB。
- 构建工具与版本：`rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)`，
  `stable-x86_64-pc-windows-msvc`；LLVM 23.1.5。
- 依赖：
  - 既有直接依赖：`rusqlite 0.44.0`（MIT，`bundled`）、`libsqlite3-sys 0.41.0`（MIT）。
  - 本次新增直接依赖：`sha2 0.10.9`（MIT OR Apache-2.0）用于真实 SHA-256 内容哈希；
    `windows-sys 0.61.2`（MIT OR Apache-2.0，仅 Windows target）启用
    `Win32_Foundation`、`Win32_Security`、`Win32_Storage_FileSystem`、
    `Win32_System_JobObjects`、`Win32_System_Threading`。
  - G06 依赖闭包新增传递依赖：`cfg-if 1.0.5`、`cpufeatures 0.2.17`、`digest 0.10.7`、
    `block-buffer 0.10.4`、`crypto-common 0.1.7`、`generic-array 0.14.7`、`typenum 1.20.1`、
    `version_check 0.9.5`、`windows-link 0.2.1`；许可证核查结果为 MIT、MIT OR Apache-2.0、
    MIT/Apache-2.0 或 Zlib 兼容组合。
  - `experiments/Cargo.lock` diff 仅为 G06 包依赖列表增加 `sha2`、`windows-sys`；未改其他
    crate 的锁定版本。新增依赖仅用于隔离实验，生产依赖未变化。
- 外部服务/模型/网络：无；全部测试使用本地临时目录、本地 SQLite 与本地 OS 进程。
- OS 原语：
  - Job Object：`CreateJobObjectW`、`SetInformationJobObject`
    （`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）、`AssignProcessToJobObject`、`TerminateJobObject`。
  - 进程存活查询：`OpenProcess` + `WaitForSingleObject`（`SYNCHRONIZE`）。
  - 文件提交：`std::fs::rename`（同卷 staging -> Blob）；staging 文件 `sync_all`。
  - 未使用命名管道 IPC；该区域仍属前一轮报告记录的未完成项。

## 3. 输入与 Fixture

| Fixture | 来源/许可 | 哈希 | 参数 |
|---|---|---|---|
| 临时 workspace | 测试运行时在 `%TEMP%` 生成；Drop 清理 | 运行期生成 | 按测试名 + pid + 原子序号隔离 |
| `g06_worker_probe` | 本次新增实验 fixture | 见源码哈希表 | `root/child/grandchild` 递归生成真实进程树，写 PID 文件；root 等待 gate 后才创建子进程 |
| `g06_blob_probe` | 本次新增实验 fixture | 见源码哈希表 | 在 `after_staging`/`after_intent`/`after_rename`/`after_registration` 硬退出，退出码 70 |
| Blob 内容 | 测试内合成字节串 | 运行期 SHA-256（64 hex） | 存入 `.autov/staging/<hash>.part`，rename 到 `.autov/blobs/<hash>` |
| SQLite schema | `initialize_blob_schema` 创建 | 运行期生成 | `blob_intents(artifact_id, blob_hash, state, created_at_ms)`、`artifacts(artifact_id, blob_hash, state, registered_at_ms)` |
| SQLite trigger | 测试内 `CREATE TRIGGER` | 运行期生成 | `blob_intents` 更新为 committed 时 `RAISE(ABORT, ...)` |
| 进程 gate / PID 文件 | 测试与 helper 通过文件协调 | 运行期生成 | gate 避免父进程赶在 Job 挂载前创建子进程；PID 文件用于真实 OS 存活查询 |

执行时的源码哈希（SHA-256）：

| 文件 | SHA-256 |
|---|---|
| `src/blob.rs` | `7a5a8efa03119f8a8464eca5946704ff2e9b757ebe3dd5c5bb54cb189f2c24ef` |
| `src/process.rs` | `b204338385ee28603cf8666f1175233a71d78713d86453b347c6d0c173aa9686` |
| `src/bin/g06_blob_probe.rs` | `b44ce9a7a239e9a6845cef8e7798957d1ca9bac2c41815f8e99e1cc99d0c0691` |
| `src/bin/g06_worker_probe.rs` | `56f138b5e3cca281e4859510da21652d7151ce477c6f5cee39a7603e6bc47031` |
| `tests/blob_recovery.rs` | `f571c05d5f62fcc938aa40e483d3c5e2889522b7f8212236a04451792de97b78` |
| `tests/process_tree.rs` | `47c306f9c2403eac2f0add4a559e451567b745326059b078f13cade37c618cb7` |
| `src/lib.rs` | `88f4bfc26e3f41c84ac8812472595ea4c2e2c5bf7087e9efbd3f6a84b070f733` |
| `src/workspace.rs` | `b15c8c7d16f7d2c5a3b4d02fc247393015022c0836b545f5f39493fc5feba5b1` |
| `Cargo.toml` | `a44546207da43bf0cbdb231b6005eb9861b18814b2c99444da006388e9670238` |
| `README.md` | `4cdc98824785364d76d869bb7dcd7d2459d2853acf5ffd6d3ce88b73c7a41b1b` |

既有 `tests/host_lock.rs`、`tests/lease_fencing.rs`、`tests/unit_of_work.rs` 未修改，保持上一轮证据与断言。

Root 集成改动（不改变运行逻辑）：为 `process.rs` 的所有 Win32 `unsafe` 块补充了 SAFETY 不变量注释，并将 `Cargo.toml` description 更新为本切片范围；随后重新运行 G06 测试。上表 hashes 为更新后的源码哈希。

## 4. 预登记阈值与结果

G06 计划中的完整门禁仍需 Blob/DB 与启动恢复、取消/进程树、未知远程等全矩阵验证；下表对照本轮切片。

| 指标 | 预登记口径 | 实际结果 | 判定 |
|---|---|---|---|
| 真实进程树 | root 创建 child，child 创建 grandchild；均为真实 OS 进程 | 4 个进程树测试通过；PID 文件、`OpenProcess`/`WaitForSingleObject` 验证真实存活与退出 | 通过 |
| 显式 kill | `TerminateJobObject` 杀掉整棵树 | root/child/grandchild 全部退出；root 退出码 4660（0x1234），3 轮重复通过 | 通过 |
| kill-on-close | 关闭唯一 Job 句柄触发 `KILL_ON_JOB_CLOSE` | 不调用显式 terminate，仅 drop Job 句柄，三个进程全部退出；3 轮重复通过 | 通过 |
| 超时 | 等待超时后进程仍存活，再终止整树 | 150 ms 等待返回“未退出”；root/child/grandchild 均存活；随后 terminate(124) 全部退出，root 退出码 124 | 通过 |
| 部分失败 | root 提前退出但 child/grandchild 仍存活时，Job 仍回收剩余进程 | root 正常退出 0；child/grandchild 确认存活；Job terminate(0x0BAD) 后两者全部退出 | 通过 |
| staging 崩溃 | staging 写完后进程硬退出；恢复不得产生 artifact | 恢复隔离 1 个 staging 文件，intent=0、artifact=0；二次恢复无新增隔离 | 通过 |
| intent 崩溃 | intent 已持久化但未 rename；恢复不得提交 | intent 变为 `aborted`，staging 隔离 1 个，artifact=0；恢复幂等 | 通过 |
| rename 后崩溃 | final Blob 已存在但未登记 artifact；恢复不得伪成功 | intent 变为 `orphaned`，final Blob 隔离 1 个，artifact=0；二次恢复无新增隔离 | 通过 |
| 登记后崩溃 | artifact 与 intent 已提交；恢复验证字节 | `verified_artifacts=["artifact-1"]`，damaged=0，quarantined=0；二次恢复仍验证通过 | 通过 |
| DB 提交失败 | 事务内注入失败必须回滚 artifact 与 intent 状态 | `BlobError::Sqlite` 返回后 artifact 不存在、intent 仍 staged、final Blob 仍在；恢复隔离 Blob 并把 intent 标为 orphaned | 通过 |
| 已登记缺失 | 登记 artifact 后删除 Blob；恢复报告损坏，不标成功 | artifact 标为 `damaged`，finding reason=`Missing`，无 verified | 通过 |
| 已登记损坏 | 篡改已登记 Blob 字节 | artifact 标为 `damaged`，reason=`HashMismatch`，损坏 Blob 隔离保留 | 通过 |
| 共享 Blob | 相同内容被第二个 artifact 的 abandoned intent 引用时，不得隔离已登记 Blob | artifact-1 保持 ready/verified；artifact-2 intent 为 aborted；Blob 保留，无隔离 | 通过 |
| staging 哈希校验 | staging 篡改后被 intent 记录拒绝 | `HashMismatch` 拒绝，intent 未创建；恢复隔离被篡改 staging | 通过 |
| 既有证据回归 | Host/lease/UoW 既有测试不得回归 | `host_lock` 4、`lease_fencing` 8、`unit_of_work` 7 全部通过 | 通过 |
| 完整 workspace 回归 | 所有 experiments crate 的测试 | 子代理首次尝试被无关 G01 构建阻塞后终止；root 随后重新运行 `cargo test --manifest-path experiments/Cargo.toml`：G02 17 项、G06 33 项，共 50 passed / 0 failed | 通过（root 复跑） |
| 跨平台/压力 | 非 Windows、长时压力 | 未运行 | `not_run` |
| 磁盘不足/损坏/远程未知 | 配额、坏 FS、未知远程对账 | 未运行 | `not_run` |

## 5. 执行命令与实际轨迹

最终 G06 验证命令（仓库根目录 `E:\projects\autov`）：

```text
cargo fmt --manifest-path experiments/Cargo.toml --all -- --check
-> exit 0

cargo clippy --manifest-path experiments/Cargo.toml -p autov-g06-reliability --all-targets -- -D warnings
-> exit 0，无警告

cargo test --manifest-path experiments/Cargo.toml -p autov-g06-reliability
-> tests/blob_recovery.rs: 10 passed; 0 failed
-> tests/host_lock.rs: 4 passed; 0 failed
-> tests/lease_fencing.rs: 8 passed; 0 failed
-> tests/process_tree.rs: 4 passed; 0 failed
-> tests/unit_of_work.rs: 7 passed; 0 failed
-> 共 33 passed; 0 failed; 0 ignored
-> exit 0

node experiments/tools/check-boundary.mjs
-> Production manifests checked: 0
-> Experiment packages: g01-lumina-adapter-probe, g01-r1-text-probe, autov-g01-skia-spike, autov-g02-media, autov-g06-reliability, autov-glink-security
-> No production manifests exist yet; boundary check passes vacuously.
-> Experiment isolation check passed.
```

进程树测试 `--nocapture --test-threads=1` 实际输出（一次运行示例）：

```text
running 4 tests
test job_object_kill_on_close_terminates_tree_without_explicit_terminate ... kill-on-close terminated root=20352 child=6136 grandchild=45540
test job_object_terminates_real_child_and_grandchild_tree ... terminate job tree: root=49880 child=37416 grandchild=43156
terminated tree root exit code=Some(4660)
test partial_failure_root_exit_leaves_grandchild_killable ... partial tree: root exited, then job terminated child=52748 grandchild=28192
test timeout_detects_live_tree_then_kills_it ... timeout observed live root=42284, then terminated tree with exit code=Some(124)
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.92s
```

同一进程树测试随后独立重复 3 轮，均 `4 passed; 0 failed`；3 轮中显式 terminate 的 root 退出码始终为 `Some(4660)`，超时后 terminate 的 root 退出码始终为 `Some(124)`，child/grandchild PID 每轮不同且均确认退出。

Blob 恢复测试 `--nocapture --test-threads=1` 实际输出：

```text
running 10 tests
test crash_after_intent_quarantines_abandoned_staging ... crash after intent: intent=aborted, quarantined_staging=1, artifacts=0
test crash_after_registration_recovers_verified_artifact ... crash after registration: verified=["artifact-1"], damaged=0, quarantined_blobs=0
test crash_after_rename_quarantines_unregistered_blob ... crash after rename: intent=orphaned, quarantined_blobs=1, artifacts=0
test crash_after_staging_recovers_untracked_staging_file ... crash after staging: quarantined_staging=1, intents=0, artifacts=0
test db_commit_failure_rolls_back_registration_and_recovery_quarantines_blob ... commit failure: artifact=rolled_back, intent=orphaned, quarantined_blobs=1
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.05s
```

崩溃点 helper 的约定：`g06_blob_probe crash` 在每个指定步骤后调用 `std::process::exit(70)`；测试断言子进程退出码为 70，再由父进程持有 `WorkspaceHost` 锁执行启动恢复，不依赖任何 Drop 清理。

## 6. 失败、异常与未测项

| 项 | 现象/原因 | 处置 | 是否保留 |
|---|---|---|---|
| 完整 workspace 测试 | 子代理首次启动后停在无关 G01 的 `skia-bindings v0.159.0` 重建，被终止；随后 root 复跑 `cargo test --manifest-path experiments/Cargo.toml`，得到 G02 17 + G06 33 = 50 passed / 0 failed | 以 root 复跑结果为准；G06 包内 33 个测试也独立通过 | 已复验 |
| 进程树挂载竞态 | 实验用 gate 让 root 等父进程完成 `AssignProcessToJobObject` 后才创建 child | 生产实现必须使用创建即挂载（suspended/assign/resume）或等价保证；当前切片不声称已解决该竞态 | 是 |
| 部分失败语义 | 已覆盖 root 提前退出、Job 仍能回收 child/grandchild；未覆盖 child 派生失败、Job 挂载失败、Job Object 嵌套限制等所有失败组合 | 记录为剩余验证项 | 是（`not_run`） |
| Blob 崩溃点边界 | 已覆盖 staging 后、intent 后、rename 后、登记后硬退出；未覆盖 rename 中途、SQLite 事务未提交时进程被杀（本轮用 trigger 覆盖语句失败回滚）、断电/目录 fsync | 记录为剩余验证项；当前仅承诺可检测/可隔离，不承诺跨介质原子性或断电持久性证明 | 是（`not_run`） |
| Blob 与 Job/Outbox 集成 | 当前 Blob 切片只登记 artifact；没有把 artifact 登记与 Job attempt/lease 终态、outbox、Blob/DB 启动恢复绑定在同一提交协议 | 记录为任务 1.6 剩余项；不能据此宣称完整 §24.2 已交付 | 是（`not_run`） |
| Worker 隔离 | Job Object 不是文件/网络安全沙箱；未实现 Worker 独立 staging、最小权限、CPU/内存/磁盘限制 | 保留为 G06/Base 安全证据缺口 | 是（`not_run`） |
| 命名管道 IPC | 本轮未触及；前一轮已记录未实现，命名管道回环探针失败 | 继续保留为 `not_run` | 是 |
| 磁盘不足/损坏、远程未知 | 未注入磁盘配额/坏文件，未模拟远程未知费用对账 | 保留为 G06 阻塞项 | 是（`not_run`） |
| 跨平台 | 仅在 Windows 11 上执行；`process.rs` 为 `#[cfg(windows)]` | 保留为后续验证 | 是（`not_run`） |

开发过程中出现并通过复验修正的问题（过程记录）：

- 新增模块初次编译时 `SYNCHRONIZE` 位于 `Win32_Storage_FileSystem` 而非 `Win32_Foundation`，已增加相应 feature 并改用正确导入。
- 初次 `cargo fmt`/`clippy` 对新增模块的格式与 lint 问题已格式化并修复；最终 clippy `-D warnings` 通过。
- 最终自动化测试无失败。

## 7. 许可、安全与隐私

- 依赖许可：
  - `rusqlite 0.44.0`（MIT）、`libsqlite3-sys 0.41.0`（MIT）、捆绑 SQLite（public domain）。
  - 新增 `sha2 0.10.9`（MIT OR Apache-2.0）与 `windows-sys 0.61.2`（MIT OR Apache-2.0）。
  - G06 依赖闭包传递依赖许可证核查：MIT、MIT OR Apache-2.0、MIT/Apache-2.0、Zlib；无 GPL/AGPL 或来源不明组件。完整清单以 `experiments/Cargo.lock` 与 `cargo metadata` 为准。
- 安全隔离/权限：
  - 仅使用本地文件系统、SQLite、Windows Job Object 与进程查询 API；未监听网络、未启动服务、未执行不可信脚本/插件。
  - 进程树 helper 只由测试 spawn；PID 文件与 gate 文件位于测试临时目录；测试结束清理。
  - 明确说明 Job Object 只提供进程生命周期/终止控制，不是文件/网络安全沙箱。
  - 隔离边界检查通过（生产 manifests 0 个，且不引用实验包）。
- 密钥与日志脱敏：无密钥、令牌或真实用户内容；payload 为合成字节串，日志只包含测试 PID/状态码/计数。
- 数据来源与授权：无外部素材、无网络下载、无付费/外发操作。

## 8. 结论与下一步

- 结论：两个切片部分结果通过（G06 整体仍 `in_progress`）。已取得真实 Windows Job Object 进程树终止/超时/kill-on-close/部分失败证据，以及真实文件 + SQLite 的 Blob staging/原子 rename/intent 提交、崩溃点启动恢复、失败回滚、缺失/损坏报告证据。
- 不能据此宣称 G06 通过或任务 1.6 完成；任务 `build-base-v092#1.6` 不勾选，OpenSpec tasks、共享 registry 与计划未修改。
- 证据位置：`experiments/g06_reliability/`（`src/blob.rs`、`src/process.rs`、两个新 helper、`tests/blob_recovery.rs`、`tests/process_tree.rs`、README）及本报告。
- 需要 ADR/设计修订的事项：本轮未改变生产架构、Schema 或发布边界。若后续把 Blob 提交协议、Job Object 生命周期、Worker SDK IPC 固化为生产契约，需按设计/ADR 与 S0.5 契约冻结流程推进；Job Object 不能替代文件/网络隔离，后续仍须单独证据。
- 下一步任务与遗留问题：
  1. 补齐命名管道/SDK 级用户私有 IPC 握手、取消/断线语义（上一轮未完成项）；
  2. 将 Blob artifact 登记与 Job attempt/lease 终态、outbox、启动恢复整合进同一提交协议；
  3. 增加崩溃点：rename 中途、SQLite 事务未提交时进程被杀、目录 fsync/断电模拟、磁盘不足/坏 FS、远程未知对账；
  4. 验证 Worker 创建即挂载 Job Object（suspended/assign/resume）、Worker 独立 staging/最小权限/资源限制；
5. 补齐多节点调度/checkpoint、跨平台与长时压力验证（完整 workspace 回归已由 root 复跑通过）。

## 9. 架构漂移自查（开发规范 §11）

1. **架构偏移**：未新增生产架构层、核心组件、Runtime、数据库、工作流引擎或独立服务；Job Object 与 Blob 恢复都是隔离实验 crate 内的夹具。
2. **职责越界**：进程终止与 Blob 提交/恢复属于基础设施实验，没有把业务规则放进 UI/Adapter；未实现第二套生产 Job 状态机或生产 Blob 存储。
3. **状态双写**：`blob_intents`/`artifacts` 在实验 SQLite 中由事务单写；Job Object 是 OS 生命周期原语，不保存创作事实；未访问生产私有表。
4. **循环与反向依赖**：新增模块仅依赖标准库、`rusqlite`、`sha2` 与 Windows `windows-sys`；生产 manifest 不引用实验包，边界检查通过。
5. **重复实现**：新增进程树 helper 与 Blob crash helper 只服务于实验证据，不冒充生产实现；既有 UoW/Host/Lease 测试保持不变。
6. **过度设计**：只增加最小类型化 API、一个 Windows JobObject 包装和两个测试 helper；未引入通用框架或新服务。
7. **技术路线变化**：使用已有 Rust + SQLite/文件系统技术路线及标准 Windows 原语；新增依赖为实验最小依赖并已记录许可；生产路线未变更，无 ADR 触发。
8. **边界与证据**：范围限定在 G06 任务 1.6 的两个未完成切片；未修改共享 registry/plan/G01/G02/OpenSpec；未测项明确为 `not_run`，既有 Host/lease/UoW 证据保持不变并回归通过。
