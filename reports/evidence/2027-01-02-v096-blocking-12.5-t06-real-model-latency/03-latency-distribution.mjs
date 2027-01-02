import fs from 'node:fs';
import { connect, wait } from './cdp-lib.mjs';

const LOG = 'target/t06lat-proxy.log';
const events = () => fs.existsSync(LOG)
  ? fs.readFileSync(LOG, 'utf8').split('\n').filter(Boolean).map((line) => JSON.parse(line))
  : [];
const chatRequests = () => events().filter((entry) => entry.event === 'request' && String(entry.url || '').startsWith('/v1/chat/completions'));
const responseFor = (requestId) => events().find((entry) => entry.event === 'response' && entry.requestId === requestId) || null;
const baseText = '映序项目复盘：哪些做法真正帮助用户完成了任务？我们记录了目标、授权资料、分镜、候选、预览、检查、导出与失败重试。';
const lengths = [57, 250, 500, 800, 1200, 1600];
const results = {
  schema_version: 1,
  date: '2027-01-02',
  blocking_case: 'V096-T06 real model latency distribution and in-flight races',
  model_endpoint: 'http://127.0.0.1:8150/v1 (transparent observer proxy -> real llama-server http://127.0.0.1:8152)',
  model: 'qwen2.5-1.5b-instruct',
  server_launch: 'llama-server qwen2.5-1.5b-instruct-q4_k_m.gguf -c 4096 -t 4 -n 256 --no-webui',
  samples: [],
  errors: [],
};
const cdp = await connect(9338);
function assert(condition, message) { if (!condition) throw new Error(`ASSERTION FAILED: ${message}`); }
const readState = async () => JSON.parse(await cdp.evaluate(`JSON.stringify({
  candidate: document.querySelector('textarea[aria-label="选中文本内容"]')?.value ?? null,
  suggestion: document.querySelector('.assistant-message-suggestion')?.innerText ?? null,
  error: document.querySelector('.assistant-message-error')?.innerText ?? null,
  generating: document.body.innerText.includes('正在请求本地模型…'),
  badge: document.querySelector('.revision-badge')?.textContent ?? null,
  drawer: !!document.querySelector('.assistant-drawer'),
  buttons: [...document.querySelectorAll('.assistant-drawer button')].map((b) => (b.innerText || '').trim()).filter(Boolean),
})`));

try {
  for (const length of lengths) {
    if (await cdp.evaluate(`!![...document.querySelectorAll('.assistant-drawer button')].find((b) => (b.innerText || '').trim() === '放弃建议')`)) {
      await cdp.clickText('放弃建议');
      await wait(300);
    }
    const text = baseText.repeat(Math.ceil(length / baseText.length)).slice(0, length);
    const set = await cdp.setInput('textarea[aria-label="选中文本内容"]', text);
    assert(set.found && set.value.length === length, `candidate set for length ${length}`);
    await wait(500);
    const before = await readState();
    assert(!before.generating && before.suggestion === null && before.error === null, `clean state before request ${length}`);
    const known = new Set(chatRequests().map((entry) => entry.requestId));
    const clicked = await cdp.clickText('改写');
    assert(clicked.clicked, `rewrite click for length ${length}`);
    const started = Date.now();
    let pendingSeen = false;
    let final = null;
    const deadline = Date.now() + 45000;
    while (Date.now() < deadline) {
      await wait(150);
      const state = await readState();
      if (state.generating) pendingSeen = true;
      if (state.suggestion || state.error) { final = state; break; }
    }
    const uiElapsedMs = Date.now() - started;
    if (!final) final = await readState();
    await wait(250);
    const freshRequests = chatRequests().filter((entry) => !known.has(entry.requestId));
    assert(freshRequests.length === 1, `one model request for length ${length}, got ${freshRequests.length}`);
    const request = freshRequests[0];
    const response = responseFor(request.requestId);
    assert(response, `proxy response observed for length ${length}`);
    const promptChars = request.messages.reduce((sum, message) => sum + String(message.content || '').length, 0);
    const sample = {
      length,
      requestId: request.requestId,
      startedAt: request.startedAt,
      promptChars,
      promptTokens: response.usage?.prompt_tokens ?? null,
      completionTokens: response.usage?.completion_tokens ?? null,
      totalTokens: response.usage?.total_tokens ?? null,
      proxyDurationMs: response.durationMs,
      uiElapsedMs,
      pendingSeen,
      suggestionPresent: final.suggestion !== null,
      error: final.error,
      finishReason: response.finish_reason,
      responseChars: String(response.content || '').length,
      responseSnippet: String(response.content || '').slice(0, 160),
      headBadge: final.badge,
    };
    results.samples.push(sample);
    console.log('SAMPLE', JSON.stringify(sample));
    const screenshot = `target/t06lat-latency-${length}.png`;
    await cdp.screenshot(screenshot);
    if (await cdp.evaluate(`!![...document.querySelectorAll('.assistant-drawer button')].find((b) => (b.innerText || '').trim() === '放弃建议')`)) {
      await cdp.clickText('放弃建议');
      await wait(300);
    }
  }
  const durations = results.samples.map((s) => s.proxyDurationMs).sort((a, b) => a - b);
  const median = durations[Math.floor(durations.length / 2)];
  results.summary = {
    samples: results.samples.length,
    minMs: durations[0],
    medianMs: median,
    maxMs: durations[durations.length - 1],
    durationsMs: results.samples.map((s) => s.proxyDurationMs),
    allRequestsObserved: results.samples.every((s) => s.proxyDurationMs > 0 && s.pendingSeen),
    maxSampleRequestId: results.samples.reduce((a, b) => (a.proxyDurationMs >= b.proxyDurationMs ? a : b)).requestId,
    maxSampleLength: results.samples.reduce((a, b) => (a.proxyDurationMs >= b.proxyDurationMs ? a : b)).length,
    allHeadV3: results.samples.every((s) => String(s.headBadge || '').includes('v3')),
  };
  console.log('SUMMARY', JSON.stringify(results.summary, null, 2));
} catch (error) {
  results.errors.push(String(error?.stack ?? error));
  console.log('LATENCY_ERROR', String(error?.message ?? error));
} finally {
  fs.writeFileSync('target/t06lat-latency-results.json', JSON.stringify(results, null, 2));
  cdp.close();
  console.log(results.errors.length ? 'T06LAT_LATENCY_FAILED' : 'T06LAT_LATENCY_DONE');
  await wait(200);
  process.exit(results.errors.length ? 1 : 0);
}
