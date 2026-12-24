import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";

const edge = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const outDir = path.resolve("reports/evidence/ui-gap-2026-12-24/phase-d");
fs.mkdirSync(outDir, { recursive: true });
const axeSource = fs.readFileSync(path.resolve("target/axe.min.js"), "utf8");
const port = 9345;
const profile = path.resolve("target/ui-audit-phase-d-profile");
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
const pressKey = async (key, code, vk, modifiers = 0) => {
  for (const type of ["keyDown", "keyUp"]) {
    await send("Input.dispatchKeyEvent", { type, key, code, modifiers, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk });
  }
  await sleep(45);
};

await send("Page.enable");
await send("Runtime.enable");
await send("Network.enable");
await send("Network.setCacheDisabled", { cacheDisabled: true });
await send("Accessibility.enable");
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
await send("Runtime.evaluate", { expression: axeSource, returnByValue: true });
const axeVersion = await evaluate(`window.axe?.version ?? null`);

const overlayCloseSelector = {
  checks: ".tool-drawer-head button",
  candidate: ".tool-drawer-head button",
  assistant: ".assistant-close",
  menu: ".menu-close"
};

const setState = async ({ width = 1440, height = 900, page = "workbench", view = null, viewMode = null, theme = "dark", overlay = null }) => {
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  await sleep(160);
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

const closeOverlay = async (overlay) => {
  await click(overlayCloseSelector[overlay]);
  await sleep(240);
};

// ---------------------------------------------------------------- axe sweep
const axeStates = [
  { name: "home-1440-dark", page: "home" },
  { name: "home-1440-light", page: "home", theme: "light" },
  { name: "projects-1440-dark", page: "projects", viewMode: "grid" },
  { name: "projects-1440-light", page: "projects", viewMode: "grid", theme: "light" },
  { name: "projects-list-1440-dark", page: "projects", viewMode: "list" },
  { name: "jobs-1440-dark", page: "jobs" },
  { name: "jobs-1440-light", page: "jobs", theme: "light" },
  { name: "jobs-1280-dark", width: 1280, height: 820, page: "jobs" },
  { name: "jobs-960-dark", width: 960, height: 640, page: "jobs" },
  { name: "materials-1440-dark", page: "materials" },
  { name: "materials-1440-light", page: "materials", theme: "light" },
  { name: "materials-960-dark", width: 960, height: 640, page: "materials" },
  { name: "delivery-1440-dark", page: "delivery" },
  { name: "delivery-1440-light", page: "delivery", theme: "light" },
  { name: "settings-1440-dark", page: "settings" },
  { name: "settings-1440-light", page: "settings", theme: "light" },
  { name: "workbench-brief-1440-dark", view: "brief" },
  { name: "workbench-brief-1440-light", view: "brief", theme: "light" },
  { name: "workbench-storyboard-1440-dark", view: "storyboard" },
  { name: "workbench-animation-1440-dark", view: "animation" },
  { name: "workbench-timeline-1440-dark", view: "timeline" },
  { name: "workbench-timeline-1440-light", view: "timeline", theme: "light" },
  { name: "workbench-checks-1440-dark", view: "timeline", overlay: "checks" },
  { name: "workbench-checks-1440-light", view: "timeline", overlay: "checks", theme: "light" },
  { name: "workbench-candidate-1440-dark", view: "storyboard", overlay: "candidate" },
  { name: "workbench-assistant-1440-dark", view: "storyboard", overlay: "assistant" },
  { name: "workbench-assistant-1440-light", view: "storyboard", overlay: "assistant", theme: "light" },
  { name: "workbench-menu-1440-dark", view: "storyboard", overlay: "menu" },
  { name: "workbench-menu-1440-light", view: "storyboard", overlay: "menu", theme: "light" }
];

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
  console.log(`axe ${state.name}: violations=${details.violations.length} incomplete=${details.incomplete.length} passes=${details.passes}`);
  if (state.overlay) await closeOverlay(state.overlay);
  if (state.theme === "light") {
    await click('[data-focus-key="theme.toggle"]');
    await sleep(200);
  }
}
fs.writeFileSync(path.join(outDir, "axe-report.json"), JSON.stringify({
  schema: "autov.ui.axe-report.v1",
  capturedAt: new Date().toISOString(),
  tool: "axe-core",
  version: axeVersion,
  surface: "target/ui-harness-phase-c.html (static bridge fixture, headless Edge)",
  states: axeStates.map((s) => s.name),
  captures: axeResults
}, null, 2) + "\n");

// ------------------------------------------------- keyboard (non-overlay)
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
const tab = async (shift = false) => {
  const modifiers = shift ? 8 : 0;
  for (const type of ["keyDown", "keyUp"]) {
    await send("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", modifiers, windowsVirtualKeyCode: 9, nativeVirtualKeyCode: 9 });
  }
  await sleep(14);
};
async function focusSweep() {
  const count = await evaluate(`(() => {
    const candidates = [...document.querySelectorAll('a[href],button,input,select,textarea,summary,[tabindex]')];
    window.__phaseDFocusables = candidates.filter((element) => {
      if (element.disabled) return false;
      if (element.tabIndex < 0) return false;
      if (element.closest('[inert]')) return false;
      const closedDetails = element.closest('details:not([open])');
      if (closedDetails && !element.closest('summary')) return false;
      const style = getComputedStyle(element);
      if (style.display === 'none' || style.visibility === 'hidden') return false;
      return element.getClientRects().length > 0;
    });
    return window.__phaseDFocusables.length;
  })()`);
  const seen = new Set();
  const stops = [];
  let repeated = null;
  let bodyVisits = 0;
  for (let step = 0; step < count + 8; step += 1) {
    await tab();
    const info = JSON.parse(await evaluate(`(() => {
      const element = document.activeElement;
      const index = window.__phaseDFocusables.indexOf(element);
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
  { name: "home-1440-dark", page: "home" },
  { name: "projects-1440-dark", page: "projects", viewMode: "grid" },
  { name: "projects-list-1440-dark", page: "projects", viewMode: "list" },
  { name: "jobs-1440-dark", page: "jobs" },
  { name: "jobs-960-dark", width: 960, height: 640, page: "jobs" },
  { name: "materials-1440-dark", page: "materials" },
  { name: "delivery-1440-dark", page: "delivery" },
  { name: "settings-1440-dark", page: "settings" },
  { name: "workbench-brief-1440-dark", view: "brief" },
  { name: "workbench-storyboard-1440-dark", view: "storyboard" },
  { name: "workbench-animation-1440-dark", view: "animation" },
  { name: "workbench-timeline-1440-dark", view: "timeline" }
];
const keyboardResults = [];
for (const state of keyboardStates) {
  await setState(state);
  await evaluate(`document.activeElement?.blur?.(); window.scrollTo(0, 0); null`);
  const ax = await axSummary();
  const keyboard = await focusSweep();
  keyboardResults.push({ state: state.name, ax, keyboard });
  console.log(`keys ${state.name}: focusable=${keyboard.focusableCount} stops=${keyboard.tabStops} unreached=${keyboard.unreached} outlineMissing=${keyboard.outlineMissing.length} unnamed=${ax.interactiveUnnamed}`);
}

// ------------------------------------------------- overlay focus behaviour
const overlaySpecs = [
  { overlay: "checks", name: "checks", view: "timeline", container: ".tool-drawer", expectedInitial: "tool.close", trigger: "tool.checks", trapped: true, closeSelector: ".tool-drawer-head button" },
  { overlay: "candidate", name: "candidate", view: "storyboard", container: ".tool-drawer", expectedInitial: "tool.close", trigger: "tool.candidate", trapped: true, closeSelector: ".tool-drawer-head button" },
  { overlay: "assistant", name: "assistant", view: "storyboard", container: ".assistant-drawer", expectedInitial: "assistant.close", trigger: "assistant.open", trapped: false, closeSelector: ".assistant-close" },
  { overlay: "menu", name: "menu", view: "storyboard", container: ".menu-panel", expectedInitial: "project.menu.close", trigger: "project.menu", trapped: false, closeSelector: ".menu-close" }
];
const activeInfo = `JSON.stringify((() => {
  const a = document.activeElement;
  const c = document.querySelector(window.__phaseDOverlaySelector);
  return { focusKey: a?.getAttribute?.('data-focus-key') ?? null, tag: a?.tagName ?? null, className: typeof a?.className === 'string' ? a.className : null, inOverlay: c ? c.contains(a) : false };
})())`;

const focusResults = [];
for (const spec of overlaySpecs) {
  await setState({ page: "workbench", view: spec.view, overlay: spec.overlay });
  await evaluate(`window.__phaseDOverlaySelector = ${JSON.stringify(spec.container)}; null`);
  const initial = JSON.parse(await evaluate(activeInfo));
  const opened = await evaluate(`!!document.querySelector(${JSON.stringify(spec.container)})`);
  const record = { overlay: spec.name, opened, expectedInitial: spec.expectedInitial, initial, trapped: spec.trapped };
  if (spec.trapped) {
    const inOverlayCount = await evaluate(`(() => {
      const root = document.querySelector(${JSON.stringify(spec.container)});
      const items = [...root.querySelectorAll('a[href],button,input,select,textarea,summary,[tabindex]')].filter((el) => {
        if (el.disabled || el.tabIndex < 0) return false;
        const closed = el.closest('details:not([open])');
        if (closed && !el.closest('summary')) return false;
        return el.getClientRects().length > 0;
      });
      window.__phaseDOverlayItems = items;
      return items.length;
    })()`);
    const forward = [];
    let escaped = false;
    for (let step = 0; step < inOverlayCount + 2; step += 1) {
      await pressKey("Tab", "Tab", 9, 0);
      const info = JSON.parse(await evaluate(`(() => {
        const a = document.activeElement;
        const idx = window.__phaseDOverlayItems.indexOf(a);
        return JSON.stringify({ focusKey: a?.getAttribute?.('data-focus-key') ?? null, index: idx, inOverlay: !!a?.closest?.(${JSON.stringify(spec.container)}) });
      })()`));
      forward.push(info.focusKey ?? info.className ?? `#${info.index}`);
      if (!info.inOverlay) { escaped = true; break; }
    }
    // shift+Tab backwards from the initial element should wrap to the last overlay control
    await evaluate(`document.querySelector(${JSON.stringify(spec.container)})?.querySelector('[data-focus-key="' + ${JSON.stringify(spec.expectedInitial)} + '"]')?.focus(); null`);
    await pressKey("Tab", "Tab", 9, 8);
    const backward = JSON.parse(await evaluate(`(() => {
      const a = document.activeElement;
      const idx = window.__phaseDOverlayItems.indexOf(a);
      return JSON.stringify({ focusKey: a?.getAttribute?.('data-focus-key') ?? null, index: idx, inOverlay: !!a?.closest?.(${JSON.stringify(spec.container)}) });
    })()`));
    record.trap = {
      overlayFocusableCount: inOverlayCount,
      forwardStops: forward.length,
      forwardSequence: forward,
      distinctVisited: new Set(forward).size,
      escaped,
      backwardFromInitial: backward,
      wrapsToLast: backward.index === inOverlayCount - 1
    };
  }
  await pressKey("Escape", "Escape", 27, 0);
  await sleep(180);
  const afterEscape = JSON.parse(await evaluate(`(() => {
    const a = document.activeElement;
    return JSON.stringify({ focusKey: a?.getAttribute?.('data-focus-key') ?? null, overlayOpen: !!document.querySelector(${JSON.stringify(spec.container)}) });
  })()`));
  record.escapeClose = { ...afterEscape, expectedTrigger: spec.trigger, restoredTrigger: afterEscape.focusKey === spec.trigger && !afterEscape.overlayOpen };
  // close via the visible close control should also restore the trigger
  await setState({ page: "workbench", view: spec.view, overlay: spec.overlay });
  await click(spec.closeSelector);
  await sleep(220);
  const afterCloseClick = JSON.parse(await evaluate(`(() => {
    const a = document.activeElement;
    return JSON.stringify({ focusKey: a?.getAttribute?.('data-focus-key') ?? null, overlayOpen: !!document.querySelector(${JSON.stringify(spec.container)}) });
  })()`));
  record.closeButton = { ...afterCloseClick, restoredTrigger: afterCloseClick.focusKey === spec.trigger && !afterCloseClick.overlayOpen };
  console.log(`focus ${spec.name}: initial=${initial.focusKey} inOverlay=${initial.inOverlay} escape=${record.escapeClose.focusKey} close=${record.closeButton.focusKey}${record.trap ? ` trapVisited=${record.trap.distinctVisited}/${record.trap.overlayFocusableCount} escaped=${record.trap.escaped}` : ""}`);
  focusResults.push(record);
}
fs.writeFileSync(path.join(outDir, "keyboard-audit.json"), JSON.stringify({
  capturedAt: new Date().toISOString(),
  surface: "target/ui-harness-phase-c.html (static bridge fixture, headless Edge)",
  cases: keyboardResults,
  overlayFocus: focusResults
}, null, 2) + "\n");

// ------------------------------------------------------- motion + reduced
const motionProbe = `JSON.stringify((() => {
  const read = (selector) => {
    const el = document.querySelector(selector);
    if (!el) return null;
    const st = getComputedStyle(el);
    return {
      className: typeof el.className === 'string' ? el.className : null,
      animationName: st.animationName,
      animationDuration: st.animationDuration,
      transitionDuration: st.transitionDuration,
      hasEntering: el.classList.contains('is-entering')
    };
  };
  return {
    reduced: matchMedia('(prefers-reduced-motion: reduce)').matches,
    drawer: read('.tool-drawer'),
    assistant: read('.assistant-drawer'),
    menu: read('.menu-panel'),
    button: read('.tool-drawer-head button'),
    jobProgress: read('.job-progress-bar'),
    rootEase: getComputedStyle(document.documentElement).getPropertyValue('--ease').trim(),
    rootEasePanel: getComputedStyle(document.documentElement).getPropertyValue('--ease-panel').trim()
  };
})())`;

await send("Emulation.setEmulatedMedia", { features: [] });
await setState({ page: "workbench", view: "timeline", overlay: "checks" });
const normalMotion = JSON.parse(await evaluate(motionProbe));
await closeOverlay("checks");
// re-render while the same overlay stays open must not re-add .is-entering
await setState({ page: "workbench", view: "timeline", overlay: "checks" });
await evaluate(`document.querySelector('.tool-drawer-head button')?.focus(); null`);
await evaluate(`document.querySelector('.checks-toolbar button')?.click(); null`);
await sleep(260);
const afterRefreshMotion = JSON.parse(await evaluate(motionProbe));
await click('[data-focus-key="theme.toggle"]');
await sleep(220);
const afterThemeToggle = JSON.parse(await evaluate(motionProbe));
await click('[data-focus-key="theme.toggle"]');
await sleep(200);
await closeOverlay("checks");

await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
await sleep(120);
await setState({ page: "workbench", view: "timeline", overlay: "checks" });
const reducedMotion = JSON.parse(await evaluate(motionProbe));
await closeOverlay("checks");
await send("Emulation.setEmulatedMedia", { features: [] });
await sleep(120);

fs.writeFileSync(path.join(outDir, "motion-audit.json"), JSON.stringify({
  capturedAt: new Date().toISOString(),
  surface: "target/ui-harness-phase-c.html (static bridge fixture, headless Edge)",
  tokens: { ease: normalMotion.rootEase, easePanel: normalMotion.rootEasePanel },
  normal: normalMotion,
  afterReRenderWhileOpen: afterRefreshMotion,
  afterThemeToggle: afterThemeToggle,
  reduced: reducedMotion
}, null, 2) + "\n");
console.log(`motion normal: drawer anim=${normalMotion.drawer?.animationName}/${normalMotion.drawer?.animationDuration} entering=${normalMotion.drawer?.hasEntering} button transition=${normalMotion.button?.transitionDuration}`);
console.log(`motion re-render: entering=${afterRefreshMotion.drawer?.hasEntering} themeToggle entering=${afterThemeToggle.drawer?.hasEntering}`);
console.log(`motion reduced: drawer anim=${reducedMotion.drawer?.animationName}/${reducedMotion.drawer?.animationDuration} button transition=${reducedMotion.button?.transitionDuration}`);

ws.close();
child.kill();
