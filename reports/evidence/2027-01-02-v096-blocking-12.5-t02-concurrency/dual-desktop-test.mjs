import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { connect, wait } from './cdp-lib.mjs';

const CLI = 'dist\\autov-0.1.0-x86_64-pc-windows-msvc\\bin\\autov.exe';
const WS = path.resolve('target\\desktop-cdp-t02duo-ws');
const PROJECT = 'project-1798846800892';
const PROJECT_NAME = 'Desktop CDP Fixed';
const BASELINE_TEXT = 'T08 V5 未采用草稿';
const TEXT_A = 'T02 双桌面窗口A稿';
const TEXT_B = 'T02 双桌面窗口B稿';
const results = {
  schema_version: 1,
  date: '2027-01-02',
  blocking_case: 'V096-T02 real dual-desktop same-sequence draft conflict (partial)',
  workspace: WS,
  project: PROJECT,
  ports: { a: 9336, b: 9337 },
  steps: {},
  errors: [],
};

function cli(args, label) {
  const out = spawnSync(CLI, args, {
    encoding: 'utf8',
    cwd: process.cwd(),
    timeout: 30000,
    env: { ...process.env, AUTOV_WORKSPACE: WS, AUTOV_NO_AUTOSTART: '1' },
  });
  let parsed = null;
  try { parsed = JSON.parse((out.stdout || '').replace(/^\uFEFF/, '')); } catch {}
  const record = { status: out.status, stderr: out.stderr || '', parsed };
  if (label) {
    fs.writeFileSync(`target/t02duo-${label}.json`, out.stdout || '');
    results.steps[label] = record;
  }
  console.log('CLI', label, 'status', out.status, out.stderr ? out.stderr.slice(0, 200) : '');
  return record;
}
function drafts(label) {
  const record = cli(['draft', 'list', '--project', PROJECT, '--actor', 'local-user'], label);
  const content = record.parsed?.content ?? [];
  console.log('DRAFTS', label, JSON.stringify(content.map((d) => ({ draft_id: d.draft_id, draft_seq: d.draft_seq, text: d.payload?.text }))));
  return content;
}
function assert(condition, message) {
  if (!condition) throw new Error(`ASSERTION FAILED: ${message}`);
}
async function readUi(cdp) {
  return JSON.parse(await cdp.evaluate(`JSON.stringify({
    projectMenu: document.querySelector('button[aria-label^="打开项目菜单"]')?.getAttribute('aria-label') ?? null,
    badge: document.querySelector('.revision-badge')?.textContent ?? null,
    draftValue: document.querySelector('textarea[aria-label="草稿内容"]')?.value ?? null,
    draftPanel: document.querySelector('.draft-panel')?.innerText ?? null,
    statuses: [...document.querySelectorAll('[role="status"], [role="alert"]')].map((el) => el.innerText.trim()).filter(Boolean).slice(0, 12),
  })`));
}
async function openProjectAndDraft(cdp, label) {
  await cdp.clickText('项目');
  await wait(1200);
  const cards = await cdp.evaluate(`JSON.stringify([...document.querySelectorAll('article.project-card')].map((c) => (c.querySelector('h3')?.textContent || '').trim()))`);
  console.log(label, 'CARDS', cards);
  const opened = await cdp.evaluate(`(() => {
    const card = [...document.querySelectorAll('article.project-card')].find((c) => (c.querySelector('h3')?.textContent || '').trim() === ${JSON.stringify(PROJECT_NAME)});
    if (!card) return 'missing';
    card.querySelector('button.project-continue')?.click();
    return 'clicked';
  })()`);
  assert(opened === 'clicked', `${label}: project card not found`);
  await wait(2200);
  await cdp.clickText('动画编辑');
  await wait(800);
  const tab = await cdp.evaluate(`(() => {
    const el = [...document.querySelectorAll('button.left-pane-tab')].find((b) => b.textContent.includes('草稿'));
    if (el) el.click();
    return !!el;
  })()`);
  assert(tab, `${label}: draft tab not found`);
  await wait(700);
}
async function axSummary(cdp, label) {
  const ax = await cdp.send('Accessibility.getFullAXTree');
  const nodes = (ax.nodes || []).map((node) => ({
    role: node.role?.value ?? null,
    name: node.name?.value ?? null,
    description: node.description?.value ?? null,
  })).filter((node) => node.name || node.role);
  fs.writeFileSync(`target/t02duo-${label}-ax.json`, JSON.stringify({ node_count: nodes.length, nodes }, null, 2));
  return nodes.length;
}

let a;
let b;
try {
  a = await connect(9336);
  b = await connect(9337);
  await openProjectAndDraft(a, 'A');
  await openProjectAndDraft(b, 'B');
  const baselineA = await readUi(a);
  const baselineB = await readUi(b);
  results.steps.baselineA = baselineA;
  results.steps.baselineB = baselineB;
  console.log('BASELINE_A', JSON.stringify(baselineA, null, 2));
  console.log('BASELINE_B', JSON.stringify(baselineB, null, 2));
  assert(baselineA.draftValue === BASELINE_TEXT, 'A baseline draft text');
  assert(baselineB.draftValue === BASELINE_TEXT, 'B baseline draft text');
  assert(baselineA.badge === '版本 v5', 'A baseline badge');
  assert(baselineB.badge === '版本 v5', 'B baseline badge');
  await a.screenshot('target/t02duo-01-a-baseline.png');
  await b.screenshot('target/t02duo-01-b-baseline.png');
  results.steps.baselineAxA = await axSummary(a, 'baseline-a');
  results.steps.baselineAxB = await axSummary(b, 'baseline-b');
  const baselineDrafts = drafts('drafts-baseline');
  assert(baselineDrafts.length === 1 && baselineDrafts[0].draft_seq === 1 && baselineDrafts[0].payload?.text === BASELINE_TEXT, 'Host baseline draft must be seq1');

  // Window A: write its text. The draft panel auto-saves; if not, explicitly save.
  const inputA = await a.setInput('textarea[aria-label="草稿内容"]', TEXT_A);
  console.log('INPUT_A', JSON.stringify(inputA));
  await wait(2200);
  let afterA = drafts('drafts-after-a');
  if (afterA.length === 1 && afterA[0].draft_seq === 1) {
    console.log('A_NEEDS_EXPLICIT_SAVE', JSON.stringify(await a.clickText('保存草稿')));
    await wait(1800);
    afterA = drafts('drafts-after-a-explicit');
  }
  assert(afterA.length === 1, 'A save must leave exactly one draft');
  assert(afterA[0].draft_seq === 2, `A save must produce seq2, got ${afterA[0].draft_seq}`);
  assert(afterA[0].payload?.text === TEXT_A, 'A save payload text');
  const uiAfterA = await readUi(a);
  results.steps.afterA = uiAfterA;
  console.log('AFTER_A_UI', JSON.stringify(uiAfterA, null, 2));
  console.log('AFTER_A_DRAFTS', JSON.stringify(afterA));
  await a.screenshot('target/t02duo-02-a-after-save.png');
  results.steps.afterAAx = await axSummary(a, 'a-after-save');

  // Window B must still hold seq1 locally; set its own text and observe rejection.
  const beforeB = await readUi(b);
  results.steps.beforeB = beforeB;
  console.log('BEFORE_B_UI', JSON.stringify(beforeB, null, 2));
  assert(beforeB.draftValue === BASELINE_TEXT, 'B must still hold its baseline text before editing');
  assert(!(beforeB.draftPanel || '').includes('序号 2'), 'B must not have refreshed to seq2 before the conflict test');
  const inputB = await b.setInput('textarea[aria-label="草稿内容"]', TEXT_B);
  console.log('INPUT_B', JSON.stringify(inputB));
  await wait(2400);
  let uiAfterB = await readUi(b);
  let hostAfterB = drafts('drafts-after-b-conflict');
  if (hostAfterB.length === 1 && hostAfterB[0].draft_seq === 2 && hostAfterB[0].payload?.text === TEXT_A && !uiAfterB.statuses.some((s) => s.includes('序号冲突'))) {
    console.log('B_NO_AUTOSAVE_TRY_EXPLICIT', JSON.stringify(await b.clickText('保存草稿')));
    await wait(1800);
    uiAfterB = await readUi(b);
    hostAfterB = drafts('drafts-after-b-explicit-conflict');
  }
  results.steps.afterBConflict = uiAfterB;
  console.log('AFTER_B_UI', JSON.stringify(uiAfterB, null, 2));
  console.log('AFTER_B_DRAFTS', JSON.stringify(hostAfterB));
  const conflictText = [...uiAfterB.statuses, uiAfterB.draftPanel || ''].join('\n');
  await b.screenshot('target/t02duo-03-b-conflict.png');
  results.steps.afterBAx = await axSummary(b, 'b-conflict');
  assert(uiAfterB.draftValue === TEXT_B, 'B must keep its input after the rejected save');
  assert(conflictText.includes('保存失败'), 'B must show save failure');
  assert(conflictText.includes('序号冲突'), 'B must show sequence conflict');
  assert(conflictText.includes('未静默覆盖'), 'B must state that input was not silently overwritten');
  assert(hostAfterB.length === 1, 'Host must still have exactly one draft after conflict');
  assert(hostAfterB[0].draft_seq === 2 && hostAfterB[0].payload?.text === TEXT_A, 'Host must retain A seq2 draft unchanged');

  // Window B: refresh Host draft, keep its local text, then save as seq3.
  const refresh = await b.evaluate(`(() => {
    const button = [...document.querySelectorAll('.draft-panel button')].find((el) => (el.textContent || '').includes('刷新'));
    if (!button) return 'missing';
    button.click();
    return 'clicked';
  })()`);
  console.log('B_REFRESH', refresh);
  await wait(1000);
  const afterRefresh = await readUi(b);
  results.steps.afterRefresh = afterRefresh;
  console.log('AFTER_REFRESH_UI', JSON.stringify(afterRefresh, null, 2));
  assert(afterRefresh.draftValue === TEXT_B, 'B local text should remain after refresh before resave');
  const saveB = await b.clickText('保存草稿');
  console.log('B_SAVE_AFTER_REFRESH', JSON.stringify(saveB));
  await wait(2000);
  const afterRecovery = await readUi(b);
  const recoveredDrafts = drafts('drafts-after-b-recovery');
  results.steps.afterRecovery = afterRecovery;
  console.log('AFTER_RECOVERY_UI', JSON.stringify(afterRecovery, null, 2));
  console.log('AFTER_RECOVERY_DRAFTS', JSON.stringify(recoveredDrafts));
  await b.screenshot('target/t02duo-04-b-recovered.png');
  assert(recoveredDrafts.length === 1, 'Host must have exactly one recovered draft');
  assert(recoveredDrafts[0].draft_seq === 3 && recoveredDrafts[0].payload?.text === TEXT_B, 'B recovery must save seq3 with B text');
  results.steps.hostFinal = recoveredDrafts;
  results.steps.aFinal = await readUi(a);
  console.log('A_FINAL_UI', JSON.stringify(results.steps.aFinal, null, 2));
  await a.screenshot('target/t02duo-05-a-after-b-recovery.png');
  results.summary = {
    two_windows: true,
    baseline_seq: 1,
    a_save_seq: 2,
    b_conflict_kept_input: true,
    b_conflict_host_draft_seq: 2,
    b_conflict_host_draft_text: TEXT_A,
    b_recovery_seq: 3,
    b_recovery_text: TEXT_B,
    host_draft_count_final: recoveredDrafts.length,
  };
} catch (error) {
  results.errors.push(String(error?.stack ?? error));
  console.log('T02DUO_ERROR', String(error?.message ?? error));
} finally {
  try { a?.close(); } catch {}
  try { b?.close(); } catch {}
  fs.writeFileSync('target/t02duo-desktop-results.json', JSON.stringify(results, null, 2));
  console.log(results.errors.length ? 'T02DUO_FAILED' : 'T02DUO_DONE');
  await wait(300);
  process.exit(results.errors.length ? 1 : 0);
}
