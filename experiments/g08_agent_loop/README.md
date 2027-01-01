# G08 精简 Agent Loop PoC

对应 `build-base-v092#1.8`，仅用于 Agent Runtime 选型实验。生产应用不得引用本目录。

## 文件

- `simplified-loop.mjs`：最小 Agent Loop。Node.js 内置 `fetch`，无第三方 npm 依赖；仅允许回环端点。
- `simplified-loop.test.mjs`：确定性单元测试（注入 fetch，不访问网络）。
- `run-real-poc.mjs`：启动本地 llama.cpp server，运行真实 Qwen 工具调用/权限/预算/取消/恢复场景并保存 JSON。

## 确定性测试

```powershell
node --test experiments/g08_agent_loop/simplified-loop.test.mjs
```

## 真实 PoC

前置输入（不进入仓库/发布包）：

- llama.cpp 官方 Windows CPU x64 构建，见 `reports/S1-2027-01-01-v096-s0-llama-runtime-provision.md`
- 本地 Qwen2.5-1.5B-Instruct Q4_K_M GGUF

```powershell
node experiments/g08_agent_loop/run-real-poc.mjs `
  --server target/tools/llama-b13865/bin/llama-server.exe `
  --model E:\models\qwen2.5-1.5b-instruct-q4_k_m.gguf `
  --out experiments/reports/G08-2027-01-01-minimal-loop-real-poc.json
```

运行器自动选择空闲 loopback 端口、启动 server、等待 `/health`，并在 `finally` 中终止 server。
它不读取云端 API Key；工具调用由显式白名单与 handler 校验，未授权工具不会进入 handler。

## 语义

- 每轮把 assistant 的 `tool_calls` 与对应 `role=tool` 结果写入会话；
- `maxSteps` 与 `maxTotalTokens` 达到后在下一轮推理前暂停，保存 JSON 会话，可重新加载继续；
- 预算检查发生在当前工具结果写入后，避免留下协议不完整的 assistant tool call；
- 外部 `AbortSignal` 会中止在途 HTTP 请求；取消后状态为 `cancelled`，不保存部分 assistant 响应；
- 仅 `127.0.0.1`/`localhost`/`::1` 端点，拒绝带凭据 URL；不持久化 API Key。

## 边界

这是 S0 选型 PoC，不是生产 Runtime。它没有实现 ContextBuilder、ToolGateway、授权消费、
时间/费用/重复失败阈值等 10.1 的完整合同。选型结论与 oi-kit 对照见
`experiments/reports/G08-2027-01-01-agent-runtime-selection.md`。
