# autov DSH MCP bundle

这是可配置型 DSH 薄 bundle：只把 DSH 的 MCP client 指向仓库内构建的
`autov-mcp` stdio 适配器，不承载业务规则，也不直接访问 SQLite。

## 本地准备

1. 构建适配器：
   ```powershell
   cargo build --locked --release -p autov-app --bin autov-mcp
   ```
2. 将 `target/release` 加入 PATH，或在 [cordis.patch.yml](cordis.patch.yml)
   中把 `command` 改成 `autov-mcp.exe` 的绝对路径。
3. 按本机工作区修改 `--workspace` 参数；当前模板是
   `E:/projects/autov`。

## 安装边界

当前仓库只提供 bundle 模板与验证说明；开发过程**未**自动安装或修改
DSH 当前 profile。安装应由用户通过 DSH plugin manager 或宿主受控流程执行。
安装成功后，宿主应能看到 `mcp__autov__*` 工具并完成 MCP initialize。

## 使用约束

- 默认用 `get_job` / `get_job_result` 轮询长任务，不宣称支持未协商 Tasks；
- MCP 不能签发 ApprovalGrant，也不能绕过 trusted local import/approval；
- `list_projects` / `get_plan` / `get_approval_snapshot` / `get_job` 可只读探测；
- `create_probe_plan`、`get_plan`、`get_approval_snapshot`、`start_job`、
  `get_job` 到 succeeded 的 stdio 路径已有真实 Core Host 自动化测试
  （见 `reports/S1-2026-12-26-v096-mcp-8.4-*.md`）。

限制：尚未在真实外部 DSH profile 中安装此 bundle 并完成端到端验证。
