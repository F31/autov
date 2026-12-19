import test from "node:test";
import assert from "node:assert/strict";
import { durationSeconds, shortHash, transformSummary } from "../src/format.mjs";
import { createFilterBar } from "../src/components/filter-bar.mjs";

class Button {
  constructor(tag) { this.tagName = tag; this.attributes = new Map(); this.children = []; this.listeners = []; this.textContent = ""; }
  setAttribute(name, value) { this.attributes.set(name, String(value)); }
  getAttribute(name) { return this.attributes.get(name) ?? null; }
  append(child) { this.children.push(child); }
  addEventListener(type, listener) { this.listeners.push({ type, listener }); }
  click() { for (const listener of this.listeners) if (listener.type === "click") listener.listener({ target: this }); }
}

test("format helpers handle rational durations transforms and hashes", () => {
  assert.equal(durationSeconds({ ticks: 5, timebase_num: 1, timebase_den: 1 }), 5);
  assert.equal(durationSeconds({ ticks: 1, timebase_num: 1, timebase_den: 2 }), 0.5);
  assert.equal(durationSeconds(null), 0);
  assert.equal(transformSummary({ x: 1, y: 2, scale_x: 1, scale_y: 1, rotation_deg: 0 }), "x 1 · y 2 · scale 1×1 · rotation 0°");
  assert.equal(shortHash("1234567890abcdef"), "1234567890ab");
});

test("reusable filter bar delegates state and pressed state to callers", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let selected = null;
  const bar = createFilterBar(document, {
    label: "Filters",
    options: [
      { label: "All", pressed: true, onSelect: () => { selected = "all"; } },
      { label: "Running", pressed: false, onSelect: () => { selected = "running"; } }
    ]
  });
  assert.equal(bar.getAttribute("aria-label"), "Filters");
  assert.equal(bar.children.length, 2);
  assert.equal(bar.children[0].getAttribute("aria-pressed"), "true");
  assert.equal(bar.children[1].getAttribute("aria-pressed"), "false");
  bar.children[1].click();
  assert.equal(selected, "running");
});
