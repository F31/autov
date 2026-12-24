import fs from "node:fs";
import crypto from "node:crypto";

const endpoint = "http://127.0.0.1:12345/v1/chat/completions";
const model = "qwen2.5-1.5b-instruct";
const docPath = "docs/映序_V0.9.6_完整技术设计方案.md";
const bytes = fs.readFileSync(docPath);
const sha = crypto.createHash("sha256").update(bytes).digest("hex");
const excerpt = (bytes.toString("utf8").split(/\r?\n/).find((x) => x.includes("面向个人创作者")) ?? "").trim().slice(0, 800);
const jobs = [
  { id: "training", audience: "研发培训", prompt: "你是面向研发团队的中文培训讲师。基于下面同一份资料，用2句口语化的培训开场，重点说明系统如何组合AI模型、程序动画、工具和媒体能力。不夸大、不新增事实，只输出中文口播。" },
  { id: "marketing", audience: "客户营销", prompt: "你是面向企业客户的中文营销文案。基于下面同一份资料，用2句口语化的营销开场，重点说明可编辑、可复用、可验证和交付。不夸大、不新增事实，只输出中文口播。" }
];
const results = [];
for (const job of jobs) {
  const started = Date.now();
  try {
    const response = await fetch(endpoint, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ model, stream: false, max_tokens: 256, temperature: 0.2, messages: [{ role: "system", content: job.prompt }, { role: "user", content: excerpt }] }) });
    const data = await response.json();
    results.push({ ...job, httpStatus: response.status, latencyMs: Date.now() - started, usage: data.usage ?? null, result: data.choices?.[0]?.message?.content ?? null });
  } catch (error) {
    results.push({ ...job, httpStatus: null, latencyMs: Date.now() - started, usage: null, result: null, error: String(error) });
  }
}
const out = { schema: "autov.g05.dual-goal-probe.v1", date: "2026-12-24", status: "partial", note: "Prompt-level probe only: no review-recipe selection, no distinct component combinations, no real UI/render per goal, no full G05 pass claimed", authorizedDoc: { path: docPath, sha256: sha, excerptChars: excerpt.length }, model, sampleSize: 1, jobs: results };
fs.writeFileSync("experiments/reports/G05-2026-12-24-dual-goal-probe.json", JSON.stringify(out, null, 2) + "\n");
console.log(JSON.stringify(out));
