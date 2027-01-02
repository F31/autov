import { connect, wait } from './cdp-lib.mjs';

const cdp = await connect(9338);
console.log('STORYBOARD', JSON.stringify(await cdp.clickText('脚本分镜')));
await wait(900);
const before = await cdp.describe();
console.log('BEFORE_INPUTS', JSON.stringify(before.inputs.filter((el) => el.aria).slice(-12)));
console.log('DRAWER', await cdp.evaluate('!!document.querySelector(".assistant-drawer")'));
const probeText = '映序项目复盘：哪些做法真正帮助用户完成了任务？我们记录了目标、授权资料、分镜、候选、预览、检查、导出与失败重试。';
console.log('SET', JSON.stringify(await cdp.setInput('textarea[aria-label="选中文本内容"]', probeText)));
await wait(600);
console.log('STATE_BEFORE', await cdp.evaluate(`JSON.stringify({
  candidate: document.querySelector('textarea[aria-label="选中文本内容"]')?.value ?? null,
  drawer: !!document.querySelector('.assistant-drawer'),
  generating: document.body.innerText.includes('正在请求本地模型…'),
  selection: document.querySelector('.assistant-drawer')?.innerText?.match(/当前选区：[^\\n]+/)?.[0] ?? null,
})`));
const started = Date.now();
console.log('GENERATE', JSON.stringify(await cdp.clickText('改写')));
let state = null;
let body = '';
for (let index = 0; index < 160; index += 1) {
  await wait(250);
  state = await cdp.describe();
  body = state.body;
  if (body.includes('本地模型建议') || body.includes('本地模型请求超时') || body.includes('无法连接本地模型') || body.includes('本地模型返回错误') || body.includes('本地模型响应无效') || body.includes('本地模型请求失败')) break;
}
console.log('ELAPSED_MS', Date.now() - started);
console.log('AFTER', JSON.stringify({
  elapsedMs: Date.now() - started,
  suggestion: await cdp.evaluate('document.querySelector(".assistant-message-suggestion")?.innerText ?? null'),
  error: await cdp.evaluate('document.querySelector(".assistant-message-error")?.innerText ?? null'),
  generating: body.includes('正在请求本地模型…'),
  bodyTail: body.slice(-1800),
  buttons: state.buttons.slice(-15),
}, null, 2));
await cdp.screenshot('target/t06lat-02-probe-suggestion.png');
console.log('DISMISS', JSON.stringify(await cdp.clickText('放弃建议')));
await wait(500);
console.log('DONE');
cdp.close();
