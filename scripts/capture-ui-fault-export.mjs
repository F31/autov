#!/usr/bin/env node
/**
 * Capture an export-prepare failure without writing Host data.
 *
 * Tauri's invoke registers success/error callbacks in the extensible
 * `__TAURI_INTERNALS__.callbacks` Map. After opening the export drawer, this
 * script temporarily records callbacks registered by the next host_request and
 * calls the newly added error callback, so the real UI receives a rejected
 * Promise and renders its normal error feedback (no Host request is altered).
 *
 * Usage:
 *   node scripts/capture-ui-fault-export.mjs --port 9333 \
 *     --out reports/ui-baselines/2026-12-23-r4-desktop-fault-export
 */
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const option = (name, fallback = null) => {
  const index = args.indexOf(name);
  return index >= 0 && index + 1 < args.length ? args[index + 1] : fallback;
};
const port = Number(option("--port", "9333"));
const outDir = path.resolve(option("--out", "reports/ui-baselines/2026-12-23-r4-desktop-fault-export"));
fs.mkdirSync(outDir, { recursive: true });
const harnessPath = fileURLToPath(new URL("./capture-ui-baseline.mjs", import.meta.url));
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const targets = await fetch(`http://127.0.0.1:${port}/json`).then((response) => response.json());
const target = targets.find((item) => item.type === "page") ?? targets[0];
if (!target?.webSocketDebuggerUrl) throw new Error("no WebView2 page target found");

const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.onopen = resolve;
  socket.onerror = () => reject(new Error("WebView2 CDP connection failed"));
});
let nextId = 0;
const pending = new Map();
socket.onmessage = (event) => {
  const message = JSON.parse(event.data);
  if (!message.id || !pending.has(message.id)) return;
  const waiter = pending.get(message.id);
  pending.delete(message.id);
  if (message.error) waiter.reject(new Error(message.error.message));
  else waiter.resolve(message.result);
};
function call(method, params = {}) {
  return new Promise((resolve, reject) => {
    const id = ++nextId;
    pending.set(id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params }));
  });
}
async function evaluate(expression) {
  const result = await call("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.text);
  return result.result?.value;
}
async function waitFor(expression, label, timeoutMs = 10000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      if ((await call("Runtime.evaluate", { expression, returnByValue: true })).result?.value) return;
    } catch {}
    await sleep(160);
  }
  throw new Error(`timed out waiting for ${label}`);
}

await call("Page.enable");
const evidence = {
  schema: "autov.ui.export-failure-evidence.v1",
  capturedAt: new Date().toISOString(),
  method: "callbacks Map interception: reject the next export.prepare host_request via its registered error callback",
  recovered: false
};
try {
  await evaluate(`(() => {
    const structure = [...document.querySelectorAll('.left-pane-tab')].find((b) => b.textContent.trim() === '结构');
    if (structure && !structure.classList.contains('is-active')) structure.click();
    if (!document.querySelector('.view-tab[aria-pressed="true"]')) return null;
    return document.querySelector('.view-tab[aria-pressed="true"]').textContent;
  })()`);
  await evaluate(`document.querySelector('[data-focus-key="tool.export"]')?.click()`);
  await waitFor(`!!document.querySelector('.tool-drawer')`, "export drawer");
  evidence.openedDrawer = await evaluate(`document.querySelector('.tool-drawer')?.getAttribute('aria-label') ?? null`);
  const result = await evaluate(`(async () => {
    const internals = window.__TAURI_INTERNALS__;
    const callbacks = internals.callbacks;
    const originalSet = callbacks.set;
    const fault = { armed: true, added: 0, invokedError: false, error: null };
    callbacks.set = function (id, fn) {
      const result = originalSet.call(this, id, fn);
      if (fault.armed) {
        fault.added += 1;
        if (fault.added === 2) {
          fault.armed = false;
          try {
            fn(new Error('Autov UI fault baseline: export.prepare host_request rejected by callback interception'));
            fault.invokedError = true;
          } catch (error) {
            fault.error = String(error);
          }
        }
      }
      return result;
    };
    try {
      document.querySelector('[data-focus-key="export.prepare"]')?.click();
      await new Promise((resolve) => setTimeout(resolve, 250));
      return fault;
    } finally {
      callbacks.set = originalSet;
    }
  })()`);
  evidence.rejectedCallbacks = result.added;
  evidence.invokedError = result.invokedError;
  evidence.callbackError = result.error;
  await waitFor(`!!document.querySelector('.feedback-toast')`, "feedback toast after rejected export.prepare");
  await sleep(250);
  evidence.feedbackText = await evaluate(`document.querySelector('.feedback-toast')?.innerText ?? null`);
  evidence.toastRole = await evaluate(`document.querySelector('.feedback-toast')?.getAttribute('role') ?? null`);
  evidence.bodyExcerpt = await evaluate(`(document.body.innerText || "").slice(0, 700)`);
  console.log(JSON.stringify({ drawer: evidence.openedDrawer, rejectedCallbacks: evidence.rejectedCallbacks, feedback: evidence.feedbackText }));
  if (!evidence.feedbackText) throw new Error("no visible feedback after export failure");
  execFileSync(process.execPath, [
    harnessPath, "--port", String(port), "--preset", "desktop", "--states", "current", "--out", outDir
  ], { stdio: "inherit" });
} finally {
  await call("Page.reload", { ignoreCache: true });
  await waitFor(`!!document.querySelector('.rail-item') && !document.body?.innerText.includes("项目数据读取失败")`, "normal reload after export fault");
  const isWorkbench = await evaluate(`document.querySelector('.rail-item[aria-current="page"]')?.dataset.icon === "workbench"`);
  if (!isWorkbench) {
    await evaluate(`document.querySelector('.rail-item[data-icon="workbench"]')?.click()`);
    await waitFor(`document.querySelector('.rail-item[aria-current="page"]')?.dataset.icon === "workbench"`, "workbench after recovery");
  }
  if (!(await evaluate(`document.querySelectorAll('.view-tab')[3]?.getAttribute('aria-pressed') === "true"`))) {
    await evaluate(`document.querySelectorAll('.view-tab')[3]?.click()`);
    await waitFor(`document.querySelectorAll('.view-tab')[3]?.getAttribute('aria-pressed') === "true"`, "timeline after recovery");
  }
  await evaluate(`(() => {
    const structure = [...document.querySelectorAll('.left-pane-tab')].find((b) => b.textContent.trim() === '结构');
    if (structure && !structure.classList.contains('is-active')) structure.click();
  })()`);
  await sleep(250);
  evidence.recovered = true;
  evidence.recoveryState = await evaluate(`JSON.stringify({
    page: document.querySelector('.rail-item[aria-current="page"]')?.textContent ?? null,
    view: document.querySelector('.view-tab[aria-pressed="true"]')?.textContent ?? null,
    leftTab: document.querySelector('.left-pane-tab.is-active')?.textContent ?? null,
    theme: document.getElementById('app')?.getAttribute('data-theme') ?? null,
    expert: document.getElementById('app')?.getAttribute('data-expert') === 'true',
    innerWidth, innerHeight
  })`);
  fs.writeFileSync(path.join(outDir, "fault-evidence.json"), JSON.stringify(evidence, null, 2) + "\n");
  console.log(`recovered=${evidence.recovered} ${evidence.recoveryState}`);
  socket.close();
}
