# V096-T06 真实本地模型尝试（2026-12-24）

## 环境

- 临时下载 Qwen2.5-0.5B-Instruct Q4_0 GGUF：428,730,208 bytes，SHA-256 7671c0c3…daf6ed（HuggingFace LFS 校验一致）
- llama-cpp-python 0.3.38 在当前 Intel Core Ultra 9 275HX 上 backend init 0xc000001d；降到 0.3.19 后可用
- 临时 venv `target/t06-venv`，模型 `target/t06-qwen2.5-0.5b-instruct-q4_0.gguf`（均不入库）
- loopback server `http://127.0.0.1:12345/v1`，模型 id qwen2.5-0.5b-instruct；CORS preflight 204，Access-Control-Allow-Origin *
- UI localStorage `autov.local-ai.v1` 设置 enabled=true/baseUrl/model；助手显示“本地模型已配置：http://127.0.0.1:12345/v1 · qwen2.5-0.5b-instruct”

## 真实推理

- 选中脚本分镜文本层“新文本” → 助手发真实 POST /v1/chat/completions（2 messages）
- UI 约 0.53s 内出现建议；4 个动作（通俗化/改写/自定义/精简）结果均与原文几乎相同：
  - “新文本” → “改写后的文本是：”（源文本太短，无有用改写）
  - 50 字文本通俗化 → “今天，我们来介绍这个新功能：…”（只加逗号）
  - 改写 → 同上；自定义更口语化 → “我们今天来…”；精简 → 同上
- 点击“采用为候选文本”后：候选显示模型结果，Revision badge 仍 **版本 v25**（未采用），没有直接改 Revision
- **质量结论：真实推理链路与 UI 接线通过，但 0.5B 模型输出质量弱，不足以作为 T06 高质量改写证据。**
- 真实超时/断连 live 未跑；已有 Node 单测覆盖 timeout/error 行为，不能替代 live 证据
- 未把真实模型候选 adopt 成新 Revision（本轮只到候选）

## 结论

**V096-T06 仍 partial，不整体通过。** 本轮补了真实本地模型可用性、延迟和输出质量观察；还需要更强本地模型得到可接受改写，并补 live timeout/failure/采用后的完整闭环。

证据：smoke.json、llama-server.out、llama-server.err、chat-test-response.json
- 本地服务仍运行（PID 23560，127.0.0.1:12345）；demo 的 localStorage 已配置本地端点