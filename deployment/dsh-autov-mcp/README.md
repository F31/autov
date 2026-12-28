# autov DSH MCP bundle

这是可配置型 DSH 薄 bundle：只把 DSH 的 MCP client 指向仓库内构建的
`autov-mcp` stdio 适配器，不承载业务规则，也不直接访问 SQLite。

## 本地准备

1. 构建适配器：
   ```powershell
   cargo build --locked --release -p autov-app --bin autov-mcp
   ```
2. 当前已安装的本机模板在 [cordis.patch.yml](cordis.patch.yml) 中
   使用 `E:/projects/autov/target/release/autov-mcp.exe` 绝对路径；
   其他环境请按本机路径修改。
3. 当前模板 workspace 是 `E:/projects/autov/target/dsh-autov-workspace`；
   其他环境请按本机路径修改。
4. 若 Provider 需要 ffmpeg，在 `env` 中提供 `AUTOV_FFMPEG` 与
   `AUTOV_FFPROBE` 绝对路径（当前模板指向本机 WinGet ffmpeg）。

## 安装边界

2026-12-28 已获用户授权，将本目录 bundle 安装到当前桌面 DSH profile，
并实际验证 `mcp__autov__*` 工具。其他环境仍需通过 DSH plugin manager
安装；仓库默认不自动修改 profile。

## 使用约束

- 默认用 `get_job` / `get_job_result` 轮询长任务，不宣称支持未协商 Tasks；
- MCP 不能签发 ApprovalGrant，也不能绕过 trusted local import/approval；
- `list_projects` / `get_plan` / `get_approval_snapshot` / `get_job` 可只读探测；
- `create_probe_plan`、`get_plan`、`get_approval_snapshot`、`start_job`、
  `get_job` 到 succeeded 的 stdio 路径已有真实 Core Host 自动化测试
  （见 `reports/S1-2026-12-26-v096-mcp-8.4-*.md`）。

限制：尚未在真实外部 DSH profile 中安装此 bundle 并完成端到端验证。
