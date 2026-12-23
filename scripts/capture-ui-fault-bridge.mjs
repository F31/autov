#!/usr/bin/env node
/**
 * Deterministic UI failure snapshot without touching Host state or killing the
 * sidecar: use the app's browser-dev injection branch to install a
 * document-start host bridge whose calls reject, reload the page, capture the
 * real load-failed state, then remove the injection/reload and restore.
 *
 * Start desktop with:
 *   WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333
 *
 * Usage:
 *   node scripts/capture-ui-fault-bridge.mjs --port 9333 \
 *     --out reports/ui-baselines/2026-12-23-r4-desktop-faults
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
const outDir = path.resolve(option("--out", "reports/ui-baselines/2026-12-23-r4-desktop-faults"));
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
async function waitFor(expression, label, timeoutMs = 15000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const result = await call("Runtime.evaluate", { expression, returnByValue: true });
      if (result.result?.value) return;
    } catch {
      // Reload replaces the execution context; keep polling until it is back.
    }
    await sleep(180);
  }
  throw new Error(`timed out waiting for ${label}`);
}
const injectedSource = `(() => {
  const reject = async () => {
    throw new Error("Autov UI fault baseline: injected host bridge is unavailable");
  };
  window.__AUTOV_ACTOR__ = "local-user";
  window.__AUTOV_HOST__ = new Proxy({ workspaceId: "autov-ui-fault-baseline" }, {
    get(target, property) {
      if (property in target) return target[property];
      if (property === "then") return undefined;
      return reject;
    }
  });
  window.__AUTOV_FAULT_BRIDGE_INSTALLED__ = true;
})();`;

await call("Page.enable");
let identifier = null;
const evidence = {
  schema: "autov.ui.fault-injection-evidence.v1",
  capturedAt: new Date().toISOString(),
  method: "Page.addScriptToEvaluateOnNewDocument injects window.__AUTOV_HOST__ Proxy whose bridge methods reject (browser-dev bridge branch; no Host IPC used)",
  screenshots: "captured by capture-ui-baseline.mjs --states current --preset desktop",
  recovered: false,
  recoveryState: null
};
try {
  const added = await call("Page.addScriptToEvaluateOnNewDocument", { source: injectedSource });
  identifier = added.identifier;
  await call("Page.reload", { ignoreCache: true });
  await waitFor(`document.body?.innerText.includes("项目数据读取失败")`, "host_request load-failed state");
  evidence.installed = await evaluate(`window.__AUTOV_FAULT_BRIDGE_INSTALLED__ === true`);
  evidence.errorText = await evaluate(`document.querySelector(".empty-pane p")?.textContent ?? null`);
  evidence.hasRetry = await evaluate(`[...document.querySelectorAll("button")].some((button) => button.textContent.trim() === "重试")`);
  evidence.bodyExcerpt = await evaluate(`(document.body.innerText || "").slice(0, 700)`);
  console.log(JSON.stringify({ injected: evidence.installed, errorText: evidence.errorText, hasRetry: evidence.hasRetry }));
  if (!evidence.installed || !evidence.errorText || !evidence.hasRetry) {
    throw new Error("failed to reach the expected injectable load-failed UI");
  }
  execFileSync(process.execPath, [
    harnessPath, "--port", String(port), "--preset", "desktop", "--states", "current", "--out", outDir
  ], { stdio: "inherit" });
} finally {
  if (identifier !== null) {
    try { await call("Page.removeScriptToEvaluateOnNewDocument", { identifier }); } catch {}
  }
  await call("Page.reload", { ignoreCache: true });
  await waitFor(`!document.body?.innerText.includes("项目数据读取失败") && !!document.querySelector(".rail-item")`, "normal reload after fault");
  const isWorkbench = await evaluate(`document.querySelector('.rail-item[aria-current="page"]')?.dataset.icon === "workbench"`);
  if (!isWorkbench) {
    await evaluate(`document.querySelector('.rail-item[data-icon="workbench"]')?.click()`);
    await waitFor(`document.querySelector('.rail-item[aria-current="page"]')?.dataset.icon === "workbench"`, "workbench after recovery");
  }
  if (!(await evaluate(`document.querySelectorAll(".view-tab")[3]?.getAttribute("aria-pressed") === "true"`))) {
    await evaluate(`document.querySelectorAll(".view-tab")[3]?.click()`);
    await waitFor(`document.querySelectorAll(".view-tab")[3]?.getAttribute("aria-pressed") === "true"`, "timeline after recovery");
  }
  await sleep(400);
  evidence.recovered = true;
  evidence.recoveryState = await evaluate(`JSON.stringify({
    page: document.querySelector('.rail-item[aria-current="page"]')?.textContent ?? null,
    view: document.querySelector('.view-tab[aria-pressed="true"]')?.textContent ?? null,
    theme: document.getElementById('app')?.getAttribute('data-theme') ?? null,
    expert: document.getElementById('app')?.getAttribute('data-expert') === 'true',
    innerWidth, innerHeight
  })`);
  fs.writeFileSync(path.join(outDir, "fault-evidence.json"), JSON.stringify(evidence, null, 2) + "\n");
  console.log(`recovered=${evidence.recovered} ${evidence.recoveryState}`);
  socket.close();
}
