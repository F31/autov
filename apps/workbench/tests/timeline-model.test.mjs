import test from "node:test";
import assert from "node:assert/strict";
import { buildTimelineRowsFromResolved } from "../src/timeline-model.mjs";

const time = (ticks) => ({ ticks, timebase_num: 1, timebase_den: 1 });

test("timeline view model consumes Host-resolved placements, gaps and track sources", () => {
  const model = buildTimelineRowsFromResolved({
    revision_id: "r7",
    total_duration: time(6),
    primary_scene_track: {
      id: "primary",
      placements: [
        {
          scene_id: "scene-1",
          start: time(0),
          end: time(3),
          duration: time(3),
          placement_index: 0,
        },
        {
          scene_id: "scene-2",
          start: time(4),
          end: time(6),
          duration: time(2),
          placement_index: 1,
        },
      ],
      gaps: [
        {
          after_scene: "scene-1",
          start: time(3),
          end: time(4),
          duration: time(1),
        },
      ],
    },
    tracks: [
      {
        id: "audio-1",
        kind: "audio",
        z_order: 1,
        muted: false,
        locked: false,
        clips: [
          {
            item_id: "clip-1",
            source: { kind: "asset", asset: { asset_id: "asset-audio" } },
            start: time(0),
            end: time(4),
            duration: time(4),
          },
        ],
      },
      {
        id: "overlay-1",
        kind: "overlay",
        z_order: -1,
        muted: false,
        locked: true,
        clips: [
          {
            item_id: "clip-2",
            source: { kind: "scene", scene_id: "scene-1" },
            start: time(1),
            end: time(2),
            duration: time(1),
          },
        ],
      },
    ],
  });
  assert.deepEqual(
    model.visualClips.map((clip) => [
      clip.kind,
      clip.label,
      clip.startSeconds,
      clip.durationSeconds,
    ]),
    [
      ["scene", "scene-1", 0, 3],
      ["gap", "gap-scene-1", 3, 1],
      ["scene", "scene-2", 4, 2],
    ],
  );
  assert.equal(model.rows[0].id, "overlay-1");
  assert.equal(model.rows[0].locked, true);
  assert.equal(model.rows[1].kind, "audio");
  assert.equal(model.rows[1].clips[0].label, "asset-audio");
  assert.equal(model.rows[1].clips[0].durationSeconds, 4);
});

test("timeline view model uses Host free placements without inventing tracks", () => {
  const model = buildTimelineRowsFromResolved({
    revision_id: "r7",
    total_duration: time(7),
    primary_scene_track: {
      id: "primary",
      placements: [
        {
          scene_id: "scene-1",
          start: time(2),
          end: time(7),
          duration: time(5),
          placement_index: 0,
        },
      ],
      gaps: [],
    },
    tracks: [],
  });
  assert.deepEqual(model.visualClips, [
    {
      id: "scene-1",
      kind: "scene",
      sceneId: "scene-1",
      label: "scene-1",
      startSeconds: 2,
      durationSeconds: 5,
    },
  ]);
  assert.equal(model.rows.length, 0);
});
