import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";

const edge = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const outDir = path.resolve("target/ui-shots");
fs.mkdirSync(outDir, { recursive: true });
const port = 9344;
const profile = path.resolve("target/ui-harness-profile");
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
await send("Page.navigate", { url: "http://127.0.0.1:8788/target/ui-harness.html" });
for (let i = 0; i < 40; i++) {
  await sleep(250);
  const ready = await evaluate(`!!document.querySelector(".brand") && !document.querySelector(".empty-pane")`);
  if (ready) break;
}
await sleep(600);
await evaluate(`document.querySelector('.rail-item[data-icon="home"]')?.click()`);
await sleep(300);
await evaluate(`document.querySelector('.project-card')?.click()`);
for (let i = 0; i < 40; i++) {
  await sleep(250);
  const opened = await evaluate(`!!document.querySelector(".projectcrumb") && document.querySelector(".projectcrumb").textContent.includes("HBM")`);
  if (opened) break;
}
await sleep(600);

const report = {};
async function snap(name, width, height, view, opts = {}) {
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  await evaluate(`document.querySelector('.rail-item[data-icon="${opts.page ?? "workbench"}"]')?.click()`);
  await sleep(200);
  if (opts.page && opts.page !== "workbench") {
    /* on a non-workbench page: nothing else to switch */
  } else if (view) {
    const label = { brief: "创作方案", storyboard: "脚本分镜", animation: "动画编辑", timeline: "时间轴" }[view];
    await evaluate(`(() => { const b = [...document.querySelectorAll(".view-tab")].find((n) => n.textContent === ${JSON.stringify(label)}); if (b) b.click(); return !!b; })()`);
    await sleep(500);
  }
  if (opts.theme === "light") {
    await evaluate(`document.querySelector('.theme-toggle')?.click()`);
    await sleep(300);
  }
  if (opts.checks) {
    await evaluate(`document.querySelector('[data-focus-key="tool.checks"]')?.click()`);
    await sleep(500);
  }
  if (opts.selectLayer) {
    await evaluate(`document.querySelector('.preview-layer.text, .preview-layer.rect, .preview-layer.image')?.click()`);
    await sleep(400);
  }
  if (opts.selectClip) {
    await evaluate(`document.querySelector('button.track-clip[data-track-kind="audio"]')?.click()`);
    await sleep(400);
  }
  if (opts.scrollBrief) {
    await evaluate(`(() => { const n = document.querySelector('.brief-scroll'); if (n) n.scrollTop = 9999; return !!n; })()`);
    await sleep(300);
  }
  if (opts.toggleNarration) {
    await evaluate(`document.querySelector('[data-focus-key="goal.narrationEnabled"]')?.click()`);
    await sleep(450);
  }
  const metrics = await evaluate(`JSON.stringify((() => {
    const app = document.getElementById("app");
    const rect = (s) => { const n = document.querySelector(s); if (!n) return null; const r = n.getBoundingClientRect(); return { w: Math.round(r.width), h: Math.round(r.height), x: Math.round(r.x), y: Math.round(r.y) }; };
    const bar = document.querySelector(".projectbar");
    const barChildren = bar ? [...bar.children].map((n) => ({ cls: n.className, w: Math.round(n.getBoundingClientRect().width), right: Math.round(n.getBoundingClientRect().right), visible: n.getBoundingClientRect().width > 0 })) : [];
    const overflowNodes = [...document.querySelectorAll(".projectbar *, .brand *, .rail *")].filter((n) => n.scrollWidth > n.clientWidth + 1 && getComputedStyle(n).overflow === "visible").slice(0, 6).map((n) => n.className || n.tagName);
    return {
      theme: app?.getAttribute("data-theme"), page: document.querySelector('.rail-item[aria-current="page"]')?.textContent,
      view: document.querySelector('.view-tab[aria-pressed="true"]')?.textContent,
      projectbar: rect(".projectbar"), barChildren, overflowNodes,
      brand: rect(".brand"), rail: rect(".rail"), statusbar: rect(".statusbar"),
      docOverflowX: document.documentElement.scrollWidth > innerWidth,
      docScrollW: document.documentElement.scrollWidth, innerW: innerWidth,
      projectText: document.querySelector(".projectcrumb")?.textContent
    };
  })())`);
  report[name] = JSON.parse(metrics);
  const shot = await send("Page.captureScreenshot", { format: opts.format ?? "png" });
  fs.writeFileSync(path.join(outDir, `${name}.png`), Buffer.from(shot.result.data, "base64"));
  if (opts.theme === "light") {
    await evaluate(`document.querySelector('.theme-toggle')?.click()`);
    await sleep(200);
  }
  if (opts.checks) {
    await evaluate(`document.querySelector('.tool-drawer-head button')?.click()`);
    await sleep(200);
  }
}

await snap("home-1440x900", 1440, 900, null, { page: "home" });
await snap("projects-1440x900", 1440, 900, null, { page: "projects" });
await snap("workbench-brief-1440x900", 1440, 900, "brief");
await snap("workbench-brief-lower-1440x900", 1440, 900, "brief", { scrollBrief: true });
await snap("workbench-storyboard-1440x900", 1440, 900, "storyboard");
await snap("workbench-animation-1440x900", 1440, 900, "animation");
await snap("workbench-timeline-1440x900", 1440, 900, "timeline");
await snap("workbench-checks-1440x900", 1440, 900, "timeline", { checks: true });
await snap("workbench-brief-light-1440x900", 1440, 900, "brief", { theme: "light" });
await snap("workbench-brief-1280x820", 1280, 820, "brief");
await snap("workbench-storyboard-1280x820", 1280, 820, "storyboard");
await snap("workbench-animation-1280x820", 1280, 820, "animation");
await snap("workbench-timeline-1280x820", 1280, 820, "timeline");
await snap("workbench-animation-selected-1440x900", 1440, 900, "animation", { selectLayer: true });
await snap("workbench-timeline-selected-1440x900", 1440, 900, "timeline", { selectClip: true });
await snap("workbench-brief-960x640", 960, 640, "brief");
await snap("workbench-timeline-960x640", 960, 640, "timeline");
await snap("workbench-brief-dirty-1440x900", 1440, 900, "brief", { toggleNarration: true });
fs.writeFileSync(path.join(outDir, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(Object.fromEntries(Object.entries(report).map(([k, v]) => [k, { bar: v.projectbar, brand: v.brand, rail: v.rail, overflowX: v.docOverflowX, innerW: v.innerW, scrollW: v.docScrollW, barChildren: v.barChildren, overflowNodes: v.overflowNodes }])), null, 2));
ws.close();
child.kill();
