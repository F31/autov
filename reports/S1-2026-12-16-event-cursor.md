# S1 证据：事件游标、快照回退与 Payload 引用约束

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 3.5 的事件与审计游标收口：在已有统一 EventEnvelope、事务 outbox、至少一次投递与 event_id 去重基础上，补充事件读取游标分页、失效游标快照回退和 payload_ref 引用约束。  
> 结论：Host 可读取增量事件页；无游标、游标事件不存在或游标时间戳不匹配时返回 `snapshot_required` 与最新游标，不返回不完整增量。事件信封没有任意 payload 字段，`payload_ref` 限长并拒绝内联 data/base64 数据；既有 outbox 投递与按 consumer 的 event_id 去重保持不变。任务 3.5 已勾选。

## 实现

- **事件契约**
  - [events.rs](../contracts/autov-contracts/src/events.rs) 增加 `EventCursor`、`EventPage` 与 `MAX_EVENT_PAYLOAD_REF_LEN`。
  - `EventEnvelope::validate()` 现在约束 `payload_ref`：非空、长度受限、无控制字符，并拒绝 `data:` / `;base64,` 内联数据引用；EventEnvelope 本体不包含任意媒体 payload 字段。
  - `EventCursor::validate()` 约束 event_id 与时间戳；`EventPage` 返回 `events`、`next_cursor`、`snapshot_required` 与 `snapshot_reason`。
  - [ports.rs](../contracts/autov-contracts/src/ports.rs) 的 `OutboxRepository` 增加 `latest_event_cursor` 与 `list_events_after`。
- **持久化与读取**
  - [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 使用现有 `event_outbox` 以 `(occurred_at_ms, event_id)` 稳定顺序列举游标之后的事件，并读取最新游标；无需新增 Schema。
  - [events.rs](../components/autov-core/src/events.rs) 实现 `read_events`：
    - limit 限定 1..=500，默认 100；
    - 未提供 cursor：返回完整快照提示、空增量与最新游标；
    - 游标对应事件不存在或时间戳不匹配：返回完整快照提示，不返回部分增量；
    - 有效游标：返回游标之后的事件与下一页游标；末尾无新事件时保留当前游标。
  - [service.rs](../apps/autov-app/src/service.rs) 新增 Host `ReadEvents` 请求，返回 `HostResponse::EventPage`。
  - 既有 [outbox 投递实现](S1-2026-12-16-outbox-delivery.md) 与 `(event_id, consumer)` 去重不变。
- **Payload 边界**
  - 大媒体与凭据不进入事件 Payload：EventEnvelope 只含事件身份、聚合、关联/因果 ID 与可选 reference；`payload_ref` 不能作为内联数据容器。
  - 该约束是事件结构/引用校验，不是对任意 URL 或文本进行秘密扫描的 DLP；持久媒体仍由 Blob/Artifact 管理。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**183 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- 契约测试（[events_contract.rs](../contracts/autov-contracts/tests/events_contract.rs)，2 项）：
  - 正常 reference-only EventEnvelope 通过，序列化结果无 payload/media 字段；`data:` 内联引用和超长 payload_ref 被拒绝；
  - EventCursor 拒绝空/空白 event_id 与负时间戳。
- HostService 集成测试（[outbox_delivery_contract.rs](../apps/autov-app/tests/outbox_delivery_contract.rs)，2 项）：
  - 既有测试验证重复投递按 consumer 去重、已消费事件不再 spawn Job、业务状态不变；
  - 新测试验证无游标返回 `snapshot_required` 与最新游标，游标分页按 limit 返回下一条并推进 `next_cursor`，末尾无新事件时游标稳定；游标时间戳不匹配返回快照提示；删除游标对应事件后返回快照提示与最新游标。
- 其他检查：
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 445 links / 0 broken；`git diff --check` 通过。
- 证据状态：事件游标测试不依赖公网；两个 ignored 公网源测试保持手动 opt-in。

## 未完成 / 边界

- 当前没有 outbox 保留期限/裁剪任务；实际“过期游标”通过游标对应事件不可用或时间戳不匹配触发快照回退。客户端无游标首次连接也返回快照提示。
- 目前 `job.queued` 是已投递并注册消费者的事件类型；其它未来事件类型仍需各自消费者与事件产生路径。`apply_commands` 等写路径尚未普遍产生领域事件，不因任务 3.5 勾选而视为完整事件化。
- `ReadEvents` 目前通过 Host API 暴露，尚无 `autov` CLI 子命令；普通 IPC/MCP 入口后续可映射。
- payload_ref 校验只阻止内联 data/base64 与超长/控制字符；它不自动识别任意凭据字符串。调用方仍必须把媒体放在 Blob、把敏感内容放在受控引用中，不能把凭据拼入事件 metadata。
- 本任务不改变任务 4.3（PPTX/PDF）、5.x 创作、6.x 媒体/编译器、7.x 计划/执行、8.x 桌面/MCP 或 12.x 发布验收的完成状态。
