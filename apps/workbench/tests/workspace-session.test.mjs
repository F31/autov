import test from "node:test";
import assert from "node:assert/strict";
import {
  workspaceSessionKey,
  sanitizeSelection,
  sanitizeEditorPosition,
  rememberProjectPosition,
  readProjectPosition,
  lastSessionProjectId,
  readWorkspaceSession,
} from "../src/workspace-session.mjs";

function memoryStorage() {
  const map = new Map();
  return {
    getItem: (key) => map.get(key) ?? null,
    setItem: (key, value) => map.set(key, value),
    removeItem: (key) => map.delete(key),
  };
}

test("workspace session stores only sanitized non-authoritative editor positions per workspace/actor", () => {
  const storage = memoryStorage();
  const view = sanitizeEditorPosition({
    view: "storyboard",
    selection: {
      kind: "object",
      sceneId: "scene-1",
      objectId: "layer-1",
      extra: "drop",
    },
    playheadMs: 1200,
    revision: "must-not-be-stored",
  });
  assert.deepEqual(view, {
    view: "storyboard",
    selection: { kind: "object", sceneId: "scene-1", objectId: "layer-1" },
    playheadMs: 1200,
  });
  assert.deepEqual(sanitizeSelection({ kind: "clip", trackId: "t1" }), {
    kind: "clip",
    trackId: "t1",
  });
  assert.deepEqual(sanitizeSelection({ kind: "object", sceneId: "s1" }), {
    kind: "none",
  });
  assert.equal(
    sanitizeEditorPosition({ view: "bad", playheadMs: -1 }).view,
    "brief",
  );
  rememberProjectPosition(storage, "ws1", "alice", "p1", view);
  assert.deepEqual(readProjectPosition(storage, "ws1", "alice", "p1"), view);
  assert.equal(readProjectPosition(storage, "ws2", "alice", "p1"), null);
  assert.equal(readProjectPosition(storage, "ws1", "bob", "p1"), null);
  assert.equal(lastSessionProjectId(storage, "ws1", "alice"), "p1");
  rememberProjectPosition(storage, "ws1", "alice", "p2", {
    view: "timeline",
    selection: { kind: "none" },
    playheadMs: 0,
  });
  assert.equal(lastSessionProjectId(storage, "ws1", "alice"), "p2");
  assert.equal(
    readProjectPosition(storage, "ws1", "alice", "p1").view,
    "storyboard",
  );
  const raw = storage.getItem(workspaceSessionKey("ws1", "alice"));
  assert.equal(raw.includes("must-not-be-stored"), false);
  assert.equal(raw.includes("revision"), false);
});

test("workspace session tolerates corrupt storage and prototype-like project ids", () => {
  const storage = memoryStorage();
  storage.setItem(workspaceSessionKey("ws1", "alice"), "{not-json");
  assert.deepEqual(readWorkspaceSession(storage, "ws1", "alice"), {
    lastProjectId: null,
    positions: {},
  });
  rememberProjectPosition(storage, "ws1", "alice", "__proto__", {
    view: "brief",
  });
  assert.equal(readProjectPosition(storage, "ws1", "alice", "__proto__"), null);
  assert.equal(lastSessionProjectId(storage, "ws1", "alice"), null);
});
