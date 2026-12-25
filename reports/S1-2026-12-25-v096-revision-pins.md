# 5.6 Revision pack pin 持久化切片（2026-12-25，partial）

- `Revision` 新增 `pack_document_pins: Vec<PackDocumentPin>`（serde default/skip empty）。
- `BackupRevision` 同步 pins；backup 把 Revision pins 复制进 BackupRevision，restore 按 pins 重建 Revision。
- Schema v24：`project_revisions` 新增 `pack_document_pins_json TEXT NOT NULL DEFAULT '[]'`；baseline 与 `MIGRATION_V23_TO_V24_SQL`，21→22→23→24 链迁移；迁移 fixture 补 project_revisions。
- RevisionRepository SELECT/INSERT/row mapper 读写 pack_document_pins JSON；解析用 `parse_stored_json`。
- 修复前次脚本误插到 asset_from_row 的 pack_document_pins，删除脏行。
- 测试：
  - sqlite_storage `revision_pack_document_pins_round_trip`：插入带 pin 的 Revision 后 get_revision/list_project_revisions 返回相同 pin。
  - sqlite_storage 26 passed。
  - full workspace Rust：passed=414 failed=0 ignored=2。
  - architecture constraints：42 tables / 12 repositories / 7 versions / 5 checkpoints 通过。
- 仍缺：设定/更新 revision pins 的正规命令（UpgradePack/pin API）、旧 Revision 读取验证旧 pin、Compiler/Plan 消费 pinned docs；5.6 不勾。