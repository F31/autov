import { connect, wait } from './cdp-lib.mjs';

const cdp = await connect(9339);
console.log('PROJECTS_NAV', JSON.stringify(await cdp.clickText('项目')));
await wait(1200);
const cards = await cdp.evaluate(`JSON.stringify([...document.querySelectorAll('article.project-card')].map((c) => ({
  name: c.querySelector('h3')?.textContent?.trim(),
  state: c.querySelector('.project-state')?.textContent?.trim(),
  text: c.innerText.slice(0, 300),
})))`);
console.log('CARDS', cards);
const target = JSON.parse(cards).find((c) => c.name === 'Desktop CDP Fixed');
if (!target) throw new Error('Desktop CDP Fixed card missing');
await cdp.screenshot('target/t03active-00-project-list.png');
console.log('LIST_READY');
cdp.close();
