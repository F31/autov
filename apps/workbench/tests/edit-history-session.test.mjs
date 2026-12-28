import test from "node:test";
import assert from "node:assert/strict";
import {
  editHistoryKey,
  readEditHistory,
  rememberEditHistory,
} from "../src/edit-history-session.mjs";

function memoryStorage() {
  const values = new Map();
  return {
    getItem(key) {
      return values.has(key) ? values.get(key) : null;
    },
    setItem(key, value) {
      values.set(key, String(value));
    },
  };
}

function entry(index) {
  return {
    undo: [{ command: "set_track_item_timing", index }],
    redo: [{ command: "set_track_item_timing", index: index + 1 }],
    afterRevisionId: `r${index}`,
  };
}

test("edit history round-trips per workspace, actor and project", () => {
  const storage = memoryStorage();
  const history = { undo: [entry(1), entry(2)], redo: [entry(3)] };
  assert.equal(
    rememberEditHistory(storage, "ws1", "alice", "p1", history),
    true,
  );
  assert.deepEqual(readEditHistory(storage, "ws1", "alice", "p1"), history);
  assert.deepEqual(readEditHistory(storage, "ws1", "alice", "p2"), {
    undo: [],
    redo: [],
  });
  assert.deepEqual(readEditHistory(storage, "ws2", "alice", "p1"), {
    undo: [],
    redo: [],
  });
  assert.deepEqual(readEditHistory(storage, "ws1", "bob", "p1"), {
    undo: [],
    redo: [],
  });
  assert.ok(editHistoryKey("ws1", "alice", "p1").includes("ws1"));
});

test("edit history ignores corrupt data and invalid command entries, and caps the stack", () => {
  const storage = memoryStorage();
  assert.deepEqual(readEditHistory(storage, "ws1", "alice", "p1"), {
    undo: [],
    redo: [],
  });
  storage.setItem(editHistoryKey("ws1", "alice", "p1"), "{broken");
  assert.deepEqual(readEditHistory(storage, "ws1", "alice", "p1"), {
    undo: [],
    redo: [],
  });
  storage.setItem(
    editHistoryKey("ws1", "alice", "p1"),
    JSON.stringify({ version: 99, undo: [entry(1)] }),
  );
  assert.deepEqual(readEditHistory(storage, "ws1", "alice", "p1"), {
    undo: [],
    redo: [],
  });

  const many = Array.from({ length: 25 }, (_, index) => entry(index));
  rememberEditHistory(storage, "ws1", "alice", "p1", {
    undo: [{ nope: true }, ...many],
    redo: [{ undo: [], redo: [], afterRevisionId: "r1" }],
  });
  const loaded = readEditHistory(storage, "ws1", "alice", "p1");
  assert.equal(loaded.undo.length, 20);
  assert.equal(loaded.undo[0].afterRevisionId, "r5");
  assert.equal(loaded.undo.at(-1).afterRevisionId, "r24");
  assert.deepEqual(loaded.redo, []);
});
