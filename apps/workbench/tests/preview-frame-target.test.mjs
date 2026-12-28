import test from "node:test";
import assert from "node:assert/strict";
import {
  PREVIEW_FRAME_MODES,
  resolvePreviewFrameTarget,
} from "../src/preview-frame-target.mjs";

const fps = { num: 30, den: 1 };
const layer = { id: "layer-1", content: { kind: "text", text: "title" } };
const composition = {
  scenes: [
    {
      id: "scene-1",
      duration: {
        kind: "fixed",
        duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
      },
      layers: [layer],
    },
    {
      id: "scene-2",
      duration: {
        kind: "fixed",
        duration: { ticks: 3, timebase_num: 1, timebase_den: 1 },
      },
      layers: [layer],
    },
  ],
  primary_scene_track: {
    placement: { mode: "sequential", ordered_refs: ["scene-1", "scene-2"] },
  },
};
const resolvedTimeline = {
  revision_id: "r7",
  total_duration: { ticks: 8, timebase_num: 1, timebase_den: 1 },
  primary_scene_track: {
    placements: [
      {
        scene_id: "scene-1",
        start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
        end: { ticks: 5, timebase_num: 1, timebase_den: 1 },
      },
      {
        scene_id: "scene-2",
        start: { ticks: 5, timebase_num: 1, timebase_den: 1 },
        end: { ticks: 8, timebase_num: 1, timebase_den: 1 },
      },
    ],
  },
};
const base = {
  revisionId: "r7",
  composition,
  scenes: composition.scenes,
  resolvedTimeline,
  playheadMs: 6250,
  fps,
};

test("preview frame strategy selects shot-start for storyboard and animation, playhead only for timeline", () => {
  for (const view of ["storyboard", "animation"]) {
    const target = resolvePreviewFrameTarget({
      ...base,
      view,
      selectedSceneId: "scene-2",
    });
    assert.equal(target.mode, PREVIEW_FRAME_MODES.SHOT_START, view);
    assert.equal(target.sceneId, "scene-2");
    assert.equal(target.frameIndex, 150, view);
    assert.equal(target.scene.id, "scene-2");
  }
  const timeline = resolvePreviewFrameTarget({
    ...base,
    view: "timeline",
    selectedSceneId: "scene-1",
  });
  assert.equal(timeline.mode, PREVIEW_FRAME_MODES.PLAYHEAD);
  assert.equal(timeline.sceneId, "scene-2");
  assert.equal(timeline.frameIndex, 187); // floor(6.25s * 30)
  assert.equal(timeline.scene.id, "scene-2");
  assert.equal(resolvePreviewFrameTarget({ ...base, view: "brief" }), null);
  assert.equal(
    resolvePreviewFrameTarget({
      ...base,
      view: "unknown",
      selectedSceneId: "scene-1",
    }),
    null,
  );
});

test("preview frame strategy falls back honestly on stale timeline and gaps", () => {
  const stale = resolvePreviewFrameTarget({
    ...base,
    view: "timeline",
    selectedSceneId: "scene-1",
    resolvedTimeline: { ...resolvedTimeline, revision_id: "old" },
  });
  assert.equal(stale.mode, PREVIEW_FRAME_MODES.SHOT_START);
  assert.equal(stale.frameIndex, 0);

  const gapped = {
    ...resolvedTimeline,
    primary_scene_track: {
      placements: [
        { ...resolvedTimeline.primary_scene_track.placements[0] },
        {
          ...resolvedTimeline.primary_scene_track.placements[1],
          start: { ticks: 6, timebase_num: 1, timebase_den: 1 },
          end: { ticks: 9, timebase_num: 1, timebase_den: 1 },
        },
      ],
    },
  };
  const inGap = resolvePreviewFrameTarget({
    ...base,
    view: "timeline",
    selectedSceneId: "scene-2",
    playheadMs: 5500,
    resolvedTimeline: gapped,
  });
  assert.equal(inGap.mode, PREVIEW_FRAME_MODES.SHOT_START);
  assert.equal(inGap.frameIndex, 150); // honest selected-shot start, not invented current frame
});

test("empty scenes resolve only for playhead mode and missing scenes return null", () => {
  const emptyComposition = {
    ...composition,
    scenes: [{ ...composition.scenes[0], layers: [] }],
    primary_scene_track: {
      placement: { mode: "sequential", ordered_refs: ["scene-1"] },
    },
  };
  const emptyResolved = {
    ...resolvedTimeline,
    primary_scene_track: {
      placements: [
        {
          scene_id: "scene-1",
          start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
          end: { ticks: 5, timebase_num: 1, timebase_den: 1 },
        },
      ],
    },
  };
  const baseEmpty = {
    ...base,
    composition: emptyComposition,
    scenes: emptyComposition.scenes,
    resolvedTimeline: emptyResolved,
    playheadMs: 2500,
  };
  assert.equal(
    resolvePreviewFrameTarget({
      ...baseEmpty,
      view: "animation",
      selectedSceneId: "scene-1",
    }),
    null,
  );
  const timeline = resolvePreviewFrameTarget({
    ...baseEmpty,
    view: "timeline",
    selectedSceneId: "scene-1",
  });
  assert.equal(timeline.mode, PREVIEW_FRAME_MODES.PLAYHEAD);
  assert.equal(timeline.frameIndex, 75);
  assert.equal(
    resolvePreviewFrameTarget({
      ...base,
      view: "storyboard",
      selectedSceneId: "missing",
    }),
    null,
  );
});
