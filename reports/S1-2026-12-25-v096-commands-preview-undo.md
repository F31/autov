# 5.1 preview/diff/undo core 切片（2026-12-25，partial）

- 合同：`PreviewCommandsRequest`, `PreviewCommandsResult`, `RevisionDiff` (base_revision_id, before_hash, after_hash, changed_objects), `UndoLastCommandRequest`.
- `preview_commands` / `preview_commands_with_blobs`：load project/revision，按 apply 同样的 batch context/验证（component state/assets/component edit changes），返回 command_digest + before/after composition hash + changed_objects；不写 head/revision/idempotency。
- `undo_last_command`：当前 head 的 parent composition 生成新 revision（不改历史）；CAS head、idempotency key/digest、content usage、adopted artifacts 保留；初始 revision 无 parent → validation 错误。
- 集成测试 project_revision_contract `preview_commands_is_read_only_and_undo_restores_parent_with_new_revision`：preview diff/hash 改变、head/aggregate version 不变；非法 preview 拒绝；apply 后 undo 生成 revision_number 3 且 composition == base；重复 undo 返回同 revision。
- 全 workspace Rust：passed=405 failed=0 ignored=2。
- **仍未完成 5.1**：HostRequest/CLI 映射、UI 接续、更细的结构化 diff；5.1 不勾。