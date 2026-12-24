import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";

const edge = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const outDir = path.resolve("reports/evidence/ui-gap-2026-12-24/phase-d");
fs.mkdirSync(outDir, { recursive: true });
const port = 9344;
const profile = path.resolve("target/ui-harness-phase-d-profile");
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
await evaluate(`document.querySelector('.rail-item[data-icon="home"]')?.click()`);
await sleep(300);
await evaluate(`document.querySelector('.project-card')?.click()`);
for (let i = 0; i < 40; i++) {
  await sleep(250);
  const opened = await evaluate(`!!document.querySelector(".projectcrumb") && document.querySelector(".projectcrumb").textContent.includes("HBM")`);
  if (opened) break;
}
await sleep(700);

const report = {};

async function click(selector) {
  return evaluate(`(() => { const node = document.querySelector(${JSON.stringify(selector)}); if (node) node.click(); return !!node; })()`);
}

async function setTheme(theme) {
  const current = await evaluate(`document.getElementById('app')?.getAttribute('data-theme')`);
  if (current !== theme) {
    await click('[data-focus-key="theme.toggle"]');
    await sleep(300);
  }
}

async function openOverlay(overlay) {
  if (overlay === "checks") await click('[data-focus-key="tool.checks"]');
  if (overlay === "candidate") await click('[data-focus-key="tool.candidate"]');
  if (overlay === "assistant") await click('[data-focus-key="assistant.open"]');
  if (overlay === "menu") await click('[data-focus-key="project.menu"]');
  await sleep(450);
}

async function closeOverlay(overlay) {
  if (overlay === "checks" || overlay === "candidate") await click(".tool-drawer-head button");
  if (overlay === "assistant") await click(".assistant-close");
  if (overlay === "menu") await click(".menu-close");
  await sleep(250);
}

async function snap(name, width, height, opts = {}) {
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  await sleep(150);
  await setTheme(opts.theme ?? "dark");
  const page = opts.page ?? "workbench";
  await click(`.rail-item[data-icon="${page}"]`);
  await sleep(500);
  if (opts.view) {
    await click(`[data-focus-key="view.${opts.view}"]`);
    await sleep(400);
  }
  if (opts.viewMode) {
    await click(`[data-focus-key="projects.viewMode.${opts.viewMode}"]`);
    await sleep(350);
  }
  if (opts.overlay) {
    await openOverlay(opts.overlay);
  }
  if (opts.scrollBottom) {
    await evaluate(`(() => { const node = document.querySelector('.page-content'); if (node) node.scrollTop = node.scrollHeight; return !!node; })()`);
    await sleep(250);
  }
  const metrics = await evaluate(`JSON.stringify((() => {
    const app = document.getElementById("app");
    const rect = (s) => { const n = document.querySelector(s); if (!n) return null; const r = n.getBoundingClientRect(); return { w: Math.round(r.width), h: Math.round(r.height), x: Math.round(r.x), y: Math.round(r.y) }; };
    const content = document.querySelector(".page-content") ?? document.querySelector(".editorbody") ?? document.body;
    const inner = typeof content.innerText === "string" ? content.innerText : "";
    const idPattern = /\\b(?:scene|layer|track|clip|job|plan|asset|acceptance|revision|artifact)-[A-Za-z0-9]/g;
    const rawIds = [...new Set(inner.match(idPattern) ?? [])].slice(0, 12);
    const overflowNodes = [...document.querySelectorAll(".page-content *, .page-head *, .project-card *, .asset-card *, .delivery-row *, .job-row *, .tool-drawer *, .assistant-drawer *, .menu-panel *")]
      .filter((n) => n.scrollWidth > n.clientWidth + 1 && getComputedStyle(n).overflow === "visible")
      .slice(0, 8).map((n) => (typeof n.className === "string" ? n.className : n.tagName));
    return {
      theme: app?.getAttribute("data-theme"),
      page: document.querySelector('.rail-item[aria-current="page"]')?.textContent ?? null,
      heading: document.querySelector(".page-content h1, .home-hero h1")?.textContent ?? null,
      projectbar: rect(".projectbar"),
      pageHead: rect(".page-head"),
      stats: rect(".page-summary, .jobs-stats"),
      toolbar: rect(".page-toolbar"),
      drawer: rect(".tool-drawer, .assistant-drawer, .menu-panel"),
      docOverflowX: document.documentElement.scrollWidth > innerWidth,
      docScrollW: document.documentElement.scrollWidth,
      innerW: innerWidth,
      rawIds,
      overflowNodes
    };
  })())`);
  report[name] = JSON.parse(metrics);
  const shot = await send("Page.captureScreenshot", { format: "png" });
  fs.writeFileSync(path.join(outDir, `${name}.png`), Buffer.from(shot.result.data, "base64"));
  if (opts.overlay) await closeOverlay(opts.overlay);
  if ((opts.theme ?? "dark") === "light") await setTheme("dark");
}

await snap("home-1440x900", 1440, 900, { page: "home" });
await snap("home-light-1440x900", 1440, 900, { page: "home", theme: "light" });
await snap("projects-1440x900", 1440, 900, { page: "projects" });
await snap("projects-list-1440x900", 1440, 900, { page: "projects", viewMode: "list" });
await snap("projects-light-1440x900", 1440, 900, { page: "projects", viewMode: "grid", theme: "light" });
await snap("jobs-1440x900", 1440, 900, { page: "jobs" });
await snap("jobs-light-1440x900", 1440, 900, { page: "jobs", theme: "light" });
await snap("jobs-1280x820", 1280, 820, { page: "jobs" });
await snap("jobs-960x640", 960, 640, { page: "jobs" });
await snap("materials-1440x900", 1440, 900, { page: "materials" });
await snap("materials-light-1440x900", 1440, 900, { page: "materials", theme: "light" });
await snap("materials-960x640", 960, 640, { page: "materials" });
await snap("delivery-1440x900", 1440, 900, { page: "delivery" });
await snap("delivery-light-1440x900", 1440, 900, { page: "delivery", theme: "light" });
await snap("settings-1440x900", 1440, 900, { page: "settings" });
await snap("settings-light-1440x900", 1440, 900, { page: "settings", theme: "light" });
await snap("brief-light-1440x900", 1440, 900, { view: "brief", theme: "light" });
await snap("storyboard-light-1440x900", 1440, 900, { view: "storyboard", theme: "light" });
await snap("animation-light-1440x900", 1440, 900, { view: "animation", theme: "light" });
await snap("timeline-light-1440x900", 1440, 900, { view: "timeline", theme: "light" });
await snap("overlay-checks-1440x900", 1440, 900, { view: "timeline", overlay: "checks" });
await snap("overlay-checks-light-1440x900", 1440, 900, { view: "timeline", overlay: "checks", theme: "light" });
await snap("overlay-candidate-1440x900", 1440, 900, { view: "storyboard", overlay: "candidate" });
await snap("overlay-assistant-1440x900", 1440, 900, { view: "storyboard", overlay: "assistant" });
await snap("overlay-assistant-light-1440x900", 1440, 900, { view: "storyboard", overlay: "assistant", theme: "light" });
await snap("overlay-project-menu-1440x900", 1440, 900, { view: "storyboard", overlay: "menu" });
await snap("overlay-project-menu-light-1440x900", 1440, 900, { view: "storyboard", overlay: "menu", theme: "light" });
fs.writeFileSync(path.join(outDir, "report.json"), JSON.stringify(report, null, 2) + "\n");
console.log(JSON.stringify(Object.fromEntries(Object.entries(report).map(([k, v]) => [k, { heading: v.heading, overflowX: v.docOverflowX, rawIds: v.rawIds, overflowNodes: v.overflowNodes }])), null, 2));
ws.close();
child.kill();
