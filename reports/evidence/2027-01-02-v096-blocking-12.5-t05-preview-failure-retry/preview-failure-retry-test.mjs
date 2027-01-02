import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { connect, wait } from './cdp-lib.mjs';

const CLI = 'dist\\autov-0.1.0-x86_64-pc-windows-msvc\\bin\\autov.exe';
const WS = path.resolve('target\\desktop-cdp-t05fail-ws');
const PROJECT = 'project-1798846800892';
const TITLE = 'Desktop CDP Fixed';
const BLOCK = path.resolve('target\\t05-worker-block.flag');
const WRAPPER_LOG = path.resolve('target\\t05-worker-wrapper.log');
const results = {
  schema_version: 1,
  date: '2027-01-02',
  blocking_case: 'V096-T05 real preview worker failure and explicit UI retry (controlled worker fault injection)',
  workspace: WS,
  project: PROJECT,
  project_title: TITLE,
  steps: {},
  errors: [],
};
function cli(args, label, timeoutMs = 30000) {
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
    fs.writeFileSync(`target/t05fail-${label}.json`, out.stdout || '');
  }
  console.log('CLI', label || '', 'status', out.status, out.stderr ? out.stderr.slice(0, 200) : '');
  return record;
}
function jobOf(parsed) { return parsed?.content?.job ?? parsed?.content ?? null; }
function jobsList() {
  const record = cli(['jobs', 'list', '--project', PROJECT], null);
  return record.parsed?.content ?? [];
}
function assert(condition, message) { if (!condition) throw new Error(`ASSERTION FAILED: ${message}`); }
const cdp = await connect(9340);
async function peek() {
  return JSON.parse(await cdp.evaluate(`JSON.stringify({
    previewStatus: document.querySelector('.preview-status')?.textContent?.trim() ?? null,
    previewSource: document.querySelector('.preview-status')?.getAttribute('data-preview-source') ?? null,
    retryButton: document.querySelector('.preview-retry')?.innerText?.trim() ?? null,
    stageFrameSrc: document.querySelector('img.stage-frame')?.getAttribute('src') ?? null,
  })`));
}
async function snapshot(label) {
  const state = JSON.parse(await cdp.evaluate(`JSON.stringify({
    project: document.querySelector('button[aria-label^="打开项目菜单"]')?.getAttribute('aria-label') ?? null,
    badge: document.querySelector('.revision-badge')?.textContent ?? null,
    previewStatus: document.querySelector('.preview-status')?.textContent?.trim() ?? null,
    previewStatusKey: document.querySelector('.preview-status')?.getAttribute('data-status') ?? null,
    previewSource: document.querySelector('.preview-status')?.getAttribute('data-preview-source') ?? null,
    retryButton: document.querySelector('.preview-retry')?.innerText?.trim() ?? null,
    stageFrameSrc: document.querySelector('img.stage-frame')?.getAttribute('src') ?? null,
    stageFrameAlt: document.querySelector('img.stage-frame')?.getAttribute('alt') ?? null,
    statuses: [...document.querySelectorAll('[role="status"], [role="alert"]')].map((el) => el.textContent.trim()).filter(Boolean),
    buttons: [...document.querySelectorAll('button')].map((el) => (el.innerText || el.getAttribute('aria-label') || '').trim()).filter(Boolean).slice(-35),
    bodyTail: document.body.innerText.slice(-1200),
  })`));
  results.steps[label] = state;
  if (label) {
    fs.writeFileSync(`target/t05fail-${label}.json`, JSON.stringify(state, null, 2));
    await cdp.screenshot(`target/t05fail-${label}.png`);
  }
  console.log('SNAPSHOT', label, JSON.stringify(state));
  return state;
}
function wrapperLog() { return fs.existsSync(WRAPPER_LOG) ? fs.readFileSync(WRAPPER_LOG, 'utf8') : ''; }
async function waitFor(predicate, timeoutMs, label) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const state = await peek();
    if (predicate(state)) { console.log('OBSERVED', label, JSON.stringify(state)); return state; }
    await wait(150);
  }
  return null;
}

try {
  assert(fs.existsSync(BLOCK), 'worker block file must exist before opening the project');
  results.wrapperLogBeforeOpen = wrapperLog();
  const headBefore = cli(['project', 'get', PROJECT], 'baseline-project');
  results.headBefore = headBefore.parsed?.content?.head_revision_id ?? null;
  assert(typeof results.headBefore === 'string' && results.headBefore.length > 0, 'baseline project head must be readable');
  const baselineJobs = jobsList();
  results.baselineJobIds = baselineJobs.map((job) => job.job_id);
  console.log('BASELINE_JOBS', baselineJobs.length);

  console.log('PROJECTS_NAV', JSON.stringify(await cdp.clickText('项目')));
  await wait(1200);
  const cards = await cdp.evaluate(`JSON.stringify([...document.querySelectorAll('article.project-card')].map((c) => (c.querySelector('h3')?.textContent || '').trim()))`);
  console.log('CARDS', cards);
  assert(JSON.parse(cards).includes(TITLE), 'project A card must exist');
  const openA = await cdp.evaluate(`(() => {
    const card = [...document.querySelectorAll('article.project-card')].find((c) => (c.querySelector('h3')?.textContent || '').trim() === ${JSON.stringify(TITLE)});
    if (!card) return 'missing';
    card.querySelector('button.project-continue')?.click();
    return 'clicked';
  })()`);
  assert(openA === 'clicked', 'open project A');
  console.log('OPEN_A', openA);
  await wait(1600);
  // Ensure the animation view with the stage preview is visible.
  const animation = await cdp.clickText('动画编辑');
  console.log('CLICK_ANIMATION', JSON.stringify(animation));
  await wait(800);
  const selected = await cdp.evaluate(`(() => {
    const el = [...document.querySelectorAll('button')].find((button) => (button.getAttribute('aria-label') || '').startsWith('文本 · '));
    if (!el) return false;
    el.click();
    return true;
  })()`);
  console.log('SELECTED_TEXT_LAYER', selected);
  await wait(500);
  const failure = await waitFor(
    (state) => state.previewStatus === '真实帧不可用 · 近似预览' || state.retryButton === '重试真实帧',
    20000,
    'preview-failure',
  );
  assert(failure !== null, 'real preview failure state was shown');
  await wait(300);
  const failureSnapshot = await snapshot('02-preview-failure');

  const blockedJobs = jobsList();
  const newBlockedJobs = blockedJobs.filter((job) => !results.baselineJobIds.includes(job.job_id));
  results.blockedJobs = newBlockedJobs;
  console.log('NEW_BLOCKED_JOBS', JSON.stringify(newBlockedJobs));
  for (const job of newBlockedJobs) {
    const detail = cli(['job', 'get', job.job_id], null);
    results.steps[`job_failed_${job.job_id}`] = detail;
    fs.writeFileSync(`target/t05fail-job-failed-${job.job_id}.json`, JSON.stringify(detail, null, 2));
  }
  const blockedLog = wrapperLog();
  results.wrapperLogAfterFailure = blockedLog;
  console.log('WRAPPER_LOG_AFTER_FAILURE', blockedLog);
  assert(blockedLog.includes('invocation=blocked'), 'wrapper log must show a blocked invocation');
  assert(!blockedLog.includes('invocation=delegate'), 'no real worker invocation before explicit retry');
  assert(failureSnapshot.retryButton === '重试真实帧', 'retry real frame button must be present');
  assert(failureSnapshot.previewSource === 'approx', 'failed preview must fall back to approximate source');
  assert(failureSnapshot.stageFrameSrc === null, 'no real frame should be shown on failure');

  // Remove the controlled block, then use the real desktop retry button.
  fs.unlinkSync(BLOCK);
  console.log('BLOCK_REMOVED', !fs.existsSync(BLOCK));
  const retryClick = await cdp.evaluate(`(() => {
    const button = document.querySelector('.preview-retry');
    if (!button) return 'missing';
    button.click();
    return 'clicked';
  })()`);
  console.log('RETRY_CLICK', retryClick);
  assert(retryClick === 'clicked', 'click real preview retry');
  const success = await waitFor(
    (state) => (state.previewSource === 'frame' && typeof state.stageFrameSrc === 'string' && state.stageFrameSrc.length > 0) || state.previewStatus === '真实渲染帧 · 镜头起始',
    30000,
    'preview-success',
  );
  assert(success !== null, 'real preview retry succeeded and rendered a frame');
  await wait(600);
  const successSnapshot = await snapshot('04-preview-retry-success');
  await wait(400);
  const finalLog = wrapperLog();
  results.wrapperLogAfterRetry = finalLog;
  console.log('WRAPPER_LOG_AFTER_RETRY', finalLog);
  assert(finalLog.includes('invocation=delegate'), 'wrapper log must show delegation to the real worker');
  assert(successSnapshot.retryButton === null, 'retry button should disappear after success');
  assert(successSnapshot.previewSource === 'frame', 'preview should now be a real frame');
  assert(typeof successSnapshot.stageFrameSrc === 'string' && successSnapshot.stageFrameSrc.includes('autov-media'), 'stage frame URL should be a real autov-media frame');
  assert(successSnapshot.previewStatus.includes('真实渲染帧'), 'preview status should show real frame');

  const afterSuccessJobs = jobsList();
  const newSuccessJobs = afterSuccessJobs.filter((job) => !results.baselineJobIds.includes(job.job_id));
  results.jobsAfterRetry = newSuccessJobs;
  console.log('NEW_JOBS_AFTER_RETRY', JSON.stringify(newSuccessJobs));
  assert(newSuccessJobs.some((job) => job.state === 'succeeded'), 'a succeeded preview job must be present after retry');
  for (const job of newSuccessJobs) {
    const detail = cli(['job', 'get', job.job_id], null);
    results.steps[`job_after_retry_${job.job_id}`] = detail;
    fs.writeFileSync(`target/t05fail-job-after-${job.job_id}.json`, JSON.stringify(detail, null, 2));
    if (job.state === 'succeeded') {
      const result = cli(['job', 'result', job.job_id], `job_result_${job.job_id}`);
      results.succeededJobResult = result.parsed;
    }
  }
  const project = cli(['project', 'get', PROJECT], 'project-final');
  results.finalProject = project.parsed?.content ?? null;
  assert(results.finalProject?.head_revision_id === results.headBefore, `head must remain ${results.headBefore}`);

  results.failureSnapshot = failureSnapshot;
  results.successSnapshot = successSnapshot;
  results.summary = {
    blockedInvocations: (blockedLog.match(/invocation=blocked/g) || []).length,
    failedPreviewJobs: newBlockedJobs.filter((job) => job.state === 'failed').length,
    retryButtonBefore: failureSnapshot.retryButton,
    approxFallbackBefore: failureSnapshot.previewStatus,
    delegateInvocationsAfter: (finalLog.match(/invocation=delegate/g) || []).length,
    succeededPreviewJobs: newSuccessJobs.filter((job) => job.state === 'succeeded').length,
    finalPreviewStatus: successSnapshot.previewStatus,
    finalPreviewSource: successSnapshot.previewSource,
    finalStageFrameSrc: successSnapshot.stageFrameSrc,
    head: results.finalProject.head_revision_id,
  };
  console.log('SUMMARY', JSON.stringify(results.summary, null, 2));
} catch (error) {
  results.errors.push(String(error?.stack ?? error));
  console.log('T05FAIL_ERROR', String(error?.message ?? error));
} finally {
  fs.writeFileSync('target/t05fail-results.json', JSON.stringify(results, null, 2));
  cdp.close();
  console.log(results.errors.length ? 'T05FAIL_FAILED' : 'T05FAIL_DONE');
  await wait(200);
  process.exit(results.errors.length ? 1 : 0);
}
