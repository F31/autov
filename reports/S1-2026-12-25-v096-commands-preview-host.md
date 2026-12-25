# 5.1 preview/diff/undo Host API + CLI 接线（2026-12-25，partial）

- HOST_PROTOCOL_VERSION 21→22。
- HostRequest 新增 PreviewCommands(PreviewCommandsRequest)、UndoLastCommand(UndoLastCommandRequest)；HostResponse 新增 CommandsPreviewed(PreviewCommandsResult)、CommandsUndone(CommandResult)。
- HostService dispatch：PreviewCommands 走 preview_commands_with_blobs（无写），UndoLastCommand 走 undo_last_command。
- CLI：`autov apply --project ... --commands <file> [--base <rev>] [--preview]` preview 分支只发 PreviewCommands；新增 `autov undo --project ... [--base <rev>] [--key <key>] [--actor <actor>]`。
- 全部 workspace tests（含 host protocol/handshake）通过：passed=405 failed=0 ignored=2。
- **未完成 5.1**：UI 接续、更细结构化 diff、V09-T01/T02 完整验收。