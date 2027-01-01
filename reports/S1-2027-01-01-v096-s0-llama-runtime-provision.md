# S0 Runtime 输入获取：llama.cpp b13865 + Qwen2.5-1.5B 实测

- 日期：2027-01-01
- 目的：解除 1.8/1.9 及 1.5/10.1/10.3/10.7/12.2 的“本机无可执行 LLM Runtime”环境阻塞；不是把运行时放入 Base 发布包，也不代表 Agent Run/生产集成完成。
- 结果：**成功**。本地 llama.cpp server 已加载现有 GGUF，并完成真实补全与 OpenAI 兼容结构化工具调用/工具结果往返。

## 获取的输入

### llama.cpp 官方 Windows CPU Runtime

- 上游：`https://github.com/ggml-org/llama.cpp/releases/tag/b13865`
- 资产：`llama-b13865-bin-win-cpu-x64.zip`
- 下载 URL：`https://github.com/ggml-org/llama.cpp/releases/download/b13865/llama-b13865-bin-win-cpu-x64.zip`
- 大小：27,842,406 字节
- 校验值（与 GitHub release asset 的 sha256 digest 一致）：
  `0cb0d604dac80efab250e732999db5bae76eb84c82a18565495156c93eb76949`
- 本地位置：`target/tools/llama-b13865/`（Git 忽略，不进入仓库、安装包、SBOM 或第三方通知）
- 解压后：53 个文件，100,782,211 字节（96.11 MiB）
- 二进制版本：`version: 1.3.0-dev (build 13865, commit f1abd29bc)`；Windows x86_64，Clang 22.1.8
- 许可：上游 MIT（`LICENSE` 已保存到本地 target 目录；报告引用上游 commit b13865 的 LICENSE）
- 服务器启动参数（loopback only）：
  `llama-server.exe -m <model> --host 127.0.0.1 --port <local> --ctx-size 4096 --threads 4 --no-webui --jinja`
- 启动成功后 `/health` 返回 HTTP 200；所有测试结束均 `Stop-Process` 关闭 server。

### 模型

- 本地已有：`E:\models\qwen2.5-1.5b-instruct-q4_k_m.gguf`
- 大小：1,117,320,736 字节
- SHA-256：`6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`
- 模型不在仓库、不在 Base 分发包中；本地文件没有随附来源/许可证明，本报告不把该模型作为可再分发资产。正式采用前需登记来源、许可、权重版本和审核记录。

## 实测 1：真实聊天补全

请求 `/v1/chat/completions`，内容为中文问题“视频为什么需要字幕？”：

- 响应为有效中文答案，`finish_reason=stop`；
- usage：`prompt_tokens=41`、`completion_tokens=25`、`total_tokens=66`；
- 全程仅连接 `127.0.0.1`，无需云端 API key。

## 实测 2：工具调用与结果往返

使用 OpenAI 兼容 `tools` 定义 `get_project(project_id)`：

1. 首轮请求 `tool_choice=required`；
2. 模型返回：
   - `role=assistant`
   - `tool_calls[0].function.name=get_project`
   - `function.arguments={"project_id":"proj-42"}`
   - `finish_reason=tool_calls`
3. 客户端把 assistant tool_call 与 `role=tool` 结果
   `{"project_id":"proj-42","name":"Demo Project"}` 回传；
4. 第二轮模型返回最终文本：`The project name is "Demo Project".`，`finish_reason=stop`。

证明当前 Runtime 能支持真实结构化工具调用往返，而不只是文本聊天。未把该能力宣称为 Host/Agent Run 已集成。

## 边界与后续

- 本次只在 `target/` 获取/运行外部 Runtime；**没有**新增 Cargo 依赖、生产 API、表、发布包文件、SBOM/许可通知，也未修改 Base 运行时。
- oi-kit 在 crates.io 当前为 `0.1.0-alpha.16`（alpha），尚未复制或引入 Base；1.8 仍需做 oi-kit 与精简 Agent Loop 的同任务 PoC、许可/包体/取消/恢复/预算/权限比较，并选定唯一内置 Runtime。
- 1.9、1.5、10.1、10.3、10.7、12.2 仍需要真实集成/产品证据；获取 Runtime 只是解除环境阻塞，不等于任务完成。
- 后续建议优先实现一个仅实验用途的精简 Agent Loop PoC（结构化工具调用、取消、预算、权限拦截、恢复），与 llama.cpp server 对接；若 oi-kit 不满足许可/包体/稳定性门槛，再据此选择。
