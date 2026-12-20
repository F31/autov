import test from "node:test";
import assert from "node:assert/strict";
import { createAssistantController } from "../src/assistant-controller.mjs";
import { renderAssistantDrawer } from "../src/components/assistant-drawer.mjs";

class Button {
  constructor(tag) { this.tagName = tag; this.children = []; this.listeners = []; this.textContent = ""; }
  setAttribute() {}
  append(...children) { this.children.push(...children); }
  addEventListener(type, listener) { this.listeners.push({ type, listener }); }
  click() { for (const listener of this.listeners) if (listener.type === "click") listener.listener({ target: this }); }
}

test("assistant only calls configured local provider on generate and applies suggestion explicitly", async () => {
  let source = "原文";
  let calls = 0;
  let applied = null;
  const settings = { configured: false, baseUrl: "http://127.0.0.1:11434/v1", model: "m" };
  const provider = { async complete() { calls += 1; return { text: "改写结果" }; } };
  const assistant = createAssistantController({
    provider,
    settings,
    getSourceText: () => source,
    applyText: (value) => { applied = value; },
    render: () => {}
  });
  await assistant.generate();
  assert.equal(calls, 0);
  assert.equal(assistant.state, "idle");
  settings.configured = true;
  await assistant.generate();
  assert.equal(calls, 1);
  assert.equal(assistant.state, "ready");
  assert.equal(assistant.result, "改写结果");
  assert.equal(applied, null);
  assistant.apply();
  assert.equal(applied, "改写结果");
  assert.equal(assistant.state, "applied");
  source = "  ";
  await assistant.generate();
  assert.equal(assistant.state, "empty");
  assert.equal(calls, 1);
  assistant.reset();
  assert.equal(assistant.state, "idle");
});

test("assistant isolates late results and maps timeout errors", async () => {
  let source = "a";
  let resolveFirst;
  const pending = new Promise((resolve) => { resolveFirst = resolve; });
  let call = 0;
  const provider = {
    async complete() {
      call += 1;
      if (call === 1) return pending;
      if (call === 2) return { text: "second" };
      throw new Error("ai_timeout");
    }
  };
  const assistant = createAssistantController({
    provider,
    settings: { configured: true },
    getSourceText: () => source,
    applyText: () => {},
    render: () => {}
  });
  const first = assistant.generate();
  source = "b";
  await assistant.generate();
  assert.equal(assistant.result, "second");
  resolveFirst({ text: "first-late" });
  await first;
  assert.equal(assistant.result, "second");
  await assistant.generate();
  assert.equal(assistant.state, "failed");
  assert.equal(assistant.errorKey, "assistant.error.timeout");
});

test("configured assistant drawer exposes generate, apply and dismiss intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const drawer = renderAssistantDrawer({
    document,
    copy: (key) => key,
    selectionLabel: { key: "selection.object", id: "layer-1" },
    ai: {
      configured: true,
      baseUrl: "http://127.0.0.1:11434/v1",
      model: "m",
      state: "ready",
      result: "suggestion",
      errorKey: null
    },
    onGenerate: () => calls.push("generate"),
    onApply: () => calls.push("apply"),
    onDismiss: () => calls.push("dismiss"),
    onManual: () => {},
    onClose: () => {}
  });
  assert.equal(drawer.children.some((node) => node.textContent === "assistant.localReady"), true);
  assert.equal(drawer.children.some((node) => node.textContent === "suggestion"), true);
  drawer.children.find((node) => node.textContent === "assistant.generate").click();
  drawer.children.find((node) => node.textContent === "assistant.apply").click();
  drawer.children.find((node) => node.textContent === "assistant.dismiss").click();
  assert.deepEqual(calls, ["generate", "apply", "dismiss"]);
});
