# G06 R4 草稿故障补充观察（应用级证据）

日期：2026-12-24 状态：partial（**不是完整 G05/G06 S0/S0.5 Harness**）

来源任务：15.6 的 G06 子项；复用 V096-T01/T02 的现有真机与合同证据。本轮未新增代码或未重复运行实验，仅登记可用证据与缺口。

## 映射

| 15.6 G06 要求 | 已有证据 | 范围/限制 |
|---|---|---|
| 草稿写入失败 | `reports/S1-2026-12-24-v096-t01-disk-full-pass.md`：真实 64MB VHD 填至 8192 bytes，UI 保存失败但 textarea 输入/localStorage recovery 保留；释放后重试成功 seq2，重启读回 | 真实 Tauri + Host；非 G06 隔离 harness |
| 回执丢失 | `reports/S1-2026-12-23-v096-t02-contract-evidence.md`：draft_sequence_cas_idempotency_and_late_receipts_do_not_overwrite 等 | Rust contract；真实 GUI 窗口冲突另有记录 |
| 结算/写入事务失败 | T02 storage_failure_rolls_back_draft_and_request_records、adoption_transaction_rolls_back... | SQLite trigger 注入 |
| 切项目竞争/迟到回执 | T01/T02 app tests：in-flight 保存切项目等待、迟到回执隔离、过期 receipt 不覆盖 | Node app tests |
| 草稿序号、CAS | T02：同序只有一方成功、同键幂等、旧 receipt replay 不覆盖；真实 GUI 双窗口 draft_conflict | 真机 + 合同 |
| 引用保留、导出版本、AI 作用范围 | V096-T04/T05/T06/T08 通过证据；AI 真实模型只到候选，采用 v25→v26 | 跨任务证据 |

## 结论

- 15.6 的 G06 草稿故障部分**已有可复现的应用级证据**，可引用于后续 S0/S0.5 补充记录。
- 仍缺：G05 一次性 Harness 完整场景、A/B/C/D 价值对照、Token/人工修订/错误/失败登记；G06 这里不是 `experiments/g06_reliability` 原生草稿 UI 测试，不能虚称已在该 harness 内执行。
- **15.6 继续保持未勾选。**

关联：`reports/S1-2026-12-24-v096-15.6-readiness.md`、`experiments/plans/G05.md`、`experiments/plans/G06.md`。
