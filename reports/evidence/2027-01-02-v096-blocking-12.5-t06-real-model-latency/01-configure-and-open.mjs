import { connect, wait } from './cdp-lib.mjs';

const cdp = await connect(9338);
console.log('SETTINGS', JSON.stringify(await cdp.clickText('设置')));
await wait(900);
console.log('ENABLE', await cdp.evaluate(`(() => {
  const el = document.querySelector('input[aria-label="启用本地 AI 端点"]');
  if (!el) return 'missing';
  if (!el.checked) el.click();
  return el.checked;
})()`));
console.log('URL', JSON.stringify(await cdp.setInput('input[type="url"]', 'http://127.0.0.1:8150/v1')));
console.log('MODEL', JSON.stringify(await cdp.setInput('input[aria-label="模型名称"]', 'qwen2.5-1.5b-instruct')));
console.log('SAVE', JSON.stringify(await cdp.clickText('保存本地 AI 设置')));
await wait(1300);
const settingsState = await cdp.describe();
console.log('SETTINGS_BODY', settingsState.body.slice(-700));
await cdp.screenshot('target/t06lat-01-settings.png');
console.log('PROJECTS_NAV', JSON.stringify(await cdp.clickText('项目')));
await wait(1200);
const cards = await cdp.evaluate(`JSON.stringify([...document.querySelectorAll('article.project-card')].map((c) => (c.querySelector('h3')?.textContent || '').trim()))`);
console.log('CARDS', cards);
const opened = await cdp.evaluate(`(() => {
  const card = [...document.querySelectorAll('article.project-card')].find((c) => (c.querySelector('h3')?.textContent || '').trim() === 'Desktop CDP Fixed');
  if (!card) return 'missing';
  card.querySelector('button.project-continue')?.click();
  return 'clicked';
})()`);
console.log('OPEN_A', opened);
await wait(2200);
console.log('ANIMATION', JSON.stringify(await cdp.clickText('动画编辑')));
await wait(800);
const selected = await cdp.evaluate(`(() => {
  const el = [...document.querySelectorAll('button')].find((button) => (button.getAttribute('aria-label') || '').startsWith('文本 · '));
  if (!el) return 'missing';
  el.click();
  return JSON.stringify({ aria: el.getAttribute('aria-label'), text: el.innerText });
})()`);
console.log('SELECTED', selected);
await wait(900);
if (!(await cdp.evaluate('!!document.querySelector(".assistant-drawer")'))) {
  console.log('CLICK_ASSISTANT', JSON.stringify(await cdp.clickText('AI 助手')));
  await wait(900);
}
const state = await cdp.describe();
console.log('BUTTONS', JSON.stringify(state.buttons.slice(-25)));
console.log('INPUTS', JSON.stringify(state.inputs.slice(-10)));
console.log('BODY_TAIL', state.body.slice(-2200));
await cdp.screenshot('target/t06lat-01-assistant-open.png');
cdp.close();
