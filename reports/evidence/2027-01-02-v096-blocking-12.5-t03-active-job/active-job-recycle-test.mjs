import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { connect, wait } from './cdp-lib.mjs';

const CLI = 'dist\\autov-0.1.0-x86_64-pc-windows-msvc\\bin\\autov.exe';
const WS = path.resolve('target\\desktop-cdp-t03active-ws');
const PROJECT = 'project-1798846800892';
const TITLE = 'Desktop CDP Fixed';
const HEAD = 'rev-fab782828b74-6';
const results = {
  schema_version: 1,
  date: '2027-01-02',
  blocking_case: 'V096-T03 active real render job blocks project recycle (real desktop + real Host)',
  workspace: WS,
  project: PROJECT,
  project_title: TITLE,
  head_before: HEAD,
  scenario_duration_seconds: 60,
  steps: {},
  errors: [],
};
function cli(args, label, timeoutMs = 120000) {
  const out = spawnSync(CLI, args, {
    encoding: 'utf8',
    cwd: process.cwd(),
    timeout: timeoutMs,
    maxBuffer: 32 * 1024 * 1024,
    env: { ...process.env, AUTOV_WORKSPACE: WS, AUTOV_NO_AUTOSTART: '1' },
  });
  let parsed = null;
  try { parsed = JSON.parse((out.stdout || '').replace(/^\uFEFF/, '')); } catch {}
  const record = { args, status: out.status, stderr: out.stderr || '', parsed };
  if (label) {
    results.steps[label] = record;
    fs.writeFileSync(`target/t03active-${label}.json`, out.stdout || '');
    console.log('CLI', label, 'status', out.status, out.stderr ? out.stderr.slice(0, 220) : '');
  }
  return record;
}
function jobOf(parsed) {
  return parsed?.content?.job ?? parsed?.content ?? null;
}
function assert(condition, message) { if (!condition) throw new Error(`ASSERTION FAILED: ${message}`); }
const cdp = await connect(9339);
async function cards() {
  return JSON.parse(await cdp.evaluate(`JSON.stringify([...document.querySelectorAll('article.project-card')].map((c) => ({
    name: c.querySelector('h3')?.textContent?.trim(),
    state: c.querySelector('.project-state')?.textContent?.trim(),
    text: c.innerText.slice(0, 260),
  })))`));
}
async function statuses() {
  return JSON.parse(await cdp.evaluate('JSON.stringify([...document.querySelectorAll("[role=status], [role=alert]")].map((el) => el.textContent.trim()).filter(Boolean))'));
}
async function cardAction(title, actionText, waitMs = 1200) {
  const result = JSON.parse(await cdp.evaluate(`(() => {
    const card = [...document.querySelectorAll('article.project-card')].find((c) => (c.querySelector('h3')?.textContent || '').trim() === ${JSON.stringify(title)});
    if (!card) return JSON.stringify({ ok: false, reason: 'missing-card', names: [...document.querySelectorAll('article.project-card h3')].map((h) => h.textContent.trim()) });
    const details = card.querySelector('details.project-more');
    if (details) details.open = true;
    const button = [...card.querySelectorAll('.project-more-menu button')].find((b) => (b.textContent || '').trim() === ${JSON.stringify(actionText)});
    if (!button) return JSON.stringify({ ok: false, reason: 'missing-button', buttons: [...card.querySelectorAll('.project-more-menu button')].map((b) => b.textContent.trim()) });
    button.click();
    return JSON.stringify({ ok: true });
  })()`));
  console.log('CARD_ACTION', title, actionText, JSON.stringify(result));
  assert(result.ok, `card action ${actionText} clicked`);
  await wait(waitMs);
  return result;
}
async function goProjects() {
  const nav = await cdp.clickText('项目');
  if (!nav.clicked) { await wait(250); await cdp.clickText('项目'); }
  await wait(1100);
}
async function snapshot(label) {
  const state = JSON.parse(await cdp.evaluate(`JSON.stringify({
    project: document.querySelector('button[aria-label^="打开项目菜单"]')?.getAttribute('aria-label') ?? null,
    cards: [...document.querySelectorAll('article.project-card')].map((c) => ({
      name: c.querySelector('h3')?.textContent?.trim(),
      state: c.querySelector('.project-state')?.textContent?.trim(),
    })),
    statuses: [...document.querySelectorAll('[role="status"], [role="alert"]')].map((el) => el.textContent.trim()).filter(Boolean),
    filter: [...document.querySelectorAll('[role="tab"], button')].filter((el) => ['全部', '进行中', '已归档', '回收站'].includes((el.textContent || '').trim())).map((el) => ({ text: (el.textContent || '').trim(), pressed: el.getAttribute('aria-pressed') })),
  })`));
  results.steps[label] = state;
  await cdp.screenshot(`target/t03active-${label}.png`);
  console.log('SNAPSHOT', label, JSON.stringify(state));
  return state;
}

try {
  await goProjects();
  await cdp.clickText('全部');
  await wait(700);
  results.steps.baseline = await snapshot('00-project-list-before');

  const renderArgs = [
    'render', '--project', PROJECT, '--revision', HEAD, '--fps', '30',
    '--font', 'Microsoft YaHei=C:\\Windows\\Fonts\\msyh.ttc',
    '--font', 'Segoe UI Emoji=C:\\Windows\\Fonts\\seguiemj.ttf',
    '--font', 'Segoe UI Symbol=C:\\Windows\\Fonts\\seguisym.ttf',
    '--codec', 'libopenh264', '--key', `t03-active-render-60s-${Date.now()}`, '--no-wait',
  ];
  const start = cli(renderArgs, '01-render-start');
  assert(start.status === 0 && start.parsed, 'render --no-wait must succeed');
  assert(start.parsed.response === 'job_started', 'render response must be job_started');
  const jobId = start.parsed.content?.job?.job_id;
  assert(typeof jobId === 'string' && jobId.length > 0, 'render must return a job id');
  results.job_id = jobId;
  console.log('JOB_ID', jobId, 'initial_state', start.parsed.content.job.state);

  const jobBefore = cli(['job', 'get', jobId], '02-job-before-ui-recycle');
  const beforeJob = jobOf(jobBefore.parsed);
  results.steps.job_before_ui = { state: beforeJob?.state, job_id: beforeJob?.job_id, kind: beforeJob?.kind };
  assert(['queued', 'running'].includes(beforeJob?.state), `job must be active before UI recycle, got ${beforeJob?.state}`);

  const projectBefore = cli(['project', 'get', PROJECT], '03-project-before-ui-recycle');
  const beforeProject = projectBefore.parsed?.content;
  const metadataVersion = beforeProject?.metadata_version;
  results.metadata_version = metadataVersion;
  assert(beforeProject?.state === 'active', 'project must be active before recycle attempt');

  await cardAction(TITLE, '移入回收站', 1000);
  const afterUiAttempt = await snapshot('02-after-ui-recycle-attempt');
  const uiFailed = afterUiAttempt.statuses.some((text) => text.includes('项目操作失败'));
  assert(uiFailed, 'real desktop must show project action failed');
  const afterUiCards = afterUiAttempt.cards;
  assert(afterUiCards.find((c) => c.name === TITLE)?.state?.includes('进行中'), 'project card must remain active after rejected recycle');
  const jobAfterUi = cli(['job', 'get', jobId], '04-job-after-ui-recycle');
  const afterUiJob = jobOf(jobAfterUi.parsed);
  results.steps.job_after_ui = { state: afterUiJob?.state, job_id: afterUiJob?.job_id };
  assert(['queued', 'running'].includes(afterUiJob?.state), 'job must still be active after rejected UI recycle');
  const projectAfterUi = cli(['project', 'get', PROJECT], '05-project-after-ui-recycle');
  assert(projectAfterUi.parsed?.content?.state === 'active', 'project must remain active after rejected UI recycle');

  // Raw Host API error via the packaged CLI against the same real Host.
  const rawState = cli(['project', 'state', PROJECT, '--state', 'recycled', '--expected', String(metadataVersion), '--actor', 'local-user'], '06-raw-project-state-while-busy');
  const rawCode = rawState.parsed?.content?.code;
  const rawMessage = rawState.parsed?.content?.message;
  results.raw_busy = { status: rawState.status, code: rawCode, message: rawMessage, details: rawState.parsed?.content?.details };
  console.log('RAW_BUSY', JSON.stringify(results.raw_busy));
  assert(rawState.status !== 0, 'raw Host recycle while job is active must fail');
  assert(rawCode === 'project_busy', `raw Host error must be project_busy, got ${rawCode}`);
  const projectAfterRaw = cli(['project', 'get', PROJECT], '07-project-after-raw-busy');
  assert(projectAfterRaw.parsed?.content?.state === 'active', 'project must remain active after raw ProjectBusy');
  results.steps.project_after_raw = { state: projectAfterRaw.parsed?.content?.state, head: projectAfterRaw.parsed?.content?.head_revision_id, metadata_version: projectAfterRaw.parsed?.content?.metadata_version };

  // Cancel the real render job, wait for a terminal state, then retry in the real desktop.
  const cancel = cli(['job', 'cancel', jobId], '08-job-cancel');
  assert(cancel.status === 0, 'job cancel request must succeed');
  let terminal = null;
  const deadline = Date.now() + 60000;
  while (Date.now() < deadline) {
    const job = jobOf(cli(['job', 'get', jobId], null).parsed);
    if (job && ['succeeded', 'failed', 'cancelled', 'canceled'].includes(job.state)) { terminal = job; break; }
    await wait(500);
  }
  assert(terminal, 'job must reach terminal state after cancel request');
  results.cancelled_job_state = terminal.state;
  console.log('JOB_TERMINAL', terminal.state);
  const jobAfterCancel = cli(['job', 'get', jobId], '09-job-after-cancel');
  results.steps.job_after_cancel = { state: jobOf(jobAfterCancel.parsed)?.state, job_id: jobId };

  await goProjects();
  await snapshot('03-after-cancel-before-recycle');
  await cardAction(TITLE, '移入回收站', 1300);
  const afterRecycle = await snapshot('04-after-recycle-success');
  assert(afterRecycle.statuses.some((text) => text.includes('项目已移入回收站')), 'UI must confirm project moved to recycle bin');
  assert(afterRecycle.cards.find((c) => c.name === TITLE)?.state?.includes('回收站'), 'card must be in recycle bin state');
  const projectRecycled = cli(['project', 'get', PROJECT], '10-project-after-recycle');
  assert(projectRecycled.parsed?.content?.state === 'recycled', 'Host project state must be recycled');

  await cdp.clickText('回收站');
  await wait(900);
  const recycledFilter = await snapshot('05-recycle-filter');
  assert(recycledFilter.cards.some((c) => c.name === TITLE), 'recycle filter must list the project');
  await cardAction(TITLE, '还原', 1200);
  const afterRestore = await snapshot('06-after-restore');
  assert(afterRestore.statuses.some((text) => text.includes('项目已还原')), 'UI must confirm project restored');
  assert(!afterRestore.cards.some((c) => c.name === TITLE && c.state.includes('回收站')), 'restored project must leave the recycle filter');
  await cdp.clickText('全部');
  await wait(900);
  const allCards = await snapshot('07-all-after-restore');
  assert(allCards.cards.some((c) => c.name === TITLE && c.state.includes('进行中')), 'all filter must show active project');
  const projectFinal = cli(['project', 'get', PROJECT], '11-project-final');
  const finalProject = projectFinal.parsed?.content;
  assert(finalProject?.state === 'active', 'Host project state must be active after restore');
  assert(finalProject?.head_revision_id === HEAD, 'project head must remain v6');
  results.final_project = { state: finalProject.state, head: finalProject.head_revision_id, head_number: finalProject.head_revision_number, metadata_version: finalProject.metadata_version };
  results.summary = {
    job_id: jobId,
    job_state_before_ui_attempt: beforeJob.state,
    ui_failure_text: afterUiAttempt.statuses.find((text) => text.includes('项目操作失败')) || null,
    ui_generic_busy_message: uiFailed,
    raw_busy_code: rawCode,
    raw_busy_message: rawMessage,
    job_state_after_ui_attempt: afterUiJob.state,
    job_terminal_after_cancel: terminal.state,
    recycle_after_cancel: true,
    restore_after_recycle: true,
    final_project_state: finalProject.state,
    final_head: finalProject.head_revision_id,
  };
  console.log('SUMMARY', JSON.stringify(results.summary, null, 2));
} catch (error) {
  results.errors.push(String(error?.stack ?? error));
  console.log('T03ACTIVE_ERROR', String(error?.message ?? error));
} finally {
  fs.writeFileSync('target/t03active-results.json', JSON.stringify(results, null, 2));
  cdp.close();
  console.log(results.errors.length ? 'T03ACTIVE_FAILED' : 'T03ACTIVE_DONE');
  await wait(200);
  process.exit(results.errors.length ? 1 : 0);
}
