import fs from 'node:fs';
import { connect, wait } from './cdp-lib.mjs';

const LOG = 'target/t06lat-proxy.log';
const events = () => fs.existsSync(LOG) ? fs.readFileSync(LOG, 'utf8').split('\n').filter(Boolean).map((line) => JSON.parse(line)) : [];
const chat = () => events().filter((entry) => entry.event === 'request' && String(entry.url || '').startsWith('/v1/chat/completions'));
const cdp = await connect(9338);
const base = '映序项目复盘：哪些做法真正帮助用户完成了任务？我们记录了目标、授权资料、分镜、候选、预览、检查、导出与失败重试。';
const text = base.repeat(Math.ceil(1200 / base.length)).slice(0, 1200);
const known = new Set(chat().map((entry) => entry.requestId));
const set = await cdp.setInput('textarea[aria-label="选中文本内容"]', text);
console.log('SET', JSON.stringify({ found: set.found, length: set.value?.length }));
await wait(500);
const started = Date.now();
console.log('CLICK', JSON.stringify(await cdp.clickText('扩写')));
let final = null;
const deadline = Date.now() + 45000;
while (Date.now() < deadline) {
  await wait(150);
  final = JSON.parse(await cdp.evaluate(`JSON.stringify({
    suggestion: document.querySelector('.assistant-message-suggestion')?.innerText ?? null,
    error: document.querySelector('.assistant-message-error')?.innerText ?? null,
    generating: document.body.innerText.includes('正在请求本地模型…'),
    badge: document.querySelector('.revision-badge')?.textContent ?? null,
  })`));
  if (final.suggestion || final.error) break;
}
const elapsedMs = Date.now() - started;
await wait(250);
const req = chat().find((entry) => !known.has(entry.requestId));
const resp = req ? events().find((entry) => entry.event === 'response' && entry.requestId === req.requestId) : null;
console.log('RESULT', JSON.stringify({ elapsedMs, final, requestId: req?.requestId, proxyDurationMs: resp?.durationMs, usage: resp?.usage, contentSnippet: String(resp?.content || '').slice(0, 100) }, null, 2));
await cdp.screenshot('target/t06lat-02b-expand-1200.png');
if (await cdp.evaluate(`!![...document.querySelectorAll('.assistant-drawer button')].find((b) => (b.innerText || '').trim() === '放弃建议')`)) {
  console.log('DISMISS', JSON.stringify(await cdp.clickText('放弃建议')));
  await wait(300);
}
fs.writeFileSync('target/t06lat-expand-probe.json', JSON.stringify({ elapsedMs, final, request: req, response: resp }, null, 2));
cdp.close();
process.exit(final?.suggestion ? 0 : 1);
