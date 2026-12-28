import test from "node:test";
import assert from "node:assert/strict";
import { getFocusKey, markFocusable, restoreFocus } from "../src/focus.mjs";

function fakeElement() {
  const attributes = new Map();
  return {
    focused: 0,
    setAttribute(name, value) {
      attributes.set(name, value);
    },
    getAttribute(name) {
      return attributes.has(name) ? attributes.get(name) : null;
    },
    focus() {
      this.focused += 1;
    },
  };
}

test("focus keys survive a full re-render by stable key", () => {
  const save = markFocusable(fakeElement(), "draft.save");
  const other = markFocusable(fakeElement(), "candidate.preview");
  assert.equal(getFocusKey(save), "draft.save");
  const root = { querySelectorAll: () => [other, save] };
  assert.equal(restoreFocus(root, "draft.save"), true);
  assert.equal(save.focused, 1);
  assert.equal(other.focused, 0);
});

test("restoring a missing focus key or unavailable root is safe", () => {
  const root = {
    querySelectorAll: () => [markFocusable(fakeElement(), "view.brief")],
  };
  assert.equal(restoreFocus(root, "view.timeline"), false);
  assert.equal(restoreFocus(root, null), false);
  assert.equal(restoreFocus(null, "draft.save"), false);
});
