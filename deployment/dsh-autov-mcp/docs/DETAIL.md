# autov video MCP

Connects DSH's MCP client to the local autov Core Host through
`autov-mcp`. The adapter is a transport layer only; it does not read SQLite,
modify plans, or issue approvals.

## Verified high-level capabilities

- Project and draft: create_project, save_draft, preview_change,
  adopt_proposal, get_revision, resume_project.
- Plan and import: create_probe_plan, create_local_import_plan,
  create_media_op_plan, create_production_plan, get_plan,
  get_approval_snapshot.
- Jobs: start_job, start_production, get_job, list_project_jobs,
  get_job_result, cancel_job.
- Acceptance: create_acceptance_report, get_acceptance_report.
- Resources: capability-registry, job resource template.

Long jobs default to job_id_polling (`get_job` / `get_job_result`).
Tasks are not negotiated or declared. MCP cannot issue ApprovalGrant or
bypass the trusted local import/approval channel. Tool arguments are capped
at 1 MiB and large media should be read as resource references.

## Local setup

Build `autov-mcp` and ensure it is on PATH, and edit the workspace argument in
the bundle patch for the local Core Host workspace.
