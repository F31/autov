import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";

const edge = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const outDir = path.resolve("reports/evidence/ui-gap-2026-12-24/phase-d");
const port = 9346;
const profile = path.resolve("target/ui-acceptance-phase-d-profile");
const child = spawn(edge, [
  "--headless=new", "--disable-gpu", "--hide-scrollbars",
  `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
  "--window-size=1440,900", "--force-device-scale-factor=1",
  "about:blank"
], { stdio: "ignore" });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let target;
for (let i = 0; i < 60; i++) {
  await sleep(400);
  try {
    const list = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json());
    target = list.find((t) => t.type === "page");
    if (target) break;
  } catch {}
}
if (!target) { child.kill(); throw new Error("no page target"); }
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map();
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id); }
};
const send = (method, params = {}) => new Promise((resolve) => {
  const mid = ++id; pending.set(mid, resolve); ws.send(JSON.stringify({ id: mid, method, params }));
});
const evaluate = async (expression) => {
  const res = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (res.result?.exceptionDetails) throw new Error(res.result.exceptionDetails.text + " " + JSON.stringify(res.result.exceptionDetails.exception?.description ?? ""));
  return res.result?.result?.value;
};
const click = (selector) => evaluate(`(() => { const node = document.querySelector(${JSON.stringify(selector)}); if (node) node.click(); return !!node; })()`);

await send("Page.enable");
await send("Runtime.enable");
await send("Network.enable");
await send("Network.setCacheDisabled", { cacheDisabled: true });
await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
await send("Page.navigate", { url: "http://127.0.0.1:8788/target/ui-harness-phase-c.html" });
for (let i = 0; i < 40; i++) {
  await sleep(250);
  const ready = await evaluate(`!!document.querySelector(".brand") && !document.querySelector(".empty-pane")`);
  if (ready) break;
}
await sleep(700);
await click('.rail-item[data-icon="home"]');
await sleep(300);
await click(".project-card");
for (let i = 0; i < 40; i++) {
  await sleep(250);
  const opened = await evaluate(`!!document.querySelector(".projectcrumb") && document.querySelector(".projectcrumb").textContent.includes("HBM")`);
  if (opened) break;
}
await sleep(600);

const overlayCloseSelector = {
  checks: ".tool-drawer-head button",
  candidate: ".tool-drawer-head button",
  assistant: ".assistant-close",
  menu: ".menu-close"
};

const setState = async ({ page = "workbench", view = null, viewMode = null, theme = "dark", overlay = null }) => {
  await sleep(120);
  const currentTheme = await evaluate(`document.getElementById('app')?.getAttribute('data-theme')`);
  if (currentTheme !== theme) {
    await click('[data-focus-key="theme.toggle"]');
    await sleep(220);
  }
  await click(`.rail-item[data-icon="${page}"]`);
  await sleep(420);
  if (page === "workbench" && view) {
    await click(`[data-focus-key="view.${view}"]`);
    await sleep(320);
  }
  if (viewMode) {
    await click(`[data-focus-key="projects.viewMode.${viewMode}"]`);
    await sleep(320);
  }
  if (overlay === "checks") await click('[data-focus-key="tool.checks"]');
  if (overlay === "candidate") await click('[data-focus-key="tool.candidate"]');
  if (overlay === "assistant") await click('[data-focus-key="assistant.open"]');
  if (overlay === "menu") await click('[data-focus-key="project.menu"]');
  if (overlay) await sleep(420);
  await sleep(160);
};

const states = [
  { name: "home-dark", page: "home" },
  { name: "projects-grid-dark", page: "projects", viewMode: "grid" },
  { name: "projects-list-dark", page: "projects", viewMode: "list" },
  { name: "jobs-dark", page: "jobs" },
  { name: "materials-dark", page: "materials" },
  { name: "delivery-dark", page: "delivery" },
  { name: "settings-dark", page: "settings" },
  { name: "brief-dark", view: "brief" },
  { name: "storyboard-dark", view: "storyboard" },
  { name: "animation-dark", view: "animation" },
  { name: "timeline-dark", view: "timeline" },
  { name: "checks-dark", view: "timeline", overlay: "checks" },
  { name: "candidate-dark", view: "storyboard", overlay: "candidate" },
  { name: "assistant-dark", view: "storyboard", overlay: "assistant" },
  { name: "menu-dark", view: "storyboard", overlay: "menu" }
];

const results = [];
for (const state of states) {
  await setState(state);
  const measured = JSON.parse(await evaluate(`(() => {
    const scoped = ${state.overlay ? "document.querySelector('.tool-drawer, .assistant-drawer, .menu-panel')" : "document"};
    if (!scoped) return JSON.stringify({ scope: null });
    const visible = (element) => {
      const style = getComputedStyle(element);
      if (style.display === 'none' || style.visibility === 'hidden') return false;
      return element.getClientRects().length > 0;
    };
    const nameOf = (element) => (element.getAttribute('aria-label') || element.textContent || '').trim().replace(/\\s+/g, ' ').slice(0, 60);
    const primaries = [...scoped.querySelectorAll('.primary')].filter(visible).map((element) => ({
      tag: element.tagName,
      text: nameOf(element),
      focusKey: element.getAttribute('data-focus-key')
    }));
    const iconButtons = [...scoped.querySelectorAll('button')].filter((element) => visible(element) && !(element.textContent || '').trim()).map((element) => ({
      name: nameOf(element),
      focusKey: element.getAttribute('data-focus-key')
    }));
    const unnamedIconButtons = iconButtons.filter((entry) => !entry.name);
    const statePanels = [...scoped.querySelectorAll('.state-panel, .empty-state, .empty-pane')].filter(visible).map((element) => nameOf(element));
    const techDetails = [...scoped.querySelectorAll('details.checks-tech')].filter(visible).length;
    return JSON.stringify({
      scope: ${state.overlay ? "scoped.className" : "'page'"},
      primaryCount: primaries.length,
      primaries,
      iconButtonCount: iconButtons.length,
      unnamedIconButtons,
      statePanels,
      techDetails
    });
  })()`));
  results.push({ state: state.name, ...measured });
  console.log(`# ${state.name}: primary=${measured.primaryCount} [${(measured.primaries || []).map((p) => p.text).join(" | ")}] icons=${measured.iconButtonCount} unnamed=${(measured.unnamedIconButtons || []).length}`);
  if (state.overlay) { await click(overlayCloseSelector[state.overlay]); await sleep(240); }
  if (state.theme === "light") { await click('[data-focus-key="theme.toggle"]'); await sleep(200); }
}

fs.writeFileSync(path.join(outDir, "acceptance-primary-audit.json"), JSON.stringify({
  schema: "autov.ui.acceptance-primary-audit.v1",
  capturedAt: new Date().toISOString(),
  surface: "target/ui-harness-phase-c.html (static bridge fixture, headless Edge)",
  note: "overlay states scope the count to the overlay root; page states scope to document",
  results
}, null, 2) + "\n");
child.kill();
console.log("wrote acceptance-primary-audit.json");
