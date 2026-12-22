import test from "node:test";
import assert from "node:assert/strict";
import {
  requestAddImageLayer,
  requestAddAnimation,
  requestRemoveAnimation,
  requestAddRectLayer,
  requestAddScene,
  requestAddTextLayer,
  requestCommandsPreview,
  requestLayerOpacity,
  requestLayerTransform,
  requestRemoveLayer,
  requestRemoveScene,
  requestSceneDuration,
  requestSetPrimaryPlacement,
  requestSetLayerText,
  requestSetTrackItemTiming,
  requestSetTrackItemSourceRange,
  requestSetTrackFlags,
  requestAddTrack,
  requestRemoveTrack,
  requestAddTrackItem,
  requestRemoveTrackItem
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

test("animation preview builder emits a strictly ordered single-segment AddAnimation command", () => {
  const request = requestAddAnimation({
    ...common,
    sceneId: "scene-1",
    layerId: "layer-1",
    animationId: "animation-1",
    property: "opacity",
    seconds: "1.5",
    value: "0.25",
    startValue: 1
  });
  assert.equal(request.commands[0].command, "add_animation");
  assert.equal(request.commands[0].scene_id, "scene-1");
  assert.deepEqual(request.commands[0].animation, {
    id: "animation-1",
    target_id: "layer-1",
    property: "opacity",
    keyframes: [
      { time: { ticks: 0, timebase_num: 1, timebase_den: 1000 }, value: 1 },
      { time: { ticks: 1500, timebase_num: 1, timebase_den: 1000 }, value: 0.25 }
    ]
  });
  assert.throws(() => requestAddAnimation({
    ...common, sceneId: "scene-1", layerId: "layer-1", animationId: "a", property: "opacity",
    seconds: "0", value: "0.5", startValue: 1
  }), /positive/);
  assert.throws(() => requestAddAnimation({
    ...common, sceneId: "scene-1", layerId: "layer-1", animationId: "a", property: "opacity",
    seconds: "1", value: "2", startValue: 1
  }), /between 0 and 1/);
  assert.throws(() => requestAddAnimation({
    ...common, sceneId: "scene-1", layerId: "layer-1", animationId: "a", property: "scale_x",
    seconds: "1", value: "0", startValue: 1
  }), /positive/);
});

test("animation preview builder emits RemoveAnimation for a stable animation id", () => {
  const request = requestRemoveAnimation({
    ...common, sceneId: "scene-1", animationId: "animation-1"
  });
  assert.deepEqual(request.commands[0], {
    command: "remove_animation", scene_id: "scene-1", animation_id: "animation-1"
  });
  assert.throws(() => requestRemoveAnimation({ ...common, sceneId: "scene-1", animationId: " " }), /must not be empty/);
});

test("scene-scoped preview commands bind the real scene target for proposal scope", () => {
  const sceneTarget = [{ kind: "scene", scene_id: "scene-1" }];
  const requests = [
    requestSetLayerText({ ...common, sceneId: "scene-1", layerId: "layer-1", text: "txt" }),
    requestSceneDuration({
      ...common, sceneId: "scene-1", seconds: "2", previous: { timebase_num: 1, timebase_den: 1 }
    }),
    requestRemoveLayer({ ...common, sceneId: "scene-1", layerId: "layer-1" }),
    requestRemoveScene({ ...common, sceneId: "scene-1" }),
    requestLayerOpacity({ ...common, sceneId: "scene-1", layerId: "layer-1", opacity: "0.5" }),
    requestLayerTransform({
      ...common, sceneId: "scene-1", layerId: "layer-1",
      candidate: { x: "0", y: "0", scaleX: "1", scaleY: "1", rotation: "0" }
    }),
    requestAddAnimation({
      ...common, sceneId: "scene-1", layerId: "layer-1", animationId: "a1",
      property: "opacity", seconds: "1", value: "0.5", startValue: 1
    }),
    requestRemoveAnimation({ ...common, sceneId: "scene-1", animationId: "a1" })
  ];
  for (const request of requests) assert.deepEqual(request.targets, sceneTarget);
  assert.deepEqual(requestAddScene({ ...common, sceneId: "scene-new" }).targets, [{ kind: "project_root" }]);
  assert.deepEqual(requestCommandsPreview({ ...common, commands: [{ command: "add_scene" }] }).targets, [{ kind: "project_root" }]);
});

test("primary placement builder reorders only as a project-root preview command", () => {
  const placement = {
    mode: "sequential",
    ordered_refs: ["scene-2", "scene-1"],
    constraints: []
  };
  const request = requestSetPrimaryPlacement({ ...common, placement });
  assert.equal(request.commands[0].command, "set_primary_placement");
  assert.deepEqual(request.commands[0].placement, placement);
  assert.deepEqual(request.targets, [{ kind: "project_root" }]);
  assert.throws(() => requestSetPrimaryPlacement({ ...common, placement: { mode: "bad" } }), /sequential or free/);
});

test("add_scene builder can append the new stable scene to sequential primary placement", () => {
  const placement = {
    mode: "sequential",
    ordered_refs: ["scene-existing", "scene-new"],
    constraints: [{ kind: "gap", after_scene: "scene-existing", duration: { ticks: 1, timebase_num: 1, timebase_den: 1 } }]
  };
  const request = requestAddScene({ ...common, sceneId: "scene-new", placement });
  assert.equal(request.commands.length, 2);
  assert.equal(request.commands[0].command, "add_scene");
  assert.equal(request.commands[1].command, "set_primary_placement");
  assert.deepEqual(request.commands[1].placement, placement);
  assert.throws(() => requestAddScene({ ...common, sceneId: "scene-new", placement: { mode: "free" } }), /sequential/);
});

test("track item timing builder emits a project-root command with millisecond timebase", () => {
  const request = requestSetTrackItemTiming({
    ...common,
    trackId: "audio-1",
    itemId: "clip-1",
    startSeconds: "1.5",
    durationSeconds: "2.25"
  });
  assert.equal(request.commands.length, 1);
  assert.equal(request.commands[0].command, "set_track_item_timing");
  assert.equal(request.commands[0].track_id, "audio-1");
  assert.equal(request.commands[0].item_id, "clip-1");
  assert.deepEqual(request.commands[0].start, { ticks: 1500, timebase_num: 1, timebase_den: 1000 });
  assert.deepEqual(request.commands[0].duration, { ticks: 2250, timebase_num: 1, timebase_den: 1000 });
  assert.deepEqual(request.targets, [{ kind: "project_root" }]);
  assert.throws(() => requestSetTrackItemTiming({ ...common, trackId: "audio-1", itemId: "clip-1", startSeconds: "1", durationSeconds: "0" }), /duration must be positive/);
  assert.throws(() => requestSetTrackItemTiming({ ...common, trackId: "audio-1", itemId: "clip-1", startSeconds: "-1", durationSeconds: "1" }), /start must be non-negative/);
  assert.throws(() => requestSetTrackItemTiming({ ...common, trackId: "", itemId: "clip-1", startSeconds: "1", durationSeconds: "1" }), /track id/);
});

test("track item source range builder sets a half-open range or clears it with empty bounds", () => {
  const withRange = requestSetTrackItemSourceRange({
    ...common,
    trackId: "audio-1",
    itemId: "clip-1",
    startSeconds: "0.5",
    endSeconds: "2"
  });
  assert.equal(withRange.commands[0].command, "set_track_item_source_range");
  assert.deepEqual(withRange.commands[0].source_range, {
    start: { ticks: 500, timebase_num: 1, timebase_den: 1000 },
    end: { ticks: 2000, timebase_num: 1, timebase_den: 1000 }
  });
  assert.deepEqual(withRange.targets, [{ kind: "project_root" }]);
  const cleared = requestSetTrackItemSourceRange({ ...common, trackId: "audio-1", itemId: "clip-1", startSeconds: "", endSeconds: "" });
  assert.equal(cleared.commands[0].source_range, null);
  assert.throws(() => requestSetTrackItemSourceRange({ ...common, trackId: "audio-1", itemId: "clip-1", startSeconds: "0.5", endSeconds: "" }), /both start and end/);
  assert.throws(() => requestSetTrackItemSourceRange({ ...common, trackId: "audio-1", itemId: "clip-1", startSeconds: "2", endSeconds: "2" }), /end must be after start/);
  assert.throws(() => requestSetTrackItemSourceRange({ ...common, trackId: "audio-1", itemId: "clip-1", startSeconds: "-1", endSeconds: "2" }), /non-negative/);
});

test("track flags builder emits set_track_flags only with boolean values", () => {
  const request = requestSetTrackFlags({ ...common, trackId: "audio-1", muted: true, locked: false });
  assert.deepEqual(request.commands[0], {
    command: "set_track_flags",
    track_id: "audio-1",
    muted: true,
    locked: false
  });
  assert.deepEqual(request.targets, [{ kind: "project_root" }]);
  assert.throws(() => requestSetTrackFlags({ ...common, trackId: "", muted: true, locked: false }), /track id/);
  assert.throws(() => requestSetTrackFlags({ ...common, trackId: "audio-1", muted: "yes", locked: false }), /boolean/);
});

test("track add/remove builders emit project-root add_track and remove_track commands", () => {
  const track = { id: "track-1", kind: "caption", z_order: 1, muted: false, locked: false, items: [] };
  const add = requestAddTrack({ ...common, track });
  assert.deepEqual(add.commands[0], { command: "add_track", track });
  assert.deepEqual(add.targets, [{ kind: "project_root" }]);
  assert.throws(() => requestAddTrack({ ...common, track: { ...track, kind: "overlay" } }), /audio or caption/);
  assert.throws(() => requestAddTrack({ ...common, track: { ...track, items: [{ id: "x" }] } }), /starts empty/);
  const remove = requestRemoveTrack({ ...common, trackId: "track-1" });
  assert.deepEqual(remove.commands[0], { command: "remove_track", track_id: "track-1" });
  assert.throws(() => requestRemoveTrack({ ...common, trackId: "" }), /track id/);
});

test("track item binding builder validates asset refs and emits add_track_item", () => {
  const item = {
    id: "clip-1",
    source: { kind: "asset", asset: { asset_id: "asset-audio", content_hash: "hash-audio" } },
    start: { ticks: 0, timebase_num: 1, timebase_den: 1000 },
    duration: { ticks: 5000, timebase_num: 1, timebase_den: 1000 },
    source_range: null
  };
  const request = requestAddTrackItem({ ...common, trackId: "audio-1", item });
  assert.deepEqual(request.commands[0], { command: "add_track_item", track_id: "audio-1", item });
  assert.deepEqual(request.targets, [{ kind: "project_root" }]);
  assert.throws(() => requestAddTrackItem({ ...common, trackId: "audio-1", item: { ...item, source: { kind: "asset", asset: {} } } }), /asset_id and content_hash/);
  assert.throws(() => requestAddTrackItem({ ...common, trackId: "audio-1", item: { ...item, duration: { ticks: 0, timebase_num: 1, timebase_den: 1000 } } }), /positive duration/);
});

test("remove track item builder validates ids and emits remove_track_item", () => {
  const request = requestRemoveTrackItem({ ...common, trackId: "audio-1", itemId: "clip-1" });
  assert.deepEqual(request.commands[0], { command: "remove_track_item", track_id: "audio-1", item_id: "clip-1" });
  assert.deepEqual(request.targets, [{ kind: "project_root" }]);
  assert.throws(() => requestRemoveTrackItem({ ...common, trackId: "", itemId: "clip-1" }), /track id/);
  assert.throws(() => requestRemoveTrackItem({ ...common, trackId: "audio-1", itemId: "" }), /track item id/);
});
