# G05 局部改写观察（真实本地模型，partial）

日期：2026-12-24 状态：partial observation（**不是完整 G05 Harness / 价值对照**）

来源任务：15.6 的 G05 子项；复用 V096-T06 真实本地模型证据。源项目 R4场景删除撤销验收。

## 观察

- 真实模型 Qwen2.5-1.5B-Instruct Q4_K_M (sha256 6a1a2eb6…d407e) 经 loopback llama-cpp server，UI 配置显示已连接
- 脚本分镜选中真实 text layer；源文本：
  `今天我们来介绍这个新功能：它可以把一段普通的说明文字改得更清楚，也方便团队成员一起检查内容。`
- 点“通俗化”，约 2.07s 返回：
  `我们今天要介绍的新功能是：它可以将一段普通的说明文字改得更清楚，也方便团队成员一起检查内容。`
- 采用为候选文本 → 真实 preview_change → 候选抽屉显示前后差异/影响范围 → 采用候选，Revision v25→v26
- 真实失败（停 server）与真实超时（30.3s）均显示正确 UI 错误
- 证据：`reports/S1-2026-12-24-v096-t06-real-model-pass.md`、`reports/evidence/2026-12-24-v096-t06-local-model/smoke-1.5b-full.json`

## 找回草稿/取消保留

- T01：真实磁盘满写入失败保留输入、恢复后保存；重启读回
- 既有 T06：取消候选保留手稿、切换项目隔离、关闭 AI 零推理（stub/Node 与早期 GUI）
- 这些是应用级证据，未由 G05 Harness 一次性端到端重放

## 仍缺（不能算 G05 完成）

- G05 完整 Harness：授权文档→检索→分镜→审核 recipe→真实 2D+导入旁白→FFmpeg 的端到端
- 同素材不同目标、A/B/C/D 对照、Token/成本/人工修订/错误/失败/首次成片/再交付等预登记数据
- 5 类 G05 样本、退出条件和失败记录
- **15.6 仍未勾选**；这只是把已完成的局部改写/草稿观察补充登记到 G05 语境。

关联：`experiments/plans/G05.md`、`reports/S1-2026-12-24-v096-15.6-readiness.md`。

## 2026-12-24 最小单路径 Harness 追加

- 新 harness `experiments/g05/minimal-single-path.mjs` 对文档摘录做了首次真实调用：HTTP 200、4575ms、346 tokens，但返回英文翻译，未达中文改写质量标准。
- 该结果状态 partial；未完成 UI 候选/preview_change/采用/真实渲染。

## 2026-12-24 真实渲染 v27

- 真实 CLI render succeeded（job-f61a4d… 2/2），MP4 31,247 bytes b3262e…，ffprobe 1280x720 30fps 10s 300 frames；成片在 reports/evidence/2026-12-24-g05-render-v27.mp4
