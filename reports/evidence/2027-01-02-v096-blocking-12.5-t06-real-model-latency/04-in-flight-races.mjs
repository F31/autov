import fs from 'node:fs';
import { connect, wait } from './cdp-lib.mjs';

const LOG = 'target/t06lat-proxy.log';
const PROJECT_A = 'Desktop CDP Fixed';
const PROJECT_B = 'Desktop CDP T06 Latency B';
const BASE = '映序项目复盘：哪些做法真正帮助用户完成了任务？我们记录了目标、授权资料、分镜、候选、预览、检查、导出与失败重试。';
const LONG = BASE.repeat(Math.ceil(1200 / BASE.length)).slice(0, 1200);
const EDITED = '你好，映序 🎬（真实模型在途改稿）';
const events = () => fs.existsSync(LOG) ? fs.readFileSync(LOG, 'utf8').split('\n').filter(Boolean).map((line) => JSON.parse(line)) : [];
const chatRequests = () => events().filter((entry) => entry.event === 'request' && String(entry.url || '').startsWith('/v1/chat/completions'));
const responseFor = (requestId) => events().find((entry) => entry.event === 'response' && entry.requestId === requestId) || null;
const results = { schema_version: 1, date: '2027-01-02', blocking_case: 'V096-T06 real Qwen in-flight edit/project-switch race', endpoint: 'http://127.0.0.1:8150/v1 (transparent observer proxy -> real llama-server 8152)', scenarioA: {}, scenarioB: {}, errors: [] };
const cdp = await connect(9338);
function assert(condition, message) { if (!condition) throw new Error(`ASSERTION FAILED: ${message}`); }
async function readCompact() {
  return JSON.parse(await cdp.evaluate(`JSON.stringify({
    project: document.querySelector('button[aria-label^="打开项目菜单"]')?.getAttribute('aria-label') ?? null,
    badge: document.querySelector('.revision-badge')?.textContent ?? null,
    candidate: document.querySelector('textarea[aria-label="选中文本内容"]')?.value ?? null,
    suggestion: document.querySelector('.assistant-message-suggestion')?.innerText ?? null,
    error: document.querySelector('.assistant-message-error')?.innerText ?? null,
    generating: document.body.innerText.includes('正在请求本地模型…'),
    drawer: !!document.querySelector('.assistant-drawer'),
    buttons: [...document.querySelectorAll('.assistant-drawer button')].map((b) => (b.innerText || '').trim()).filter(Boolean),
  })`));
}
async function readFull() {
  return JSON.parse(await cdp.evaluate(`JSON.stringify({
    project: document.querySelector('button[aria-label^="打开项目菜单"]')?.getAttribute('aria-label') ?? null,
    badge: document.querySelector('.revision-badge')?.textContent ?? null,
    candidate: document.querySelector('textarea[aria-label="选中文本内容"]')?.value ?? null,
    suggestion: document.querySelector('.assistant-message-suggestion')?.innerText ?? null,
    error: document.querySelector('.assistant-message-error')?.innerText ?? null,
    generating: document.body.innerText.includes('正在请求本地模型…'),
    drawer: !!document.querySelector('.assistant-drawer'),
    body: document.body.innerText,
    inputValues: [...document.querySelectorAll('input,textarea')].map((el) => String(el.value || '')),
  })`));
}
async function openProject(title, maxWaitMs = 6000) {
  let nav = await cdp.clickText('项目');
  if (!nav.clicked) { await wait(200); nav = await cdp.clickText('项目'); }
  assert(nav.clicked, `navigate to projects for ${title}`);
  const cardDeadline = Date.now() + maxWaitMs;
  let clickedAt = null;
  while (Date.now() < cardDeadline) {
    const state = await cdp.evaluate(`(() => {
      const card = [...document.querySelectorAll('article.project-card')].find((c) => (c.querySelector('h3')?.textContent || '').trim() === ${JSON.stringify(title)});
      if (!card) return 'missing';
      const button = card.querySelector('button.project-continue');
      if (!button) return 'no-button';
      button.click();
      return 'clicked';
    })()`);
    if (state === 'clicked') { clickedAt = Date.now(); break; }
    await wait(70);
  }
  assert(clickedAt !== null, `project card ${title} clicked`);
  const activeDeadline = Date.now() + maxWaitMs;
  while (Date.now() < activeDeadline) {
    const state = await cdp.evaluate(`JSON.stringify({
      label: document.querySelector('button[aria-label^="打开项目菜单"]')?.getAttribute('aria-label') ?? null,
      badge: document.querySelector('.revision-badge')?.textContent ?? null,
    })`);
    const parsed = JSON.parse(state);
    if (String(parsed.label || '').includes(title)) return { clickedAt, activeAt: Date.now(), badge: parsed.badge };
    await wait(70);
  }
  throw new Error(`project ${title} did not become active`);
}
async function openAssistantForA() {
  assert((await cdp.clickText('动画编辑')).clicked, 'open animation view');
  await wait(500);
  const selected = await cdp.evaluate(`(() => {
    const el = [...document.querySelectorAll('button')].find((button) => (button.getAttribute('aria-label') || '').startsWith('文本 · '));
    if (!el) return false;
    el.click();
    return true;
  })()`);
  assert(selected, 'select text layer');
  await wait(500);
  if (!(await cdp.evaluate('!!document.querySelector(".assistant-drawer")'))) {
    assert((await cdp.clickText('AI 助手')).clicked, 'open AI assistant');
    await wait(700);
  }
  assert((await cdp.clickText('脚本分镜')).clicked, 'open storyboard view');
  await wait(600);
}
async function prepareA() {
  const opened = await openProject(PROJECT_A);
  await openAssistantForA();
  return opened;
}
async function setSource(text) {
  const set = await cdp.setInput('textarea[aria-label="选中文本内容"]', text);
  assert(set.found && set.value === text, 'source text set');
  await wait(450);
}
async function waitPending(clickAt) {
  let pendingAt = null;
  const deadline = clickAt + 5000;
  while (Date.now() < deadline) {
    const state = await readCompact();
    if (state.generating) { pendingAt = Date.now(); break; }
    await wait(15);
  }
  assert(pendingAt !== null, 'request was pending');
  return pendingAt;
}
async function waitFreshRequest(known, label, timeoutMs = 4000) {
  const deadline = Date.now() + timeoutMs;
  let fresh = [];
  while (Date.now() < deadline) {
    fresh = chatRequests().filter((entry) => !known.has(entry.requestId));
    if (fresh.length >= 1) break;
    await wait(30);
  }
  assert(fresh.length === 1, `${label}: exactly one new chat request, got ${fresh.length}`);
  return fresh[0];
}
function waitResponse(requestId, timeoutMs = 45000) {
  return new Promise(async (resolve, reject) => {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      const response = responseFor(requestId);
      if (response) return resolve(response);
      await wait(80);
    }
    reject(new Error(`response timeout for ${requestId}`));
  });
}

try {
  // Scenario A: edit the candidate while the real model request is in flight.
  results.scenarioA.prepare = await prepareA();
  await setSource(LONG);
  const knownA = new Set(chatRequests().map((entry) => entry.requestId));
  const clickA = Date.now();
  assert((await cdp.clickText('改写')).clicked, 'scenario A click rewrite');
  const pendingA = await waitPending(clickA);
  const requestA = await waitFreshRequest(knownA, 'scenario A');
  const edit = await cdp.setInput('textarea[aria-label="选中文本内容"]', EDITED);
  const editAt = Date.now();
  assert(edit.found && edit.value === EDITED, 'scenario A candidate edited');
  const responseA = await waitResponse(requestA.requestId);
  await wait(450);
  const finalA = await readFull();
  results.scenarioA = {
    ...results.scenarioA,
    clickAt: clickA,
    pendingAt: pendingA,
    requestId: requestA.requestId,
    request: { ...requestA, messages: requestA.messages?.map((m) => ({ role: m.role, contentLength: String(m.content || '').length })) },
    response: responseA,
    editAt,
    editText: EDITED,
    pendingSeen: true,
    responseArrivedAfterEdit: responseA.finishedAtMs > editAt,
    modelResponseLength: String(responseA.content || '').length,
    modelResponseSnippet: String(responseA.content || '').slice(0, 200),
    final: {
      project: finalA.project, badge: finalA.badge, candidate: finalA.candidate,
      suggestion: finalA.suggestion, error: finalA.error, generating: finalA.generating,
      drawer: finalA.drawer, bodyLength: finalA.body.length,
    },
  };
  console.log('SCENARIO_A', JSON.stringify({
    requestId: requestA.requestId, durationMs: responseA.durationMs, editAt, responseFinishedAtMs: responseA.finishedAtMs,
    responseArrivedAfterEdit: responseA.finishedAtMs > editAt, final: results.scenarioA.final,
  }, null, 2));
  const modelTextA = String(responseA.content || '').trim();
  assert(finalA.project.includes(PROJECT_A), 'A project still active');
  assert(pendingA < editAt && editAt < responseA.finishedAtMs, 'edit happened while model request was in flight');
  assert(finalA.candidate === EDITED, 'A candidate keeps user edit');
  assert(finalA.suggestion === null, 'stale suggestion block not shown after A edit');
  assert(String(finalA.error || '').includes('原选中的文本、目标或版本已变化'), 'A stale targetChanged error shown');
  assert(String(finalA.badge || '').includes('v3'), 'A head remains v3');
  assert(!finalA.body.includes(modelTextA), 'late model response is not rendered in A DOM');
  assert(!finalA.inputValues.some((value) => value.includes(modelTextA)), 'late model response is not written into A inputs');
  await cdp.screenshot('target/t06lat-race-a-stale.png');

  // Scenario B: switch to another project while the real model request is in flight.
  await openProject(PROJECT_B);
  await wait(350);
  results.scenarioB.prepare = await prepareA();
  await setSource(LONG);
  const knownB = new Set(chatRequests().map((entry) => entry.requestId));
  const clickB = Date.now();
  assert((await cdp.clickText('扩写')).clicked, 'scenario B click expand');
  const pendingB = await waitPending(clickB);
  const requestB = await waitFreshRequest(knownB, 'scenario B');
  const switchB = await openProject(PROJECT_B);
  assert(switchB.activeAt < clickB + 5000, 'project switch completed while request should be in flight');
  let responseB = null;
  let responseSeenAt = null;
  let samples = [];
  let violations = [];
  const sampleDeadline = Date.now() + 45000;
  while (Date.now() < sampleDeadline) {
    const state = await readCompact();
    const atMs = Date.now();
    samples.push({ atMs, ...state });
    if (state.suggestion !== null) violations.push({ atMs, suggestion: state.suggestion });
    if (!responseB) responseB = responseFor(requestB.requestId);
    if (responseB && !responseSeenAt) responseSeenAt = atMs;
    if (responseB && Date.now() >= responseB.finishedAtMs + 1200) break;
    await wait(100);
  }
  if (!responseB) responseB = responseFor(requestB.requestId);
  assert(responseB !== null, 'scenario B real model response observed');
  const finalB = await readFull();
  results.scenarioB = {
    ...results.scenarioB,
    clickAt: clickB,
    pendingAt: pendingB,
    requestId: requestB.requestId,
    request: { ...requestB, messages: requestB.messages?.map((m) => ({ role: m.role, contentLength: String(m.content || '').length })) },
    response: responseB,
    switchAt: switchB.activeAt,
    responseFinishedAtMs: responseB.finishedAtMs,
    responseArrivedWhileBOpen: responseB.finishedAtMs > switchB.activeAt,
    sampleCount: samples.length,
    violations,
    samples: samples.filter((_, index) => index === 0 || index === samples.length - 1 || (samples[index].atMs >= responseB.finishedAtMs && samples[index].atMs <= responseB.finishedAtMs + 600)),
    final: {
      project: finalB.project, badge: finalB.badge,
      suggestion: finalB.suggestion, error: finalB.error, generating: finalB.generating,
      drawer: finalB.drawer, bodyLength: finalB.body.length,
    },
  };
  console.log('SCENARIO_B', JSON.stringify({
    requestId: requestB.requestId, durationMs: responseB.durationMs, switchAt: switchB.activeAt,
    responseFinishedAtMs: responseB.finishedAtMs, pendingAt: pendingB,
    responseArrivedWhileBOpen: responseB.finishedAtMs > switchB.activeAt, sampleCount: samples.length,
    violations: violations.length, final: results.scenarioB.final,
  }, null, 2));
  const modelTextB = String(responseB.content || '').trim();
  assert(responseB.finishedAtMs > switchB.activeAt, 'response arrived while project B was active');
  assert(pendingB < switchB.activeAt, 'switch happened while request was pending');
  assert(violations.length === 0, 'no suggestion block appeared while B active');
  assert(finalB.project.includes(PROJECT_B), 'B remains active when late response arrives');
  assert(String(finalB.badge || '').includes('v1'), 'B head remains v1');
  assert(finalB.suggestion === null, 'no suggestion block in B');
  assert(!finalB.body.includes(modelTextB), 'late model response not rendered in B DOM');
  assert(!finalB.inputValues.some((value) => value.includes(modelTextB)), 'late model response not written into B inputs');
  await cdp.screenshot('target/t06lat-race-b-switched.png');

  const returnedA = await openProject(PROJECT_A);
  await wait(700);
  const finalA2 = await readFull();
  results.scenarioB.returnedA = {
    switchAt: returnedA.activeAt,
    project: finalA2.project, badge: finalA2.badge, suggestion: finalA2.suggestion, error: finalA2.error,
    generating: finalA2.generating, drawer: finalA2.drawer,
    bodyLength: finalA2.body.length,
  };
  assert(finalA2.project.includes(PROJECT_A), 'returned to project A');
  assert(String(finalA2.badge || '').includes('v3'), 'A head remains v3 after return');
  assert(finalA2.suggestion === null, 'old suggestion does not reappear after return to A');
  assert(finalA2.error === null, 'no stale error reappears after return to A');
  assert(!finalA2.body.includes(modelTextB), 'old model response not in A body after return');
  assert(!finalA2.inputValues.some((value) => value.includes(modelTextB)), 'old model response not in A inputs after return');
  await cdp.screenshot('target/t06lat-race-b-returned-a.png');

  results.summary = {
    realModelRequests: 2,
    scenarioA: { requestId: requestA.requestId, durationMs: responseA.durationMs, editBeforeReturn: responseA.finishedAtMs > editAt, staleErrorShown: true, suggestionBlockShown: false, head: 'v3' },
    scenarioB: { requestId: requestB.requestId, durationMs: responseB.durationMs, responseWhileBOpen: responseB.finishedAtMs > switchB.activeAt, violations: 0, headB: 'v1', headA: 'v3', switchLatencyMs: switchB.activeAt - clickB, samples: samples.length },
  };
} catch (error) {
  results.errors.push(String(error?.stack ?? error));
  console.log('RACE_ERROR', String(error?.message ?? error));
} finally {
  fs.writeFileSync('target/t06lat-race-results.json', JSON.stringify(results, null, 2));
  cdp.close();
  console.log(results.errors.length ? 'T06LAT_RACE_FAILED' : 'T06LAT_RACE_DONE');
  await wait(200);
  process.exit(results.errors.length ? 1 : 0);
}
