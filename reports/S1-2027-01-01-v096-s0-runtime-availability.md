# S0 / 1.8 / 1.9：本地 LLM Runtime 可用性探测与阻断记录（partial）

## 目的

为任务 1.8（oi-kit 与精简 Agent Loop 同任务 PoC、选定唯一内置 Runtime 或明确阻断）
与 1.9（汇总 S0 证据、检查 Base 必须路径）提供可复现的本机环境证据。
本记录不是 Runtime PoC 通过证据，也不替所有者做 Runtime 选型决策。

## 探测方法

新增只读脚本 `scripts/check-llm-runtime.ps1`：

- 检查 PATH 中是否存在 `llama-server`、`llama-cli`、`ollama`、`main.exe`；
- 检查 `E:\models` 下 `.gguf`/`.ggml` 模型文件；
- 可选检查 Python 环境中匹配 `llama|ollama|transformers|torch|onnx|openai`
  的已安装包；
- 输出 JSON，不安装/下载/启动任何 Runtime，也不修改仓库或系统配置。

运行命令：

```powershell
pwsh ./scripts/check-llm-runtime.ps1 `
  -PythonPath C:\Users\32791\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe
```

## 实测结果（2027-01-01）

```json
{
  "generated_at": "2027-01-01T00:19:27Z",
  "model_dir": "E:\\models",
  "model_files": [
    {
      "name": "qwen2.5-1.5b-instruct-q4_k_m.gguf",
      "bytes": 1117320736
    }
  ],
  "runtime_commands": {
    "llama-server": null,
    "llama-cli": null,
    "ollama": null,
    "main.exe": null
  },
  "python": {
    "path": "C:\\Users\\32791\\.dsh\\dsh-runtimes\\dsh-primary-runtime\\dependencies\\python\\python.exe",
    "matching_packages": []
  }
}
```

补充核对：

- 仓库中 `oi-kit` / `oi_kit` 只出现在 ADR、设计、任务与本报告引用中，
  未见 oi-kit 实现、包依赖或可启动入口；
- `docs/adr/V09-ADR08.md` 明确 Agent Runtime 尚未选定，1.5/1.8 为 not_run；
- 当前仅有 GGUF 模型文件，无可执行 Runtime，也没有已装的 Python LLM 包。

## 结论与阻断

1. **1.8 不能通过**：缺少 oi-kit 实现/包与可执行本地 Runtime，无法对
   oi-kit 与精简 Agent Loop 执行同任务 PoC；结构化工具调用、取消、恢复会话、
   预算、权限拦截、包体/许可/测试均未在真实 LLM Runtime 上验证。
2. **1.9 不能完成**：S0 的 AI/Runtime 路径没有合格候选证据，不能宣称
   Base 必须路径全部可行；按 ADR 要求，Runtime 选择与 M1 价值仍为缺口，
   Base 不得归档。
3. **受影响任务**：1.5（G05 AI 价值）、10.1（集成选定 Runtime）、
   12.2（自然语言目标→真实成片）、10.7/9.5 中依赖真实 LLM/M1 的验收
   仍不能完成；无 LLM 向导/手工路径与现有确定性测试不受影响。
4. **需要的外部决策/输入**：
   - 由所有者指定或批准一个可安装的本地 Runtime 及其许可/分发方式；
   - 提供或批准 oi-kit 候选实现（或明确只做精简 Agent Loop 的 PoC 并记录
     该范围决策）；
   - 明确允许安装/运行 Runtime 的目录与网络/费用边界后，再执行同任务
     PoC、记录失败项与选型 ADR。

## 实测

- 运行 `scripts/check-llm-runtime.ps1`：exit 0，输出如上；
- 未修改生产代码、依赖、策略、SBOM 或 API；
- 本轮新增脚本与报告，任务 1.8/1.9 及整体进度不因此勾选（仍 **104 / 124**）。
