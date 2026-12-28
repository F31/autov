import test from "node:test";
import assert from "node:assert/strict";
import { isBusy, setBusy, statusMessage } from "../src/a11y.mjs";

test("busy state is derived only from saving or adopting operations", () => {
  assert.equal(isBusy("saving", "idle"), true);
  assert.equal(isBusy("idle", "adopting"), true);
  assert.equal(isBusy("saved", "adopted"), false);
});

test("live status and aria-busy attributes are exposed to assistive technology", () => {
  const node = {
    attributes: new Map(),
    setAttribute(name, value) {
      this.attributes.set(name, value);
    },
  };
  const updated = setBusy(node, true);
  assert.equal(updated, node);
  assert.equal(node.attributes.get("aria-busy"), "true");
  setBusy(node, false);
  assert.equal(node.attributes.get("aria-busy"), "false");
  const document = {
    createElement(tag) {
      return {
        tagName: tag,
        attributes: new Map(),
        textContent: "",
        setAttribute(name, value) {
          this.attributes.set(name, value);
        },
      };
    },
  };
  const status = statusMessage(document, "Saving…");
  assert.equal(status.tagName, "p");
  assert.equal(status.textContent, "Saving…");
  assert.equal(status.attributes.get("role"), "status");
  assert.equal(status.attributes.get("aria-live"), "polite");
});
