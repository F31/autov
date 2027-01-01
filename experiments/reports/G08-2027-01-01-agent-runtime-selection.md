# G08：Agent Runtime（1.8）选型报告

- 日期：2027-01-01
- 对应任务：`build-base-v092#1.8`
- 结论：**选择自研精简 Agent Loop 作为 Base 唯一内置 Agent Runtime 的设计路线**；oi-kit 不进入 Base 依赖，不阻塞。
- 生产形态：精简 Loop 应由 Base Rust 代码原生实现；本实验的 Node.js 脚本只作为零第三方依赖的行为 PoC，**不把 Node 运行时带入发布包**。
- 输入：本地 llama.cpp b13865（MIT，`target/tools/llama-b13865/`）与 Qwen2.5-1.5B-Instruct Q4_K_M（sha256 `6a1a2eb6…`，不随包）；模型来源/许可仍待正式登记。

## 1. 预登记与候选

实验先登记在 `experiments/plans/G08.md` 与 `experiments/registry.yaml`，再做 PoC。

| 候选 | 形态 | 许可 | 依赖/包体 |
|---|---|---|---|
| **minimal-loop** | 自研 Loop：Node 内置 `fetch`，显式消息循环 | 项目 Apache-2.0；不引入第三方 npm 包 | 3 个实验脚本；无 npm 依赖。若以 Node 发布则 Node 24 约 85.8 MiB，因此生产改为 Rust 原生实现 |
| **oi-kit** | crates.io `oi-kit-agent/providers/provider-types` | Apache-2.0；锁定依赖许可均宽松 | 官方 ngrc 示例 normal 依赖树 **340** 个唯一包；release 二进制 22.06 MiB |
| **oi-kit 最新版** | crates.io 当前 `0.1.0-alpha.16`；官方示例锁 `alpha.15` | Apache-2.0 | Rust 1.95+；仍是 alpha 预发布版本 |

## 2. 同任务与实测结果

真实模型：本地 Qwen2.5-1.5B，`llama-server --host 127.0.0.1 --jinja`，temperature 0（取消场景 0.7）。

| 检查 | minimal-loop 实测 | oi-kit（ngrc 结构的隔离适配）实测 |
|---|---|---|
| 结构化工具调用 | 2 步；`get_project` 成功，最终回答含 `Demo Project`；2 次请求 470 tokens；2.034s | 2 次请求；`get_project` 成功，最终回答含 `Demo Project`；716 tokens；2.357s |
| 权限拦截 | 未授权 `rename_project` 在 handler 前拒绝；审计 1 条 `permission_denied`、`executed=false`；handler 修改次数 0 | handler 级权限门返回 `permission_denied`，门调用 1 次，无 rename 修改；模型最终说明未批准 |
| 预算 | `maxTotalTokens=5` 在写入工具结果后、下一次推理前暂停；记录 186+24=210 tokens；`max_steps` 也可暂停 | `MaxTurnsOperation(1)` 在工具结果后按 assistant 轮次停止；记录 312+24=336 tokens；**没有内置累计 Token/费用预算**，需应用另写 |
| 取消 | 在途请求中止；217ms 返回，`requestStarted=true`、`responseReceived=false`；状态 `cancelled`，无部分 assistant 消息 | 200ms 请求取消，208ms 返回；但会话持久化了普通 assistant 片段 `视频`，`usage.requests=0`、`lastMessageIsError=false`；没有 cancelled 标记 |
| 会话恢复 | JSON 保存 `paused/max_steps`，重新加载后完成同一工具任务；最终 `Demo Project`；总 470 tokens | 关闭并 reopen 应用级 JSONL `SessionStore` 后，模型恢复出前文 secret code `4711`；总 2 次请求/654 tokens |
| 测试 | `node --test` **7/7**（白名单、拒绝、预算、取消、恢复、坏参数、回环限制） | 官方示例 release 构建成功（7m03s，4 jobs）；同任务适配二进制编译成功，5 场景运行通过。官方 `tests.rs` 未运行（该示例 shell 工具依赖 `/bin/bash`，不是 Windows Base 形态） |
| 许可 | 项目 Apache-2.0；零 npm 包 | oi-kit 四 crate Apache-2.0；锁文件 361 包/28 种许可表达式，全部为宽松或宽松可选项，无 GPL-only；唯一无 license 字段的是 ngrc 示例自身 |

## 3. 证据与可复现文件

### minimal-loop

- `experiments/g08_agent_loop/simplified-loop.mjs`：484 行、15,758 字节；仅回环端点；工具需同时出现在暴露列表、白名单且存在 handler；不保存 API Key。
- `experiments/g08_agent_loop/simplified-loop.test.mjs`：11,559 字节。
- `experiments/g08_agent_loop/run-real-poc.mjs`：启动/健康检查/关闭本地 server，运行 5 场景。
- 确定性测试日志：[G08 minimal-loop tests](G08-2027-01-01-minimal-loop-tests.txt)（7 passed）。
- 真实证据：[G08 minimal-loop real PoC](G08-2027-01-01-minimal-loop-real-poc.json)；恢复会话 JSON 同目录。
- 关键结果：
  - `toolRoundtrip`: 2 步，470 tokens，audit `executed=true`，最终 `The project name returned by the tool is "Demo Project".`
  - `permissionDenied`: 1 次 `permission_denied`，handlerMutations 0。
  - `tokenBudget`: `paused/max_total_tokens`，210 tokens，工具结果已保存。
  - `maxStepsAndResume`: 首轮 1 步 `paused/max_steps`，恢复后 2 步完成。
  - `inFlightCancellation`: 217ms，`cancelled`，无部分响应。

### oi-kit

- 上游示例：[ngrc commit 5c438bf](https://github.com/jamadeo/ngrc/tree/5c438bf200d63da2b742f3dba5eaf6a51ef0e2d9)，其 Cargo.lock 固定 `oi-kit 0.1.0-alpha.15`。
- 在 `target/` 隔离目录构建；为了让仓库内 `target/` 下的示例脱离根 workspace，在该副本 Cargo.toml 加空 `[workspace]`。未改动 Base 清单。
- 同任务适配源码保存在 `experiments/g08_agent_loop/oi_kit_adapter.rs`，复现步骤见同目录 [oi-kit README](../g08_agent_loop/oi-kit-README.md)。
- 真实证据：[G08 oi-kit alpha.15 local PoC](G08-2027-01-01-oi-kit-alpha15-local-poc.json)。
- 构建/包体：
  - `ngrc.exe` 23,131,648 字节（22.06 MiB），release 构建 7m03s，`CARGO_BUILD_JOBS=4`。
  - 同任务适配 `g08_poc.exe` 10,760,192 字节（10.26 MiB）。
  - `cargo tree --locked -e normal`：340 个唯一包；`cargo metadata`：361 个包，28 种许可表达式。
- oi-kit 已具备的可复用能力：`MaxTurnsOperation`、可选 `ToolApprovalOperation`、`CancellationToken`、Provider usage 事件；会话 JSONL 存储由 ngrc 应用层提供，不是 oi-kit 自带。

## 4. 选择理由

1. **功能完整性**：minimal-loop 在 1.8 的 7 项检查中全部通过；有明确 Token/步数暂停、干净的取消状态和可恢复 JSON。oi-kit 的取消会留下未标记的部分 assistant 文本，恢复/审核可能把它当作正常输出，这是 Base 不能接受的语义风险（可在应用层修补，但会继续增加自研胶水）。
2. **依赖与供应链**：oi-kit 为 alpha，`alpha.16` 仍未稳定；官方示例引入 340 个 normal 包，构建约 7 分钟、二进制 22 MiB。Base 当前不需要为两个只读工具和受控循环引入这一整棵依赖。
3. **可控性与隔离**：Base 的安全边界在 ToolGateway/Policy；精简 Loop 将工具白名单、预算、取消、持久化集中在一个小模块，后续接正式 ToolGateway 时更容易审计，不把 alpha 行为和升级节奏带入发布单元。
4. **包体**：不采用 Node 发布形态；Rust 原生实现不引入额外运行时。Node PoC 的 0 npm 依赖只是实验依赖事实，不是发布包体积声明。
5. **许可**：两者许可均可用，许可不是淘汰 oi-kit 的原因；决定基于稳定性、依赖面、取消语义和 Base 的最小必要能力。

## 5. 未通过项与后续

- **oi-kit 未通过/未选**：alpha 预发布；累计 Token/费用预算未内置；取消持久化部分 assistant 文本且无错误/取消标记；官方示例测试未在 Windows 运行；引入 340 个 normal 包。保留为未来稳定版本重新评估的候选，**不进入 Base 依赖/SBOM/发布包**。
- **1.8 边界**：本任务完成“同任务 PoC + 唯一 Runtime 选择”；`10.1` 仍需把精简 Loop 以 Rust 原生方式接入 Host/AgentRun，补齐 ContextBuilder、ToolGateway、模式、最大时间/费用/重复失败阈值、取消不取消已授权 Job 等生产合同。本次不把 PoC 脚本冒充生产 Runtime。
- 运行输入仍只在 `target/`；模型来源/许可和 llama.cpp 随包策略未解决，本报告不把它们宣称为发布资产。
- `1.9` 可据此把 AI Runtime 候选从“无可用实现”更新为“已选择精简 Loop，生产集成待 10.1”；其余 S0 证据仍按各自实际状态。
