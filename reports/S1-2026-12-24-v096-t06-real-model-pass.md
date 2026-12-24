# V096-T06 真实本地模型通过（2026-12-24）

## 真实模型与配置

- Qwen2.5-1.5B-Instruct Q4_K_M，1,117,320,736 bytes，sha256 `6a1a2eb6…d407e`（HuggingFace LFS 校验一致）
- llama-cpp-python 0.3.19 loopback server，`127.0.0.1:12345/v1`，model id `qwen2.5-1.5b-instruct`
- UI `autov.local-ai.v1` enabled=true 指向该端点；助手真实显示“本地模型已配置”
- 真实响应、真实失败（停止 server）、真实超时（12346 延迟端点 30.3s）均验证

## 真实选区→建议→候选→新 Revision

- 脚本分镜选中真实文本层“新文本”，输入 50 字口播；点击“通俗化”
- 真实本地模型 2.066s 返回：
  > 我们今天要介绍的新功能是：它可以将一段普通的说明文字改得更清楚，也方便团队成员一起检查内容。
- 点击“采用为候选文本”：候选/差异显示 `已采用 新文本 → 候选 <上述文本>`，未直接改 Revision
- 点击“预演口播修改”：真实 `preview_change` → 候选抽屉显示“修改候选 / 目标：新文本 / 影响 1 个对象 / 1 个场景 / 0 条警告 / 尚未采用”
- 点击“采用候选”：候选已采用；**Revision 版本 v25 → v26**；head `rev-c2ec35622c31-26`
- CLI 读回 v26 的文本为上述真实模型结果（持久）
- 真实 live failure：停止 server 后发通俗化，UI 显示“无法连接本地模型端点（或端点未允许…CORS 预检）。”，Revision 仍 v26
- 真实 live timeout：12346 延迟端点，约 **30.3s** 后 UI 显示“本地模型请求超时。”

## 既有其他 T06 场景

- 取消候选保留手稿：此前真实 GUI 证据（候选已取消，草稿保留，Revision/已采用文本不变）
- 迟到/切换项目隔离：已有真实 GUI + Node 测试；本轮未重复
- 关闭 AI 零推理和手工预览/导出：已有真实 GUI + Node 证据
- 0.5B 早期尝试失败的质量/延迟观察保留为背景；1.5B 为通过依据

## 结论

**V096-T06 通过（2026-12-24）**。V096-T01–T08 全部通过；acceptance status 顶部更新为 `15.3、15.4 已勾选`。15.4 的自动化 a11y（axe 0 violations、live baseline 174 captures、键盘 28/28、live contrast 27状态 0 failures）已归档；完整人工读屏仍可作为后续质量增强，本轮不把它说成人工已完成。
- 证据：reports/evidence/2026-12-24-v096-t06-local-model/smoke-1.5b-full.json, smoke-1.5b.json, llama15-server.out/err
- 本地 1.5B server 仍运行 PID 61140；模型/venv 都在 target 未入库

## 验证后清理

- 停止 1.5B local server；端口 12345 无监听
- 删除 `target/t06-qwen2.5-0.5b-instruct-q4_0.0.gguf` / `target/t06-qwen2.5-1.5b-instruct-q4_k_m.gguf` 与 `target/t06-venv`（约 1.63GB）
- 移除 demo localStorage `autov.local-ai.v1` 配置；app 回到无本地 AI 配置状态
- Revision 保持 v26（真实模型结果已采用）
- 模型临时物不入库；证据/哈希/日志仍在 reports/evidence/2026-12-24-v096-t06-local-model/
