import test from "node:test";
import assert from "node:assert/strict";
import { selectionForCheckTarget, targetIdentity } from "../src/locate.mjs";

test("scene and layer check targets map to stable editor selections", () => {
  assert.deepEqual(
    selectionForCheckTarget({ kind: "scene", target: { scene_id: "scene-1" } }),
    { kind: "scene", sceneId: "scene-1" },
  );
  assert.deepEqual(
    selectionForCheckTarget({
      kind: "layer",
      target: { scene_id: "scene-1", layer_id: "layer-1" },
    }),
    { kind: "object", sceneId: "scene-1", objectId: "layer-1" },
  );
});

test("targets without editor objects or malformed targets do not change selection", () => {
  assert.equal(
    selectionForCheckTarget({ kind: "asset", target: { asset_id: "a1" } }),
    null,
  );
  assert.equal(
    selectionForCheckTarget({ kind: "layer", target: { scene_id: "s1" } }),
    null,
  );
  assert.equal(selectionForCheckTarget(null), null);
});

test("check targets expose stable ids for the issue list", () => {
  assert.deepEqual(
    targetIdentity({
      kind: "layer",
      target: { scene_id: "s1", layer_id: "layer-1" },
    }),
    { kind: "layer", id: "layer-1" },
  );
  assert.deepEqual(
    targetIdentity({ kind: "asset", target: { asset_id: "asset-1" } }),
    { kind: "asset", id: "asset-1" },
  );
  assert.deepEqual(
    targetIdentity({ kind: "draft", target: { draft_id: "d1" } }),
    { kind: "draft", id: "d1" },
  );
  assert.deepEqual(targetIdentity(null), { kind: "project", id: "" });
});
