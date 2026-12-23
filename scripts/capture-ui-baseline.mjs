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
 *   node scripts/capture-ui-baseline.mjs --preset mobile --out target/ui-baseline-mobile
 *   node scripts/capture-ui-baseline.mjs --states all --out reports/ui-baselines/2026-12-23-r4-desktop-matrix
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
const stateMode = option("--states", "current");
const viewStates = ["workbench-brief", "workbench-storyboard", "workbench-animation", "workbench-timeline"];
const pageStates = ["home", "projects", "materials", "jobs", "delivery", "settings"];
const stateSets = { views: viewStates, pages: pageStates, all: [...pageStates, ...viewStates] };
const selectedStates = stateMode === "current"
  ? [null]
  : (stateSets[stateMode] ?? stateMode.split(",").map((item) => item.trim()).filter(Boolean));
const knownStates = new Set([...viewStates, ...pageStates]);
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
  mobile: [
    { id: "M1", width: 768, height: 1024 },
    { id: "M2", width: 390, height: 844 },
    { id: "M3", width: 360, height: 800 }
  ],
  all: null
};
if (preset === "all") {
  viewports.all = [...viewports.desktop, ...viewports.mobile];
}
if (!viewports[preset]) {
  throw new Error(`unknown preset ${preset}; use desktop, mobile or all`);
}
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

async function activateState(stateId) {
  if (stateId === null) return;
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

const results = [];
const sharedStates = {};
for (const viewport of viewports[preset]) {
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
    const measured = await call("Runtime.evaluate", { expression: stateExpression(), returnByValue: true });
    const state = JSON.parse(measured.result.value);
    const stateKey = stateId ?? "current";
    if (!sharedStates[stateKey]) {
      sharedStates[stateKey] = {
        title: state.title, page: state.page, view: state.view, theme: state.theme,
        expert: state.expert, project: state.project, revision: state.revision
      };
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
      state
    });
    console.log(`${viewport.id} ${stateId ?? "current"} ${viewport.width}x${viewport.height} ${bytes.length} bytes overflow=${state.overflow.x || state.overflow.y}`);
  }
}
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
