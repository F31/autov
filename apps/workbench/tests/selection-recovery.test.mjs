import test from "node:test";
import assert from "node:assert/strict";
import { reconcileSelection } from "../src/selection-recovery.mjs";

const composition = {
  scenes: [
    { id: "scene-1", layers: [{ id: "layer-1" }] },
    { id: "scene-2", layers: [] },
  ],
  tracks: [{ id: "track-1", items: [{ id: "clip-1" }] }],
};

test("valid stable selection remains unchanged after revision load", () => {
  assert.deepEqual(
    reconcileSelection({ kind: "scene", sceneId: "scene-2" }, composition),
    {
      selection: { kind: "scene", sceneId: "scene-2" },
      changed: false,
      noticeKey: null,
    },
  );
  assert.deepEqual(
    reconcileSelection(
      { kind: "object", sceneId: "scene-1", objectId: "layer-1" },
      composition,
    ),
    {
      selection: { kind: "object", sceneId: "scene-1", objectId: "layer-1" },
      changed: false,
      noticeKey: null,
    },
  );
  assert.equal(
    reconcileSelection(
      { kind: "clip", trackId: "track-1", clipId: "clip-1" },
      composition,
    ).changed,
    false,
  );
});

test("missing object falls back to its scene and missing scene falls back to first scene", () => {
  assert.deepEqual(
    reconcileSelection(
      { kind: "object", sceneId: "scene-1", objectId: "gone" },
      composition,
    ),
    {
      selection: { kind: "scene", sceneId: "scene-1" },
      changed: true,
      noticeKey: "editor.targetMissing",
    },
  );
  assert.deepEqual(
    reconcileSelection({ kind: "scene", sceneId: "gone" }, composition),
    {
      selection: { kind: "scene", sceneId: "scene-1" },
      changed: true,
      noticeKey: "editor.targetMissing",
    },
  );
  assert.deepEqual(
    reconcileSelection(
      { kind: "object", sceneId: "gone", objectId: "layer-1" },
      composition,
    ),
    {
      selection: { kind: "scene", sceneId: "scene-1" },
      changed: true,
      noticeKey: "editor.targetMissing",
    },
  );
  assert.deepEqual(
    reconcileSelection(
      { kind: "object", sceneId: "scene-1", objectId: "gone" },
      { scenes: [] },
    ),
    {
      selection: { kind: "none" },
      changed: true,
      noticeKey: "editor.targetMissing",
    },
  );
});

test("missing clip falls back safely and never reuses an index", () => {
  assert.deepEqual(
    reconcileSelection(
      { kind: "clip", trackId: "track-1", clipId: "gone" },
      composition,
    ),
    {
      selection: { kind: "none" },
      changed: true,
      noticeKey: "editor.targetMissing",
    },
  );
  assert.deepEqual(
    reconcileSelection({ kind: "clip", trackId: "track-1" }, composition),
    {
      selection: { kind: "clip", trackId: "track-1" },
      changed: false,
      noticeKey: null,
    },
  );
});
