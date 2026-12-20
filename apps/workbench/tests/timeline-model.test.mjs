import test from "node:test";
import assert from "node:assert/strict";
import { buildTimelineRows } from "../src/timeline-model.mjs";

const rational = (ticks) => ({ ticks, timebase_num: 1, timebase_den: 1 });

test("timeline model projects sequential placement gaps and real track sources", () => {
  const model = buildTimelineRows({
    scenes: [
      { id: "scene-1", duration: { kind: "fixed", duration: rational(3) } },
      { id: "scene-2", duration: { kind: "fixed", duration: rational(2) } }
    ],
    primary_scene_track: {
      id: "primary",
      placement: {
        mode: "sequential",
        ordered_refs: ["scene-1", "scene-2"],
        constraints: [{ kind: "gap", after_scene: "scene-1", duration: rational(1) }]
      }
    },
    tracks: [{
      id: "audio-1",
      kind: "audio",
      z_order: 1,
      items: [{
        id: "clip-1",
        source: { kind: "asset", asset: { asset_id: "asset-audio" } },
        start: rational(0),
        duration: rational(4)
      }]
    }, {
      id: "overlay-1",
      kind: "overlay",
      z_order: -1,
      locked: true,
      items: [{ id: "clip-2", source: { kind: "scene", scene_id: "scene-1" }, start: rational(1), duration: rational(1) }]
    }]
  });
  assert.deepEqual(model.visualClips.map((clip) => [clip.kind, clip.label, clip.startSeconds, clip.durationSeconds]), [
    ["scene", "scene-1", 0, 3],
    ["gap", "gap-scene-1", 3, 1],
    ["scene", "scene-2", 4, 2]
  ]);
  assert.equal(model.rows[0].id, "overlay-1");
  assert.equal(model.rows[0].locked, true);
  assert.equal(model.rows[1].kind, "audio");
  assert.equal(model.rows[1].clips[0].label, "asset-audio");
  assert.equal(model.rows[1].clips[0].durationSeconds, 4);
});

test("timeline model honours explicit free placement and does not invent tracks", () => {
  const model = buildTimelineRows({
    scenes: [{ id: "scene-1" }],
    primary_scene_track: {
      id: "primary",
      placement: {
        mode: "free",
        explicit_placements: [{ track_item_id: "item-1", scene_id: "scene-1", start: rational(2), duration: rational(5) }]
      }
    },
    tracks: []
  });
  assert.deepEqual(model.visualClips[0], {
    id: "item-1", kind: "scene", sceneId: "scene-1", label: "scene-1", startSeconds: 2, durationSeconds: 5
  });
  assert.equal(model.rows.length, 0);
});
