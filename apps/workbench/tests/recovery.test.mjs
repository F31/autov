import test from "node:test";
import assert from "node:assert/strict";
import {
  clearRecoveryCopy,
  readRecoveryCopy,
  recoveryKey,
  writeRecoveryCopy,
} from "../src/recovery.mjs";

function memoryStorage() {
  const data = new Map();
  return {
    getItem: (key) => (data.has(key) ? data.get(key) : null),
    setItem: (key, value) => data.set(key, value),
    removeItem: (key) => data.delete(key),
  };
}

test("recovery copy round-trips and is isolated by actor and project", () => {
  const storage = memoryStorage();
  assert.equal(
    writeRecoveryCopy(storage, "alice", "p1", {
      text: "unsaved",
      baseRevisionId: "r4",
      savedAtMs: 10,
    }),
    true,
  );
  const restored = readRecoveryCopy(storage, "alice", "p1");
  assert.deepEqual(restored, {
    text: "unsaved",
    baseRevisionId: "r4",
    savedAtMs: 10,
  });
  assert.equal(readRecoveryCopy(storage, "bob", "p1"), null);
  assert.equal(readRecoveryCopy(storage, "alice", "p2"), null);
  assert.notEqual(recoveryKey("alice", "p1"), recoveryKey("alice", "p2"));
});

test("successful save can clear the local recovery copy", () => {
  const storage = memoryStorage();
  writeRecoveryCopy(storage, "alice", "p1", { text: "unsaved" });
  assert.equal(clearRecoveryCopy(storage, "alice", "p1"), true);
  assert.equal(readRecoveryCopy(storage, "alice", "p1"), null);
});

test("corrupt or unavailable local storage never becomes authoritative draft data", () => {
  const corrupt = {
    getItem: () => "{not-json",
    setItem: () => {},
    removeItem: () => {},
  };
  assert.equal(readRecoveryCopy(corrupt, "alice", "p1"), null);
  assert.equal(readRecoveryCopy(null, "alice", "p1"), null);
  const throwing = {
    getItem: () => {
      throw new Error("denied");
    },
    setItem: () => {
      throw new Error("denied");
    },
    removeItem: () => {
      throw new Error("denied");
    },
  };
  assert.equal(readRecoveryCopy(throwing, "alice", "p1"), null);
  assert.equal(
    writeRecoveryCopy(throwing, "alice", "p1", { text: "x" }),
    false,
  );
  assert.equal(clearRecoveryCopy(throwing, "alice", "p1"), false);
});
