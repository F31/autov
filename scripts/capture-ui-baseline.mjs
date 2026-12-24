#!/usr/bin/env node
/**
 * Capture deterministic CSS viewport baselines from a running Tauri desktop
 * WebView2 over the localhost DevTools protocol.
 *
 * Start desktop with:
 *   WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333
 *
 * Usage:
 *   node scripts/capture-ui-baseline.mjs --out reports/ui-baselines/2026-12-23-r4-workbench
 *   node scripts/capture-ui-baseline.mjs --states all --out reports/ui-baselines/2026-12-23-r4-desktop-matrix
 *   node scripts/capture-ui-baseline.mjs --states extended --viewports D4 --axe target/axe.min.js --out target/ui-audit
 *
 * This does not write application data. It only changes the emulated CSS
 * viewport while capturing screenshots and measuring geometry.
 */
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { execFileSync } from "node:child_process";

const args = process.argv.slice(2);
const option = (name, fallback = null) => {
  const index = args.indexOf(name);
  return index >= 0 && index + 1 < args.length ? args[index + 1] : fallback;
};
const port = Number(option("--port", "9333"));
const preset = option("--preset", "desktop");
const date = new Date().toISOString().slice(0, 10);
const outDir = path.resolve(option("--out", `reports/ui-baselines/${date}-r4-workbench`));
const axePath = option("--axe", null);
const axeSource = axePath ? fs.readFileSync(path.resolve(axePath), "utf8") : null;
const requestedViewportIds = option("--viewports", null)?.split(",").map((item) => item.trim()).filter(Boolean) ?? null;
const stateMode = option("--states", "current");
const viewStates = ["workbench-brief", "workbench-storyboard", "workbench-animation", "workbench-timeline"];
const pageStates = ["home", "projects", "materials", "jobs", "delivery", "settings"];
const variantStates = [
  "light-timeline", "light-home", "light-storyboard", "light-animation",
  "light-projects", "light-materials", "light-jobs", "light-delivery", "light-settings",
  "projects-list", "expert-candidate", "assistant-open", "focus-theme", "hover-project"
];
const overlayStates = ["checks-open", "candidate-open", "export-open", "project-menu-open"];
const stateSets = {
  views: viewStates,
  pages: pageStates,
  variants: variantStates,
  overlays: overlayStates,
  all: [...pageStates, ...viewStates],
  extended: [...pageStates, ...viewStates, ...variantStates, ...overlayStates]
};
const selectedStates = stateMode === "current"
  ? [null]
  : (stateSets[stateMode] ?? stateMode.split(",").map((item) => item.trim()).filter(Boolean));
const knownStates = new Set([...viewStates, ...pageStates, ...variantStates, ...overlayStates]);
for (const stateId of selectedStates) {
  if (stateId !== null && !knownStates.has(stateId)) throw new Error(`unknown state ${stateId}; use current, views, pages, all or comma-separated state ids`);
}
const viewports = {
  desktop: [
    { id: "D1", width: 1920, height: 1277 },
    { id: "D2", width: 1440, height: 900 },
    { id: "D3", width: 1366, height: 768 },
    { id: "D4", width: 1280, height: 820 },
    { id: "D5", width: 1100, height: 800 },
    { id: "D6", width: 960, height: 640 }
  ],
  all: null
};
if (!viewports[preset]) {
  throw new Error(`unknown preset ${preset}; desktop is the only in-scope preset`);
}
const selectedViewports = requestedViewportIds
  ? viewports[preset].filter((viewport) => requestedViewportIds.includes(viewport.id))
  : viewports[preset];
if (selectedViewports.length === 0) throw new Error("no viewports selected by --viewports");
fs.mkdirSync(outDir, { recursive: true });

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

await call("Page.enable");
if (axeSource) await call("Runtime.evaluate", { expression: axeSource, returnByValue: true });
const axeVersion = axeSource
  ? (await call("Runtime.evaluate", { expression: "axe.version", returnByValue: true })).result?.value ?? null
  : null;

function stateExpression() {
  return `JSON.stringify((() => {
    const rect = (selector) => {
      const node = document.querySelector(selector);
      if (!node) return null;
      const r = node.getBoundingClientRect();
      return { width: Math.round(r.width), height: Math.round(r.height) };
    };
    const app = document.getElementById("app");
    return {
      title: document.title,
      page: document.querySelector('.rail-item[aria-current="page"]')?.textContent ?? null,
      view: document.querySelector('.view-tab[aria-pressed="true"]')?.textContent ?? null,
      theme: app?.getAttribute("data-theme") ?? null,
      expert: app?.getAttribute("data-expert") === "true",
      project: document.querySelector(".projectcrumb .menu-trigger")?.textContent ?? null,
      revision: document.querySelector(".revision-badge")?.textContent ?? null,
      focus: document.activeElement?.getAttribute?.("data-focus-key") ?? document.activeElement?.tagName ?? null,
      overlays: {
        tool: document.querySelector(".tool-drawer")?.getAttribute("aria-label") ?? null,
        assistant: !!document.querySelector(".assistant-drawer"),
        menu: !!document.querySelector(".menu-panel"),
        candidateAdvancedDisplay: document.querySelector(".candidate-advanced")
          ? getComputedStyle(document.querySelector(".candidate-advanced")).display : null,
        candidateAdvancedOpen: document.querySelector(".candidate-advanced")?.open ?? false
      },
      hoveredProjectCard: !!document.querySelector(".project-card:hover"),
      viewport: {
        innerWidth, innerHeight, devicePixelRatio,
        scrollWidth: document.documentElement.scrollWidth,
        scrollHeight: document.documentElement.scrollHeight
      },
      overflow: {
        x: document.documentElement.scrollWidth > innerWidth,
        y: document.documentElement.scrollHeight > innerHeight
      },
      regions: {
        brand: rect(".brand"), rail: rect(".rail"), projectbar: rect(".projectbar"),
        editorbody: rect(".editorbody"), leftPane: rect("#workbench-left-pane"),
        rightPane: rect(".rightpane"), stage: rect(".stage"), timeline: rect(".timeline")
      }
    };
  })())`;
}

async function waitFor(expression, label, timeoutMs = 6000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const result = await call("Runtime.evaluate", { expression, returnByValue: true });
    if (result.result?.value) return;
    await new Promise((resolve) => setTimeout(resolve, 120));
  }
  throw new Error(`timed out waiting for ${label}`);
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function evaluate(expression) {
  const result = await call("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.text);
  return result.result?.value;
}

async function ensureTheme(theme) {
  const current = await evaluate(`document.getElementById('app')?.getAttribute('data-theme') ?? null`);
  if (current === theme) return;
  await evaluate(`document.querySelector('.theme-toggle')?.click()`);
  await waitFor(
    `document.getElementById('app')?.getAttribute('data-theme') === ${JSON.stringify(theme)}`,
    `${theme} theme`
  );
  await sleep(150);
}

async function ensureExpert(expert) {
  const current = await evaluate(`document.querySelector('.expert-toggle')?.getAttribute('aria-pressed') === "true"`);
  if (current === expert) return;
  await evaluate(`document.querySelector('.expert-toggle')?.click()`);
  await waitFor(
    `document.querySelector('.expert-toggle')?.getAttribute('aria-pressed') === ${JSON.stringify(String(expert))}`,
    `${expert ? "expert" : "standard"} mode`
  );
  await sleep(150);
}

async function closeOverlays() {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    const clicked = await evaluate(`(() => {
      if (document.querySelector('.menu-panel')) {
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        return "menu";
      }
      const tool = document.querySelector('.tool-drawer-head button');
      if (tool) { tool.click(); return "tool"; }
      const assistant = document.querySelector('.assistant-close');
      if (assistant) { assistant.click(); return "assistant"; }
      return null;
    })()`);
    if (!clicked) break;
    await sleep(180);
  }
  await waitFor(`!document.querySelector('.tool-drawer, .assistant-drawer, .menu-panel')`, "overlays closed", 2000);
}

async function activateVariant(stateId) {
  await closeOverlays();
  await evaluate(`document.activeElement?.blur?.(); window.scrollTo(0, 0); null`);
  await call("Input.dispatchMouseEvent", { type: "mouseMoved", x: 0, y: 0, button: "none", buttons: 0 });
  if (stateId === "light-timeline") {
    await ensureTheme("light");
    await ensureExpert(false);
    await activateState("workbench-timeline");
  } else if (stateId === "light-home") {
    await ensureTheme("light");
    await ensureExpert(false);
    await activateState("home");
  } else if (stateId === "light-storyboard") {
    await ensureTheme("light");
    await ensureExpert(false);
    await activateState("workbench-storyboard");
  } else if (stateId === "light-animation") {
    await ensureTheme("light");
    await ensureExpert(false);
    await activateState("workbench-animation");
  } else if (stateId === "light-projects") {
    await ensureTheme("light");
    await ensureExpert(false);
    await activateState("projects");
    await evaluate(`document.querySelector('[data-focus-key="projects.viewMode.grid"]')?.click(); null`);
    await sleep(250);
  } else if (stateId === "light-materials") {
    await ensureTheme("light");
    await ensureExpert(false);
    await activateState("materials");
  } else if (stateId === "light-jobs") {
    await ensureTheme("light");
    await ensureExpert(false);
    await activateState("jobs");
  } else if (stateId === "light-delivery") {
    await ensureTheme("light");
    await ensureExpert(false);
    await activateState("delivery");
  } else if (stateId === "light-settings") {
    await ensureTheme("light");
    await ensureExpert(false);
    await activateState("settings");
  } else if (stateId === "projects-list") {
    await ensureTheme("dark");
    await ensureExpert(false);
    await activateState("projects");
    await evaluate(`document.querySelector('[data-focus-key="projects.viewMode.list"]')?.click(); null`);
    await sleep(250);
  } else if (stateId === "candidate-open") {
    await ensureTheme("dark");
    await ensureExpert(false);
    await activateState("workbench-timeline");
    await evaluate(`document.querySelector('[data-focus-key="tool.candidate"]')?.click()`);
    await waitFor(`!!document.querySelector('.tool-drawer')`, "candidate drawer");
    await sleep(300);
  } else if (stateId === "expert-candidate") {
    await ensureTheme("dark");
    await ensureExpert(true);
    await activateState("workbench-timeline");
    await evaluate(`document.querySelector('[data-focus-key="tool.candidate"]')?.click()`);
    await waitFor(`!!document.querySelector('.tool-drawer')`, "candidate drawer");
    await evaluate(`(() => { const d = document.querySelector('.candidate-advanced'); if (d) d.open = true; return !!d; })()`);
    await waitFor(
      `document.querySelector('.candidate-advanced') && getComputedStyle(document.querySelector('.candidate-advanced')).display !== 'none'`,
      "expert advanced candidate commands"
    );
    await sleep(250);
  } else if (stateId === "assistant-open") {
    await ensureTheme("dark");
    await ensureExpert(false);
    await activateState("workbench-timeline");
    await evaluate(`document.querySelector('[data-focus-key="assistant.open"]')?.click()`);
    await waitFor(`!!document.querySelector('.assistant-drawer')`, "assistant drawer");
    await sleep(200);
  } else if (stateId === "focus-theme") {
    await ensureTheme("dark");
    await ensureExpert(false);
    await activateState("workbench-timeline");
    await evaluate(`document.querySelector('.theme-toggle')?.focus(); null`);
    await sleep(200);
  } else if (stateId === "hover-project") {
    await ensureTheme("dark");
    await ensureExpert(false);
    await activateState("home");
    const point = await evaluate(`(() => {
      window.scrollTo(0, 0);
      const r = document.querySelector('.project-card')?.getBoundingClientRect();
      if (!r) return null;
      return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + Math.min(r.height / 2, 120)) };
    })()`);
    if (!point) throw new Error("no project card for hover state");
    await call("Input.dispatchMouseEvent", { type: "mouseMoved", x: point.x, y: point.y, button: "none", buttons: 0 });
    await sleep(300);
  } else if (stateId === "checks-open") {
    await ensureTheme("dark");
    await ensureExpert(false);
    await activateState("workbench-timeline");
    await evaluate(`document.querySelector('[data-focus-key="tool.checks"]')?.click()`);
    await waitFor(`!!document.querySelector('.tool-drawer')`, "checks drawer");
    await sleep(350);
  } else if (stateId === "export-open") {
    await ensureTheme("dark");
    await ensureExpert(false);
    await activateState("workbench-timeline");
    await evaluate(`document.querySelector('[data-focus-key="tool.export"]')?.click()`);
    await waitFor(`!!document.querySelector('.tool-drawer')`, "export drawer");
    await sleep(250);
  } else if (stateId === "project-menu-open") {
    await ensureTheme("dark");
    await ensureExpert(false);
    await activateState("workbench-timeline");
    await evaluate(`document.querySelector('[data-focus-key="project.menu"]')?.click()`);
    await waitFor(`!!document.querySelector('.menu-panel')`, "project menu");
    await sleep(200);
  } else {
    throw new Error(`unknown variant ${stateId}`);
  }
}

async function activateState(stateId) {
  if (stateId === null) return;
  if (variantStates.includes(stateId) || overlayStates.includes(stateId)) return activateVariant(stateId);
  if (stateId.startsWith("workbench-")) {
    const page = await call("Runtime.evaluate", {
      expression: `document.querySelector('.rail-item[aria-current="page"]')?.dataset.icon ?? null`,
      returnByValue: true
    });
    if (page.result?.value !== "workbench") {
      await call("Runtime.evaluate", {
        expression: `document.querySelector('.rail-item[data-icon="workbench"]')?.click()`,
        returnByValue: true
      });
      await waitFor(
        `document.querySelector('.rail-item[aria-current="page"]')?.dataset.icon === "workbench"`,
        "workbench navigation"
      );
    }
    const index = viewStates.indexOf(stateId);
    await call("Runtime.evaluate", {
      expression: `document.querySelectorAll(".view-tab")[${index}]?.click()`,
      returnByValue: true
    });
    await waitFor(
      `document.querySelectorAll(".view-tab")[${index}]?.getAttribute("aria-pressed") === "true"`,
      `${stateId} tab`
    );
  } else {
    await call("Runtime.evaluate", {
      expression: `document.querySelector('.rail-item[data-icon="${stateId}"]')?.click()`,
      returnByValue: true
    });
    await waitFor(
      `document.querySelector('.rail-item[aria-current="page"]')?.dataset.icon === "${stateId}"`,
      `${stateId} navigation`
    );
  }
  await call("Runtime.evaluate", {
    expression: "new Promise(resolve => setTimeout(resolve, 450))",
    awaitPromise: true
  });
}

async function restoreBaseline() {
  await closeOverlays();
  await ensureTheme("dark");
  await ensureExpert(false);
  await activateState("workbench-timeline");
  await evaluate(`document.activeElement?.blur?.(); window.scrollTo(0, 0); null`);
  await call("Input.dispatchMouseEvent", { type: "mouseMoved", x: 0, y: 0, button: "none", buttons: 0 });
  await sleep(200);
}

const results = [];
const sharedStates = {};
const axeDetails = [];
for (const viewport of selectedViewports) {
  await call("Emulation.setDeviceMetricsOverride", {
    width: viewport.width,
    height: viewport.height,
    deviceScaleFactor: 1,
    mobile: false
  });
  for (const stateId of selectedStates) {
    await activateState(stateId);
    await call("Runtime.evaluate", {
      expression: "new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))",
      awaitPromise: true
    });
    await evaluate(`(() => {
      for (const element of document.querySelectorAll("*")) {
        if (element.scrollTop !== 0) element.scrollTop = 0;
        if (element.scrollLeft !== 0) element.scrollLeft = 0;
      }
      window.scrollTo(0, 0);
    })()`);
    // With desktop preview fonts wired, workbench states now request real
    // PreviewFrame jobs. Wait for loading to leave the DOM so baselines are
    // deterministic (ready frame or an explicit fallback), not a race.
    await waitFor(
      `!document.querySelector('[data-status="stage.previewStatus.frameLoading"], [data-frame-state="loading"]')`,
      "preview frame settle",
      15000
    );
    // WebView2 can throttle compositor animations while the window is in the
    // background. Waiting only a fixed sleep after opening a drawer/tab can
    // therefore capture mid-entry (dimmed backdrop, partial outline). Wait for
    // finite animations to finish; infinite spinners are intentionally kept.
    await waitFor(
      `document.getAnimations().every((a) => a.playState !== "running" || !Number.isFinite(a.effect?.getComputedTiming?.().iterations ?? 0))`,
      "finite CSS animations settle",
      3000
    );
    const measured = await call("Runtime.evaluate", { expression: stateExpression(), returnByValue: true });
    const state = JSON.parse(measured.result.value);
    const stateKey = stateId ?? "current";
    if (!sharedStates[stateKey]) {
      sharedStates[stateKey] = {
        title: state.title, page: state.page, view: state.view, theme: state.theme,
        expert: state.expert, project: state.project, revision: state.revision
      };
    }
    let accessibility = null;
    if (axeSource) {
      const run = await call("Runtime.evaluate", {
        expression: `axe.run(document).then((result) => JSON.stringify({
          violations: result.violations.map((violation) => ({
            id: violation.id,
            impact: violation.impact,
            help: violation.help,
            description: violation.description,
            helpUrl: violation.helpUrl,
            nodes: violation.nodes.map((node) => ({
              target: node.target.join(" "),
              html: node.html,
              failureSummary: node.failureSummary
            }))
          })),
          incomplete: result.incomplete.map((item) => ({
            id: item.id,
            impact: item.impact,
            help: item.help,
            description: item.description,
            helpUrl: item.helpUrl,
            nodes: item.nodes.map((node) => ({
              target: node.target.join(" "),
              html: node.html,
              failureSummary: node.failureSummary,
              checks: [...(node.any ?? []), ...(node.all ?? []), ...(node.none ?? [])].map((check) => ({
                id: check.id,
                message: check.message,
                data: check.data
              }))
            }))
          })),
          passes: result.passes.length,
          incompleteCount: result.incomplete.length,
          inapplicable: result.inapplicable.length
        }))`,
        returnByValue: true,
        awaitPromise: true
      });
      if (run.exceptionDetails) throw new Error(`axe failed: ${run.exceptionDetails.text}`);
      const details = JSON.parse(run.result.value);
      accessibility = {
        violations: details.violations.length,
        incomplete: details.incomplete.length,
        ids: details.violations.map((violation) => violation.id)
      };
      axeDetails.push({ viewport: viewport.id, width: viewport.width, height: viewport.height, stateId, ...details });
    }
    const shot = await call("Page.captureScreenshot", { format: "png", fromSurface: true });
    const bytes = Buffer.from(shot.data, "base64");
    const filename = stateId === null
      ? `${viewport.id}-${viewport.width}x${viewport.height}.png`
      : `${viewport.id}-${stateId}-${viewport.width}x${viewport.height}.png`;
    fs.writeFileSync(path.join(outDir, filename), bytes);
    results.push({
      id: viewport.id,
      stateId,
      width: viewport.width,
      height: viewport.height,
      screenshot: filename,
      bytes: bytes.length,
      sha256: crypto.createHash("sha256").update(bytes).digest("hex"),
      state,
      ...(accessibility ? { accessibility } : {})
    });
    console.log(`${viewport.id} ${stateId ?? "current"} ${viewport.width}x${viewport.height} ${bytes.length} bytes overflow=${state.overflow.x || state.overflow.y}`);
  }
}
if (axeSource) {
  fs.writeFileSync(path.join(outDir, "axe.json"), JSON.stringify({
    schema: "autov.ui.axe-report.v1",
    capturedAt: new Date().toISOString(),
    tool: "axe-core",
    version: axeVersion,
    preset,
    states: selectedStates,
    viewports: selectedViewports.map((viewport) => viewport.id),
    captures: axeDetails
  }, null, 2) + "\n");
}
if (selectedStates.some((stateId) => variantStates.includes(stateId) || overlayStates.includes(stateId))) await restoreBaseline();
await call("Emulation.clearDeviceMetricsOverride");

const currentOnly = selectedStates.length === 1 && selectedStates[0] === null;
const manifest = {
  schema: currentOnly ? "autov.ui.viewport-baseline.v1" : "autov.ui.viewport-matrix.v1",
  capturedAt: new Date().toISOString(),
  sourceCommit: (() => {
    try {
      return execFileSync("git", ["rev-parse", "--short", "HEAD"], { encoding: "utf8" }).trim();
    } catch {
      return null;
    }
  })(),
  sourceDirty: (() => {
    try {
      return execFileSync("git", ["status", "--porcelain"], { encoding: "utf8" }).trim().length > 0;
    } catch {
      return null;
    }
  })(),
  capture: "WebView2 CDP Emulation.setDeviceMetricsOverride / Page.captureScreenshot; deviceScaleFactor=1",
  accessibility: axeSource ? { tool: "axe-core", version: axeVersion, report: "axe.json" } : null,
  preset,
  states: currentOnly ? null : selectedStates,
  sharedState: sharedStates.current ?? null,
  sharedStates,
  ...(currentOnly ? { viewports: results } : { captures: results }),
  summary: {
    captures: results.length,
    horizontalOverflow: results.filter((item) => item.state.overflow.x).length,
    verticalOverflow: results.filter((item) => item.state.overflow.y).length
  }
};
fs.writeFileSync(path.join(outDir, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n");
console.log(`manifest=${path.join(outDir, "manifest.json")}`);
socket.close();
