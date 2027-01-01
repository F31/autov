# oi-kit 对照 PoC（隔离，不进入 Base）

本目录的 `oi_kit_adapter.rs` 是 1.8 同任务对照源码。它基于官方
[ngrc hello-world](https://github.com/jamadeo/ngrc/tree/5c438bf200d63da2b742f3dba5eaf6a51ef0e2d9)
的 state machine / provider / session 结构，但改用：

- 本地 llama.cpp OpenAI 兼容端点和 `AuthMethod::NoAuth`；
- `get_project` 与 `rename_project` 两个工具；
- handler 级 `permission_denied` 门；
- `MaxTurnsOperation(1)` 的轮次预算；
- JSONL session close/reopen；
- `CancellationToken` 触发在途取消。

## 复现

以下全部放在 `target/`（Git 忽略），不改 Base 清单或依赖：

1. 下载 ngrc commit zip：

   ```powershell
   Invoke-WebRequest `
     -Uri 'https://github.com/jamadeo/ngrc/archive/5c438bf200d63da2b742f3dba5eaf6a51ef0e2d9.zip' `
     -OutFile 'target\g08-ngrc.zip'
   Expand-Archive 'target\g08-ngrc.zip' -DestinationPath 'target\g08-ngrc' -Force
   ```

2. 在该副本 `Cargo.toml` 加空 `[workspace]`，避免 cargo 把仓库
   `target/` 下的示例识别为根 workspace 成员。

3. 复制适配源码：

   ```powershell
   Copy-Item 'experiments\g08_agent_loop\oi_kit_adapter.rs' `
     'target\g08-ngrc\ngrc-5c438bf200d63da2b742f3dba5eaf6a51ef0e2d9\src\bin\g08_poc.rs'
   ```

4. 构建（示例锁文件 361 包，normal 树 340 个唯一包）：

   ```powershell
   $env:CARGO_BUILD_JOBS='4'
   cargo build --release --locked --bin g08_poc
   ```

5. 启动本地 llama.cpp server 后运行（端口按实际空闲端口替换）：

   ```powershell
   target\g08-ngrc\ngrc-5c438bf200d63da2b742f3dba5eaf6a51ef0e2d9\target\release\g08_poc.exe `
     --endpoint http://127.0.0.1:18093 --model qwen2.5 `
     --workdir target\g08-oi-kit-run
   ```

   输出 JSON。实测结果见
   [oi-kit alpha.15 PoC](../reports/G08-2027-01-01-oi-kit-alpha15-local-poc.json)，
   选型结论见
   [G08 选型报告](../reports/G08-2027-01-01-agent-runtime-selection.md)。

## 边界

- 使用 crates.io `0.1.0-alpha.15`，因为官方示例的 `Cargo.lock` 固定该版本；当前 crates.io 最新为
  `0.1.0-alpha.16`，仍未稳定。
- 这是应用级适配：oi-kit 不提供 session store，也不提供累计 Token/费用预算；`MaxTurnsOperation`
  只按 assistant 轮次停止。
- 取消场景把部分 assistant 文本写成了普通消息（`lastMessageIsError=false`），这是
  1.8 评估记录的行为差异，不在本仓库修复 oi-kit。
- 不运行官方 `tests.rs`：该示例的 shell 工具依赖 `/bin/bash`，不是 Windows Base 形态。
