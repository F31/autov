import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";

const edge = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const outDir = path.resolve("target/ui-shots");
fs.mkdirSync(outDir, { recursive: true });
const axeSource = fs.readFileSync(path.resolve("target/axe.min.js"), "utf8");
const port = 9345;
const profile = path.resolve("target/ui-audit-profile");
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
const tab = async (shift = false) => {
  const modifiers = shift ? 8 : 0;
  for (const type of ["keyDown", "keyUp"]) {
    await send("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", modifiers, windowsVirtualKeyCode: 9, nativeVirtualKeyCode: 9 });
  }
  await sleep(12);
};

await send("Page.enable");
await send("Runtime.enable");
await send("Network.enable");
await send("Network.setCacheDisabled", { cacheDisabled: true });
await send("Accessibility.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
await send("Page.navigate", { url: "http://127.0.0.1:8788/target/ui-harness.html" });
for (let i = 0; i < 40; i++) {
  await sleep(250);
  const ready = await evaluate(`!!document.querySelector(".brand")`);
  if (ready) break;
}
await sleep(600);
await send("Runtime.evaluate", { expression: axeSource, returnByValue: true });
const axeVersion = await evaluate(`window.axe?.version ?? null`);

const setState = async ({ width = 1440, height = 900, page, view, theme = "dark", checks = false, select = null, toggleNarration = false }) => {
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  await sleep(120);
  const currentTheme = await evaluate(`document.getElementById('app')?.getAttribute('data-theme')`);
  if (currentTheme !== theme) {
    await evaluate(`document.querySelector('[data-focus-key="theme.toggle"]')?.click()`);
    await sleep(160);
  }
  await evaluate(`document.querySelector('.rail-item[data-icon="${page ?? "workbench"}"]')?.click()`);
  await sleep(160);
  if ((page ?? "workbench") === "workbench" && view) {
    await evaluate(`document.querySelector('[data-focus-key="view.${view}"]')?.click()`);
    await sleep(300);
  }
  if (checks) {
    await evaluate(`document.querySelector('[data-focus-key="tool.checks"]')?.click()`);
    await sleep(400);
  }
  if (select === "layer") {
    await evaluate(`document.querySelector('.preview-layer.text, .preview-layer.rect, .preview-layer.image')?.click()`);
    await sleep(350);
  }
  if (select === "clip") {
    await evaluate(`document.querySelector('button.track-clip[data-track-kind="audio"]')?.click()`);
    await sleep(350);
  }
  if (toggleNarration) {
    await evaluate(`document.querySelector('[data-focus-key="goal.narrationEnabled"]')?.click()`);
    await sleep(400);
  }
  await sleep(150);
};

const axeStates = [
  { name: "home-1440-dark", page: "home" },
  { name: "projects-1440-dark", page: "projects" },
  { name: "workbench-brief-1440-dark", view: "brief" },
  { name: "workbench-brief-dirty-1440-dark", view: "brief", toggleNarration: true },
  { name: "workbench-storyboard-1440-dark", view: "storyboard" },
  { name: "workbench-animation-1440-dark", view: "animation" },
  { name: "workbench-animation-selected-1440-dark", view: "animation", select: "layer" },
  { name: "workbench-timeline-1440-dark", view: "timeline" },
  { name: "workbench-timeline-selected-1440-dark", view: "timeline", select: "clip" },
  { name: "workbench-checks-1440-dark", view: "timeline", checks: true },
  { name: "workbench-brief-1440-light", view: "brief", theme: "light" },
  { name: "workbench-animation-1440-light", view: "animation", theme: "light" },
  { name: "workbench-brief-1280-dark", width: 1280, height: 820, view: "brief" },
  { name: "workbench-storyboard-1280-dark", width: 1280, height: 820, view: "storyboard" },
  { name: "workbench-animation-1280-dark", width: 1280, height: 820, view: "animation" },
  { name: "workbench-timeline-1280-dark", width: 1280, height: 820, view: "timeline" },
  { name: "workbench-brief-960-dark", width: 960, height: 640, view: "brief" },
  { name: "workbench-timeline-960-dark", width: 960, height: 640, view: "timeline" }
];

// open project so workbench renders real content
await evaluate(`document.querySelector('.rail-item[data-icon="home"]')?.click()`);
await sleep(300);
await evaluate(`document.querySelector('.project-card')?.click()`);
for (let i = 0; i < 40; i++) {
  await sleep(250);
  const opened = await evaluate(`!!document.querySelector(".projectcrumb") && document.querySelector(".projectcrumb").textContent.includes("HBM")`);
  if (opened) break;
}
await sleep(400);

const axeResults = [];
for (const state of axeStates) {
  await setState(state);
  const details = JSON.parse(await evaluate(`axe.run(document).then((result) => JSON.stringify({
    violations: result.violations.map((v) => ({
      id: v.id, impact: v.impact, help: v.help,
      nodes: v.nodes.map((n) => ({ target: n.target.join(" "), html: n.html.slice(0, 200), failureSummary: (n.failureSummary ?? "").slice(0, 300) }))
    })),
    incomplete: result.incomplete.map((v) => ({
      id: v.id, impact: v.impact, help: v.help,
      nodes: v.nodes.map((n) => ({ target: n.target.join(" "), html: n.html.slice(0, 160), failureSummary: (n.failureSummary ?? "").slice(0, 240) }))
    })),
    passes: result.passes.length,
    inapplicable: result.inapplicable.length
  }))`));
  axeResults.push({ state: state.name, ...details });
  console.log(`${state.name}: violations=${details.violations.length} incomplete=${details.incomplete.length} passes=${details.passes}`);
  if (state.checks) {
    await evaluate(`document.querySelector('.tool-drawer-head button')?.click()`);
    await sleep(200);
  }
  if (state.theme === "light") {
    await evaluate(`document.querySelector('[data-focus-key="theme.toggle"]')?.click()`);
    await sleep(160);
  }
}
fs.writeFileSync(path.join(outDir, "axe-report.json"), JSON.stringify({
  schema: "autov.ui.axe-report.v1",
  capturedAt: new Date().toISOString(),
  tool: "axe-core",
  version: axeVersion,
  surface: "target/ui-harness.html (static bridge fixture, headless Edge)",
  states: axeStates.map((s) => s.name),
  captures: axeResults
}, null, 2) + "\n");

// keyboard + AX sweep
const interactiveRoles = new Set([
  "button", "link", "textbox", "searchbox", "combobox", "checkbox", "radio",
  "slider", "spinbutton", "tab", "menuitem", "switch"
]);
async function axSummary() {
  const res = await send("Accessibility.getFullAXTree");
  const nodes = res.result?.nodes ?? [];
  const visible = nodes.filter((node) => !node.ignored);
  const interactive = visible.filter((node) => interactiveRoles.has(node.role?.value));
  const unnamed = interactive.filter((node) => !String(node.name?.value ?? "").trim());
  return {
    axNodes: visible.length,
    interactive: interactive.length,
    interactiveUnnamed: unnamed.length,
    unnamedRoles: [...new Set(unnamed.map((node) => node.role?.value))],
    landmarks: [...new Set(visible.map((node) => node.role?.value).filter((role) => ["banner", "main", "navigation", "contentinfo"].includes(role)))],
    headings: visible.filter((node) => node.role?.value === "heading").length,
    dialogs: visible.filter((node) => node.role?.value === "dialog").length
  };
}
async function focusSweep() {
  const count = await evaluate(`(() => {
    const candidates = [...document.querySelectorAll('a[href],button,input,select,textarea,summary,[tabindex]')];
    window.__phaseAFocusables = candidates.filter((element) => {
      if (element.disabled) return false;
      if (element.tabIndex < 0) return false;
      if (element.closest('[inert]')) return false;
      const style = getComputedStyle(element);
      if (style.display === 'none' || style.visibility === 'hidden') return false;
      return element.getClientRects().length > 0;
    });
    return window.__phaseAFocusables.length;
  })()`);
  const seen = new Set();
  const stops = [];
  let repeated = null;
  let bodyVisits = 0;
  for (let step = 0; step < count + 8; step += 1) {
    await tab();
    const info = JSON.parse(await evaluate(`(() => {
      const element = document.activeElement;
      const index = window.__phaseAFocusables.indexOf(element);
      const style = element ? getComputedStyle(element) : null;
      return JSON.stringify({
        index,
        tag: element?.tagName ?? null,
        focusKey: element?.getAttribute?.('data-focus-key') ?? null,
        ariaLabel: element?.getAttribute?.('aria-label') ?? null,
        className: typeof element?.className === 'string' ? element.className : null,
        focusVisible: element?.matches?.(':focus-visible') ?? false,
        outlineStyle: style?.outlineStyle ?? null,
        outlineWidth: style?.outlineWidth ?? null,
        boxShadow: style?.boxShadow ?? null
      });
    })()`));
    if (info.index < 0) {
      bodyVisits += 1;
      if (bodyVisits >= 2) break;
      continue;
    }
    bodyVisits = 0;
    if (seen.has(info.index)) { repeated = info.index; break; }
    seen.add(info.index);
    stops.push(info);
  }
  const outlineMissing = stops.filter((stop) => !stop.focusVisible || ((!stop.outlineStyle || stop.outlineStyle === "none" || stop.outlineWidth === "0px") && (!stop.boxShadow || stop.boxShadow === "none")))
    .map((stop) => stop.focusKey || stop.ariaLabel || `${stop.tag}.${stop.className}`);
  return {
    focusableCount: count,
    tabStops: stops.length,
    uniqueVisited: seen.size,
    unreached: count - seen.size,
    repeatedAt: repeated,
    bodyVisits,
    focusVisibleMissing: stops.filter((stop) => !stop.focusVisible).map((stop) => stop.focusKey || stop.ariaLabel || `${stop.tag}.${stop.className}`),
    outlineMissing,
    firstStops: stops.slice(0, 8).map((stop) => stop.focusKey || stop.ariaLabel || `${stop.tag}.${stop.className}`)
  };
}

const keyboardStates = [
  { name: "workbench-brief-1440-dark", view: "brief" },
  { name: "workbench-brief-dirty-1440-dark", view: "brief", toggleNarration: true },
  { name: "workbench-storyboard-1440-dark", view: "storyboard" },
  { name: "workbench-animation-1440-dark", view: "animation" },
  { name: "workbench-timeline-1440-dark", view: "timeline" },
  { name: "workbench-timeline-selected-1440-dark", view: "timeline", select: "clip" },
  { name: "workbench-brief-1440-light", view: "brief", theme: "light" },
  { name: "workbench-animation-1440-light", view: "animation", theme: "light" },
  { name: "workbench-brief-960-dark", width: 960, height: 640, view: "brief" }
];
const keyboardResults = [];
for (const state of keyboardStates) {
  await setState(state);
  await evaluate(`document.activeElement?.blur?.(); window.scrollTo(0, 0); null`);
  const ax = await axSummary();
  const keyboard = await focusSweep();
  keyboardResults.push({ state: state.name, ax, keyboard });
  console.log(`${state.name}: focusable=${keyboard.focusableCount} stops=${keyboard.tabStops} unreached=${keyboard.unreached} outlineMissing=${keyboard.outlineMissing.length} unnamed=${ax.interactiveUnnamed}`);
  if (state.theme === "light") {
    await evaluate(`document.querySelector('[data-focus-key="theme.toggle"]')?.click()`);
    await sleep(160);
  }
}
fs.writeFileSync(path.join(outDir, "keyboard-audit.json"), JSON.stringify({
  capturedAt: new Date().toISOString(),
  surface: "target/ui-harness.html (static bridge fixture, headless Edge)",
  cases: keyboardResults
}, null, 2) + "\n");
ws.close();
child.kill();
