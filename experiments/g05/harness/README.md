# G05 AI 价值 Harness（隔离实验，1.5）

本目录只服务 `build-base-v092#1.5`。它通过真实 Host/CLI/MCP/Worker/FFmpeg 走通一次
授权资料到成片的链路，只产生提案、正常 Project/Revision/Job 与证据；不是生产 Runtime，
也不是第二项目事实。fixture 不是 11.5 的正式 ScenarioKit。

## 文件

- `run-g05-harness.mjs`：真实端到端运行器（知识注册/检索、Qwen 分镜、MCP Recipe、adopt、render、SAPI 旁白、导入、FFmpeg、ffprobe、证据落盘）。
- `pty-run.cjs`：让真实 `autov-approve` 在交互终端中输入 CONFIRM；不绕过终端校验。
- `brief.md`：自编授权主题资料（Apache-2.0）。
- `component-pack.json`、`recipe.json`、`knowledge-pack.json`：带 review_ref 的 harness fixtures。
- 结果与失败记录见 `experiments/reports/G05-2027-01-01-harness*.md/json`。

## 环境准备（不进入 Base 依赖）

- llama.cpp b13865 与 Qwen2.5-1.5B：见 `reports/S1-2027-01-01-v096-s0-llama-runtime-provision.md`；仅放在 `target/` 与 `E:\models`。
- 交互批准辅助需要本地 node-pty（仅 `target/`）：

  ```powershell
  npm install --prefix target\g05-pty node-pty@1.1.0
  ```

- 需要已构建当前 `target/release/autov*.exe`，锁定 FFmpeg 8.1.3 LGPL，以及 Microsoft YaHei 字体。
- 运行器自己启动并持有 `autov-core-host.exe`，设置 `AUTOV_NO_AUTOSTART=1`，结束时按 PID 清理；它还自行启动/关闭 loopback llama-server。

## 运行（仓库根）

以下路径按本机实际位置替换；使用全新 workspace 以保留本次证据：

```powershell
$ffdir='C:\Users\32791\AppData\Local\Microsoft\WinGet\Packages\BtbN.FFmpeg.LGPL.Shared.8.1_Microsoft.Winget.Source_8wekyb3d8bbwe\ffmpeg-n8.1.3-27-g8dca1586f4-win64-lgpl-shared-8.1\bin'
node experiments\g05\harness\run-g05-harness.mjs `
  --run-id 20270101-harness5 `
  --workspace target\g05-harness-run-20270101-harness5 `
  --out experiments\reports\G05-2027-01-01-harness-run.json `
  --evidence-prefix G05-2027-01-01-harness `
  --autov target\release\autov.exe `
  --approve target\release\autov-approve.exe `
  --mcp target\release\autov-mcp.exe `
  --worker target\release\autov-worker.exe `
  --core-host target\release\autov-core-host.exe `
  --llama-server target\tools\llama-b13865\bin\llama-server.exe `
  --model 'E:\models\qwen2.5-1.5b-instruct-q4_k_m.gguf' `
  --ffmpeg "$ffdir\ffmpeg.exe" --ffprobe "$ffdir\ffprobe.exe" `
  --font-family 'Microsoft YaHei' --font-path 'C:\Windows\Fonts\msyh.ttc' `
  --node-pty target\g05-pty\node_modules\node-pty
```

`run-g05-harness.mjs` 失败时仍会写 JSON（含 failure）；当前版本在 LLM 校验失败时还会附加 attempts。真实运行使用 1 次 Qwen 请求、6 秒/180 帧、SAPI 旁白 5.742s、真实导入与 FFmpeg 合成。

## 边界

- FFmpeg 音频合成是 Harness 步骤；Production 仍缺 SourceClip/音频合同，不能据此宣称 9.5/12.1 完成。
- G05 实验整体仍 in_progress：A/B/C/D 收益、同素材不同目标、完整缺口拒绝与人工修订仍需更多真实证据。
- 模型、llama.cpp、node-pty 均不进入仓库/发布包；证据 JSON 不是项目事实。
