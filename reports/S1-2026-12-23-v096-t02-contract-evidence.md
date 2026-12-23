# V096-T02 合同证据补跑（2026-12-23）

R4-UI-34 的 renderer 预览部分仍阻塞；转补 R4 验收中最近可执行缺口：V096-T02 的锁定 / 事务中断 / 同键重试 Rust 合同证据。

## 运行方式

本机 `cargo test` 重新编译时 skia-bindings build script 因缺少 LLVM 退出 101（不是测试失败；release/debug 均如此）。因此直接运行 **2026-12-23 09:19 已编译**的 contract test 二进制：

- `draft_contract-fc32b02a15ae1b3f.exe`（11,659,776 bytes，SHA-256 `7178DE89F6D6EFFB5F60DFC806AF2EC8FED4137B508937F1F4A29330FD9F508F`）
- `proposal_contract-b1224d9dab09c086.exe`（12,055,040 bytes，SHA-256 `04D0543F4A3C622264FADDFB9BA66A54CE019CFA65AD39143910F7DA3DDBE446`）

源码/二进制边界：两测试源文件最后修改 2026-12-18；09:19 之后仓库仅 `cf95233` 的 `scene2d` muted-audio Rust 改动，`draft_contract` / `proposal_contract` 与 draft/proposal/core 合同源码未改。结果适用于当前合同。LLVM 恢复前不能声称已用重新编译的测试产物重跑。

## 结果（全部 1 passed / 0 failed）

| 测试 | 耗时 | 关键断言 |
|---|---:|---|
| `draft_sequence_cas_idempotency_and_late_receipts_do_not_overwrite` | 0.14s | 同键同 payload 返回原回执；同键异 payload → IdempotencyConflict；同 seq 第二写 → DraftConflict；head 变化后 draft.stale；旧 receipt 重放不覆盖当前 seq5/payload v6；aggregate_version=2 未因草稿变 |
| `storage_failure_rolls_back_draft_and_request_records` | 0.11s | SQLite trigger 注入 draft UPDATE 失败 → 旧 seq1/payload 保持；注入 draft request INSERT 失败 → k2 request 记录 0、旧 seq1 保持；删 trigger 后同 key k2 重试成功 → seq2/新 payload |
| `a_locked_target_preview_warns_and_adoption_returns_target_locked` | 0.13s | preview warnings 含 `target_locked`；adoption → TargetLocked；head 仍 locked_head；draft 仍存在；proposal disposition 仍 pending |
| `adoption_transaction_rolls_back_and_same_key_retry_succeeds` | 0.12s | 注入 proposal UPDATE 失败 → head 仍 base、aggregate_version=2、draft 存在、proposal pending、该 key adoption 行数 0；同 key 重试成功 → proposal adopted、draft 消费、aggregate_version=3 |
| `adoption_rejects_a_changed_head_or_changed_input_draft` | 0.09s | changed head / changed input draft 的过期 adoption 拒绝 |

这些是**受影响表的定点事务前后断言 + 幂等记录断言**，不是全库 dump。已有证据（真实 GUI 双窗口 seq5→6 冲突、刷新后 seq7 成功；Node 回执丢失/切换项目/版本化回执）继续有效。

## 结论 / 更新

- V096-T02 从此前“部分证据”更新为 **通过（2026-12-23 补证）**：同序号只一方成功、过期/锁定/事务中断/回执丢失/同键重试、无部分提交、草稿可恢复均有真实 GUI 或合同/Node 证据。
- 15.4 **仍不勾选**：剩余 T01 真实桌面磁盘满注入、T07 真实 asset fixture（trusted CONFIRM）等未完成；未把 T02 通过扩大为 15.4 通过。
- 日志：`reports/evidence/2026-12-23-v096-t02/`

## 环境备注

- 本轮无产品源码改动。
- Node 248 已通过（UI34 轮），OpenSpec strict 待提交前验证。
- R4-UI-34 renderer 场景帧预览仍无 Host preview/frame 合同，保持 blocked。
