import test from "node:test";
import assert from "node:assert/strict";
import {
  requestAddImageLayer,
  requestAddRectLayer,
  requestAddScene,
  requestAddTextLayer,
  requestCommandsPreview,
  requestLayerOpacity,
  requestLayerTransform,
  requestRemoveLayer,
  requestRemoveScene,
  requestSceneDuration,
  requestSetLayerText
} from "../src/preview-requests.mjs";

const common = { actorId: "alice", projectId: "p1", baseRevisionId: "r7" };

test("preview request builders translate scene/layer intents to Host commands", () => {
  const addScene = requestAddScene({ ...common, sceneId: "scene-new" });
  assert.equal(addScene.commands[0].command, "add_scene");
  assert.deepEqual(addScene.commands[0].duration, { ticks: 5, timebase_num: 1, timebase_den: 1 });
  assert.equal(addScene.targets[0].kind, "project_root");
  const text = requestAddTextLayer({ ...common, sceneId: "scene-1", layerId: "layer-new", text: "Hello" });
  assert.equal(text.commands[0].layer.content.kind, "text");
  assert.equal(text.commands[0].layer.content.text, "Hello");
  assert.equal(text.commands[0].layer.content.font_size, 42);
  const rect = requestAddRectLayer({ ...common, sceneId: "scene-1", layerId: "layer-rect" });
  assert.equal(rect.commands[0].layer.content.kind, "rect");
  assert.equal(rect.commands[0].layer.content.corner_radius, 12);
  const image = requestAddImageLayer({
    ...common, sceneId: "scene-1", layerId: "layer-image",
    reference: { asset_id: "asset-1", content_hash: "hash-1" }
  });
  assert.deepEqual(image.commands[0].layer.content.asset, { asset_id: "asset-1", content_hash: "hash-1" });
  assert.equal(requestRemoveLayer({ ...common, sceneId: "scene-1", layerId: "layer-1" }).commands[0].command, "remove_layer");
  assert.equal(requestRemoveScene({ ...common, sceneId: "scene-1" }).commands[0].command, "remove_scene");
});

test("preview request builders validate values and compute rational ticks", () => {
  const text = requestSetLayerText({ ...common, sceneId: "scene-1", layerId: "layer-1", text: "Real text" });
  assert.equal(text.commands[0].text, "Real text");
  assert.throws(() => requestSetLayerText({ ...common, sceneId: "scene-1", layerId: "layer-1", text: "  " }), /must not be empty/);
  const duration = requestSceneDuration({
    ...common, sceneId: "scene-1", seconds: "2.5",
    previous: { timebase_num: 1, timebase_den: 1000 }
  });
  assert.equal(duration.commands[0].duration.ticks, 2500);
  assert.equal(duration.commands[0].duration.timebase_den, 1000);
  assert.throws(() => requestSceneDuration({ ...common, sceneId: "scene-1", seconds: 0, previous: { timebase_num: 1, timebase_den: 1 } }), /positive/);
  const opacity = requestLayerOpacity({ ...common, sceneId: "scene-1", layerId: "layer-1", opacity: "0.5" });
  assert.equal(opacity.commands[0].opacity, 0.5);
  assert.throws(() => requestLayerOpacity({ ...common, sceneId: "scene-1", layerId: "layer-1", opacity: "1.5" }), /between 0 and 1/);
  const transform = requestLayerTransform({
    ...common, sceneId: "scene-1", layerId: "layer-1",
    candidate: { x: "9", y: "2", scaleX: "1", scaleY: "1", rotation: "0" }
  });
  assert.equal(transform.commands[0].transform.x, 9);
  assert.throws(() => requestLayerTransform({
    ...common, sceneId: "scene-1", layerId: "layer-1",
    candidate: { x: "0", y: "0", scaleX: "0", scaleY: "1", rotation: "0" }
  }), /invalid/);
  assert.throws(() => requestCommandsPreview({ ...common, commands: [] }), /non-empty array/);
});
