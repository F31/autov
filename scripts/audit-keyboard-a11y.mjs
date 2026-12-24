import fs from "node:fs";
import path from "node:path";

const arg = (name, fallback) => {
  const index = process.argv.indexOf(name);
  return index >= 0 ? process.argv[index + 1] : fallback;
};
const port = Number(arg("--port", "9333"));
const out = path.resolve(arg("--out", "target/ui31-keyboard-a11y"));
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const targets = await fetch(`http://127.0.0.1:${port}/json`).then((response) => response.json());
const page = targets.find((target) => target.type === "page") ?? targets[0];
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.onopen = resolve;
  ws.onerror = reject;
});
let id = 0;
const pending = new Map();
ws.onmessage = (event) => {
  const message = JSON.parse(event.data);
  if (!message.id || !pending.has(message.id)) return;
  const handler = pending.get(message.id);
  pending.delete(message.id);
  message.error ? handler.reject(new Error(message.error.message)) : handler.resolve(message.result);
};
const call = (method, params = {}) => new Promise((resolve, reject) => {
  const requestId = ++id;
  pending.set(requestId, { resolve, reject });
  ws.send(JSON.stringify({ id: requestId, method, params }));
});
const evaluate = async (expression) => {
  const result = await call("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.text);
  return result.result?.value;
};
const tab = async (shift = false) => {
  const modifiers = shift ? 8 : 0;
  for (const type of ["keyDown", "keyUp"]) {
    await call("Input.dispatchKeyEvent", {
      type, key: "Tab", code: "Tab", modifiers, windowsVirtualKeyCode: 9, nativeVirtualKeyCode: 9
    });
  }
  await sleep(12);
};

const viewports = { D4: { width: 1280, height: 820 }, D6: { width: 960, height: 640 } };
const pageIds = ["home", "projects", "materials", "jobs", "delivery", "settings"];
const viewIds = ["brief", "storyboard", "animation", "timeline"];
const cases = [];
for (const theme of ["dark", "light"]) {
  for (const pageId of pageIds) cases.push({ id: `D4-${theme}-${pageId}`, viewport: "D4", theme, page: pageId });
  for (const view of viewIds) cases.push({ id: `D4-${theme}-${view}`, viewport: "D4", theme, view });
  for (const view of viewIds) cases.push({ id: `D6-${theme}-${view}`, viewport: "D6", theme, view });
}

const interactiveRoles = new Set([
  "button", "link", "textbox", "searchbox", "combobox", "checkbox", "radio",
  "slider", "spinbutton", "tab", "menuitem", "switch"
]);

async function axSummary() {
  const { nodes } = await call("Accessibility.getFullAXTree");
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

async function setCase(item) {
  await call("Emulation.setDeviceMetricsOverride", { ...viewports[item.viewport], deviceScaleFactor: 1, mobile: false });
  await sleep(120);
  const currentTheme = await evaluate(`document.getElementById('app')?.getAttribute('data-theme')`);
  if (currentTheme !== item.theme) {
    await evaluate(`document.querySelector('[data-focus-key="theme.toggle"]')?.click()`);
    await sleep(160);
  }
  if (item.page) {
    await evaluate(`document.querySelector('.rail-item[data-icon="${item.page}"]')?.click()`);
    await sleep(item.page === "delivery" || item.page === "jobs" || item.page === "materials" ? 650 : 220);
  } else {
    await evaluate(`document.querySelector('.rail-item[data-icon="workbench"]')?.click()`);
    await sleep(120);
    await evaluate(`document.querySelector('[data-focus-key="view.${item.view}"]')?.click()`);
    await sleep(260);
  }
  await evaluate(`document.activeElement?.blur?.(); window.scrollTo(0, 0); null`);
  // Real PreviewFrame jobs settle asynchronously and render the whole
  // workbench. Wait for loading to leave before sweeping Tab so a mid-sweep
  // re-render cannot restore focus and look like a keyboard trap.
  for (let attempt = 0; attempt < 150; attempt += 1) {
    const loading = await evaluate(`!!document.querySelector(
      '[data-status="stage.previewStatus.frameLoading"], ' +
      '[data-status="stage.previewStatus.frameLoadingPlayhead"], ' +
      '[data-frame-state="loading"]'
    )`);
    if (!loading) break;
    await sleep(100);
  }
}

async function focusSweep() {
  const count = await evaluate(`(() => {
    const candidates = [...document.querySelectorAll('a[href],button,input,select,textarea,summary,[tabindex]')];
    window.__ui31Focusables = candidates.filter((element) => {
      if (element.disabled) return false;
      if (element.tabIndex < 0) return false;
      if (element.closest('[inert]')) return false;
      const closedDetails = element.closest('details:not([open])');
      if (closedDetails && !element.closest('summary')) return false;
      const style = getComputedStyle(element);
      if (style.display === 'none' || style.visibility === 'hidden') return false;
      return element.getClientRects().length > 0;
    });
    return window.__ui31Focusables.length;
  })()`);
  const seen = new Set();
  const stops = [];
  let repeated = null;
  let bodyVisits = 0;
  for (let step = 0; step < count + 40; step += 1) {
    await tab();
    const info = JSON.parse(await evaluate(`(() => {
      const element = document.activeElement;
      // Real preview-frame jobs settle asynchronously and trigger a full
      // render. Re-query focusables instead of keeping detached nodes from
      // the start of the sweep, which made the audit stop with zero stops.
      window.__ui31Focusables = [...document.querySelectorAll('a[href],button,input,select,textarea,summary,[tabindex]')]
        .filter((candidate) => {
          if (candidate.disabled || candidate.tabIndex < 0 || candidate.closest('[inert]')) return false;
          const closedDetails = candidate.closest('details:not([open])');
          if (closedDetails && !candidate.closest('summary')) return false;
          const candidateStyle = getComputedStyle(candidate);
          return candidateStyle.display !== 'none'
            && candidateStyle.visibility !== 'hidden'
            && candidate.getClientRects().length > 0;
        });
      const index = window.__ui31Focusables.indexOf(element);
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
        boxShadow: style?.boxShadow ?? null,
        value: element?.tagName === 'INPUT' || element?.tagName === 'TEXTAREA' ? String(element.value ?? '').slice(0, 80) : null
      });
    })()`));
    if (info.index < 0) {
      bodyVisits += 1;
      if (bodyVisits >= 2) break;
      continue;
    }
    bodyVisits = 0;
    if (seen.has(info.index)) {
      repeated = info.index;
      break;
    }
    seen.add(info.index);
    stops.push(info);
  }
  const focusVisibleMissing = stops.filter((stop) => !stop.focusVisible).map((stop) => stop.focusKey || stop.ariaLabel || `${stop.tag}.${stop.className}`);
  const outlineMissing = stops.filter((stop) => !stop.focusVisible || ((!stop.outlineStyle || stop.outlineStyle === "none" || stop.outlineWidth === "0px") && (!stop.boxShadow || stop.boxShadow === "none")))
    .map((stop) => stop.focusKey || stop.ariaLabel || `${stop.tag}.${stop.className}`);
  return {
    focusableCount: count,
    tabStops: stops.length,
    uniqueVisited: seen.size,
    unreached: count - seen.size,
    repeatedAt: repeated,
    bodyVisits,
    focusVisibleMissing,
    outlineMissing,
    sequence: stops.slice(0, 6).map((stop) => stop.focusKey || stop.ariaLabel || stop.tag)
  };
}

fs.mkdirSync(out, { recursive: true });
const results = [];
try {
  await call("Page.enable");
  await call("Accessibility.enable");
  for (const item of cases) {
    await setCase(item);
    const ax = await axSummary();
    const keyboard = await focusSweep();
    const result = { ...item, ax, keyboard };
    results.push(result);
    console.log(JSON.stringify(result));
  }
} finally {
  await call("Emulation.clearDeviceMetricsOverride").catch(() => {});
  ws.close();
}
const summary = { capturedAt: new Date().toISOString(), port, cases: results };
fs.writeFileSync(path.join(out, "summary.json"), JSON.stringify(summary, null, 2));
fs.writeFileSync(path.join(out, "summary.md"), results.map((item) =>
  `| ${item.id} | ${item.keyboard.focusableCount} | ${item.keyboard.tabStops} | ${item.keyboard.unreached} | ${item.keyboard.focusVisibleMissing.length}/${item.keyboard.outlineMissing.length} | ${item.ax.interactive} / ${item.ax.interactiveUnnamed} |`
).join("\n"));
console.log(`SUMMARY ${out}`);
