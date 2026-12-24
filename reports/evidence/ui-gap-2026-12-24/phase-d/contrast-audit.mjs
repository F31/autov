import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";

const edge = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const outPath = path.resolve("target/contrast-audit.json");
const port = 9347;
const profile = path.resolve("target/ui-contrast-profile");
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
  const currentTheme = await evaluate(`document.getElementById('app')?.getAttribute('data-theme')`);
  if (currentTheme !== theme) {
    await click('[data-focus-key="theme.toggle"]');
    await sleep(220);
  }
  await click(`.rail-item[data-icon="${page}"]`);
  await sleep(420);
  if (page === "workbench" && view) {
    await click(`[data-focus-key="view.${view}"]`);
    await sleep(360);
  }
  if (viewMode) {
    await click(`[data-focus-key="projects.viewMode.${viewMode}"]`);
    await sleep(320);
  }
  if (overlay === "checks") await click('[data-focus-key="tool.checks"]');
  if (overlay === "candidate") await click('[data-focus-key="tool.candidate"]');
  if (overlay === "assistant") await click('[data-focus-key="assistant.open"]');
  if (overlay === "menu") await click('[data-focus-key="project.menu"]');
  if (overlay) await sleep(500);
  await sleep(160);
};

const states = [
  { name: "home-dark", page: "home" },
  { name: "home-light", page: "home", theme: "light" },
  { name: "projects-dark", page: "projects", viewMode: "grid" },
  { name: "projects-light", page: "projects", viewMode: "grid", theme: "light" },
  { name: "jobs-dark", page: "jobs" },
  { name: "jobs-light", page: "jobs", theme: "light" },
  { name: "materials-dark", page: "materials" },
  { name: "materials-light", page: "materials", theme: "light" },
  { name: "delivery-dark", page: "delivery" },
  { name: "delivery-light", page: "delivery", theme: "light" },
  { name: "settings-dark", page: "settings" },
  { name: "settings-light", page: "settings", theme: "light" },
  { name: "brief-dark", view: "brief" },
  { name: "brief-light", view: "brief", theme: "light" },
  { name: "storyboard-dark", view: "storyboard" },
  { name: "storyboard-light", view: "storyboard", theme: "light" },
  { name: "animation-dark", view: "animation" },
  { name: "animation-light", view: "animation", theme: "light" },
  { name: "timeline-dark", view: "timeline" },
  { name: "timeline-light", view: "timeline", theme: "light" },
  { name: "checks-dark", overlay: "checks" },
  { name: "checks-light", overlay: "checks", theme: "light" },
  { name: "candidate-dark", overlay: "candidate" },
  { name: "assistant-dark", overlay: "assistant" },
  { name: "assistant-light", overlay: "assistant", theme: "light" },
  { name: "menu-dark", overlay: "menu" },
  { name: "menu-light", overlay: "menu", theme: "light" }
];

const measure = `JSON.stringify((() => {
  const parse = (str) => {
    const m = String(str).match(/rgba?\\(([^)]+)\\)/);
    if (!m) return null;
    const parts = m[1].split(/[ ,/]+/).filter(Boolean).map(Number);
    return { r: parts[0], g: parts[1], b: parts[2], a: parts.length > 3 ? parts[3] : 1 };
  };
  const blend = (fg, bg) => ({
    r: fg.r * fg.a + bg.r * (1 - fg.a),
    g: fg.g * fg.a + bg.g * (1 - fg.a),
    b: fg.b * fg.a + bg.b * (1 - fg.a),
    a: 1
  });
  const lum = (c) => {
    const f = (v) => { const s = v / 255; return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4); };
    return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
  };
  const ratio = (a, b) => { const l1 = lum(a), l2 = lum(b); return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05); };
  const rootBg = parse(getComputedStyle(document.body).backgroundColor) ?? { r: 16, g: 18, b: 23, a: 1 };
  const hexToRgb = (hex) => {
    let h = hex.replace('#', '');
    if (h.length === 3 || h.length === 4) h = h.split('').map((c) => c + c).join('');
    const r = parseInt(h.slice(0, 2), 16), g = parseInt(h.slice(2, 4), 16), b = parseInt(h.slice(4, 6), 16);
    const a = h.length >= 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1;
    return { r, g, b, a };
  };
  const gradientColors = (image) => {
    const out = [];
    const re = /rgba?\\([^)]+\\)|#[0-9a-fA-F]{3,8}\\b/g;
    let m;
    while ((m = re.exec(image))) {
      const c = m[0].startsWith('#') ? hexToRgb(m[0]) : parse(m[0]);
      if (c && c.a >= 0.5) out.push(c);
    }
    return out;
  };
  const effectiveBgs = (element) => {
    const chain = [];
    const stops = [];
    for (let n = element; n && n.nodeType === 1; n = n.parentElement) {
      if (chain.some((c) => c.a >= 0.99)) break;
      const st = getComputedStyle(n);
      if (st.backgroundImage && st.backgroundImage !== 'none') {
        for (const c of gradientColors(st.backgroundImage)) stops.push({ color: c, at: chain.length });
      }
      const bg = parse(st.backgroundColor);
      if (bg && bg.a > 0) chain.push(bg);
    }
    let base = rootBg.a >= 1 ? { ...rootBg } : { r: 16, g: 18, b: 23, a: 1 };
    for (let i = chain.length - 1; i >= 0; i -= 1) base = blend(chain[i], base);
    if (stops.length === 0) return [{ bg: base, complex: false }];
    return stops.map((stop) => ({ bg: blend(stop.color, base), complex: true }));
  };
  const isVisible = (el) => {
    const st = getComputedStyle(el);
    if (st.display === 'none' || st.visibility === 'hidden') return false;
    if (parseFloat(st.opacity) < 0.9) return false;
    if (el.closest('[aria-hidden="true"]')) return false;
    return el.getClientRects().length > 0;
  };
  const describe = (el) => {
    const cls = typeof el.className === 'string' && el.className.trim() ? '.' + el.className.trim().split(/\\s+/).join('.') : '';
    return el.tagName.toLowerCase() + cls;
  };
  const failures = [];
  const complex = [];
  const smallText = [];
  let checked = 0;
  for (const el of document.querySelectorAll('body *')) {
    if (['SCRIPT', 'STYLE', 'OPTION', 'SELECT', 'TEXTAREA', 'INPUT'].includes(el.tagName)) continue;
    if (!isVisible(el)) continue;
    const direct = [...el.childNodes].filter((n) => n.nodeType === 3 && n.textContent.trim() !== '').map((n) => n.textContent.trim()).join(' ');
    if (!direct) continue;
    const st = getComputedStyle(el);
    const fgRaw = parse(st.color);
    if (!fgRaw) continue;
    const candidates = effectiveBgs(el);
    const overComplex = candidates.some((c) => c.complex);
    let worst = null;
    for (const cand of candidates) {
      const fg = blend(fgRaw, cand.bg);
      const rr = ratio(fg, cand.bg);
      if (!worst || rr < worst.r) worst = { r: rr, bg: cand.bg };
    }
    const bg = worst.bg;
    const r = worst.r;
    const size = parseFloat(st.fontSize);
    const weight = parseInt(st.fontWeight, 10) || 400;
    const large = size >= 24 || (size >= 18.66 && weight >= 700);
    const required = large ? 3 : 4.5;
    const sample = direct.slice(0, 42);
    const allowedSmall = el.closest('.timeline-tick') || el.closest('.timeline-ruler') || el.closest('.script-index-number');
    if (size < 11 && !allowedSmall) smallText.push({ el: describe(el), size, text: sample });
    checked += 1;
    const entry = { el: describe(el), ratio: Math.round(r * 100) / 100, required, size, weight, color: st.color, bg: 'rgb(' + Math.round(bg.r) + ',' + Math.round(bg.g) + ',' + Math.round(bg.b) + ')', text: sample };
    if (overComplex) { if (r < required) complex.push(entry); continue; }
    if (r + 0.005 < required) failures.push(entry);
  }
  const dedupe = (list) => {
    const seen = new Map();
    for (const item of list) {
      const key = item.el + '|' + item.color + '|' + item.bg + '|' + item.ratio;
      if (!seen.has(key)) seen.set(key, { ...item, count: 0 });
      seen.get(key).count += 1;
    }
    return [...seen.values()].sort((a, b) => a.ratio - b.ratio);
  };
  return { checked, failures: dedupe(failures), complex: dedupe(complex), smallText };
})())`;

const results = [];
for (const state of states) {
  await setState(state);
  const details = JSON.parse(await evaluate(measure));
  results.push({ state: state.name, ...details });
  console.log(`${state.name}: checked=${details.checked} failures=${details.failures.length} complexBelow=${details.complex.length} small=${details.smallText.length}`);
  if (state.overlay) {
    await click(overlayCloseSelector[state.overlay]);
    await sleep(260);
  }
  if (state.theme === "light") {
    await click('[data-focus-key="theme.toggle"]');
    await sleep(200);
  }
}

const failureStates = results.filter((r) => r.failures.length > 0 || r.complex.length > 0 || r.smallText.length > 0);
console.log("--- failures by state ---");
for (const r of failureStates) {
  console.log("==", r.state);
  for (const f of r.failures.slice(0, 12)) console.log("  FAIL", f.ratio, "<", f.required, f.el, "|", f.color, "on", f.bg, "|", JSON.stringify(f.text), "x" + f.count);
  for (const f of r.complex.slice(0, 6)) console.log("  COMPLEX", f.ratio, "<", f.required, f.el, "|", f.color, "|", JSON.stringify(f.text));
  for (const f of r.smallText.slice(0, 6)) console.log("  SMALL", f.size, f.el, "|", JSON.stringify(f.text));
}
fs.writeFileSync(outPath, JSON.stringify({
  schema: "autov.ui.contrast-audit.v1",
  capturedAt: new Date().toISOString(),
  method: "computed-style WCAG contrast (text alpha composited over nearest opaque ancestor background; gradients flagged complex)",
  states: results.map((r) => r.state),
  results
}, null, 2) + "\n");
console.log("wrote", outPath);
ws.close();
child.kill();
