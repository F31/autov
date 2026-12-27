---
name: autov-video
description: Use the autov local video Core Host through its high-level MCP tools, default job polling, bounded references, and trusted local approval only.
---

# autov video

通过 `mcp__autov__*` 高层工具操作本地 autov Core Host。不要尝试寻找
inspect/execute 逃逸工具，也不要尝试经 MCP 签发批准。

## 推荐流程

1. `list_projects` / `resume_project` 了解当前项目与 Revision。
2. `create_project`、`save_draft`、`preview_change`、`adopt_proposal`
   或 `apply_commands` 走草稿/提案/Revision 命令路径。
3. `create_probe_plan` / `create_production_plan` /
   `create_media_op_plan` 创建 Plan 后用 `get_plan` 检查。
4. `get_approval_snapshot` 查看授权；需要 ApprovalGrant 时仅经可信本地
   approval/import 渠道处理，不要自行签发。
5. `start_job` / `start_production` 返回 Job 后，默认按
   `job_id_polling` 轮询：`get_job` 直到终态，再 `get_job_result`。
6. 交付/验收通过 `get_artifact_reference`、`create_acceptance_report`、
   `get_acceptance_report` 等高层工具，不内联大媒体。

## 边界

- 长任务必须保留 Job ID；断线不应发送取消请求。
- MCP 工具参数上限 1 MiB；大媒材使用资源引用/分页。
- 没有协商到 Tasks 时只使用 job_id_polling 轮询。
