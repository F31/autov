import test from "node:test";
import assert from "node:assert/strict";
import { inverseTimelineCommands } from "../src/history-commands.mjs";

const rt = (ticks, den = 1) => ({ ticks, timebase_num: 1, timebase_den: den });

function composition() {
  const item = {
    id: "clip-1",
    source: { kind: "scene", scene_id: "scene-1" },
    start: rt(1500, 1000),
    duration: rt(2250, 1000),
    source_range: { start: rt(250, 1000), end: rt(1750, 1000) }
  };
  return {
    tracks: [{
      id: "audio-1",
      kind: "audio",
      z_order: 0,
      muted: true,
      locked: false,
      items: [item]
    }]
  };
}

test("inverseTimelineCommands restores prior timing, source range and flags", () => {
  const comp = composition();
  assert.deepEqual(inverseTimelineCommands([{
    command: "set_track_item_timing", track_id: "audio-1", item_id: "clip-1",
    start: rt(2000, 1000), duration: rt(2250, 1000)
  }], comp), [{
    command: "set_track_item_timing", track_id: "audio-1", item_id: "clip-1",
    start: rt(1500, 1000), duration: rt(2250, 1000)
  }]);
  assert.deepEqual(inverseTimelineCommands([{
    command: "set_track_item_source_range", track_id: "audio-1", item_id: "clip-1",
    source_range: { start: rt(0, 1000), end: rt(1000, 1000) }
  }], comp)[0].source_range, { start: rt(250, 1000), end: rt(1750, 1000) });
  const cleared = composition();
  cleared.tracks[0].items[0].source_range = null;
  assert.deepEqual(inverseTimelineCommands([{
    command: "set_track_item_source_range", track_id: "audio-1", item_id: "clip-1",
    source_range: { start: rt(0, 1000), end: rt(1000, 1000) }
  }], cleared)[0].source_range, null);
  assert.deepEqual(inverseTimelineCommands([{
    command: "set_track_flags", track_id: "audio-1", muted: false, locked: true
  }], comp), [{ command: "set_track_flags", track_id: "audio-1", muted: true, locked: false }]);
});

test("inverseTimelineCommands reverses add/remove track and track item commands", () => {
  const comp = composition();
  assert.deepEqual(inverseTimelineCommands([{ command: "add_track", track: { id: "caption-1" } }], comp), [
    { command: "remove_track", track_id: "caption-1" }
  ]);
  assert.deepEqual(inverseTimelineCommands([{ command: "remove_track", track_id: "audio-1" }], comp), [
    { command: "add_track", track: comp.tracks[0] }
  ]);
  assert.deepEqual(inverseTimelineCommands([{
    command: "add_track_item", track_id: "audio-1", item: { id: "clip-2" }
  }], comp), [{ command: "remove_track_item", track_id: "audio-1", item_id: "clip-2" }]);
  assert.deepEqual(inverseTimelineCommands([{
    command: "remove_track_item", track_id: "audio-1", item_id: "clip-1"
  }], comp), [{ command: "add_track_item", track_id: "audio-1", item: comp.tracks[0].items[0] }]);
});

test("inverseTimelineCommands refuses unsupported, multi-command or missing-target edits", () => {
  const comp = composition();
  assert.equal(inverseTimelineCommands([{ command: "set_layer_text" }], comp), null);
  assert.equal(inverseTimelineCommands([], comp), null);
  assert.equal(inverseTimelineCommands([
    { command: "add_track", track: { id: "a" } },
    { command: "add_track", track: { id: "b" } }
  ], comp), null);
  assert.equal(inverseTimelineCommands([{
    command: "set_track_item_timing", track_id: "missing", item_id: "clip-1",
    start: rt(0), duration: rt(1)
  }], comp), null);
  assert.equal(inverseTimelineCommands([{ command: "remove_track", track_id: "missing" }], comp), null);
  assert.equal(inverseTimelineCommands([{
    command: "set_track_flags", track_id: "missing", muted: false, locked: false
  }], comp), null);
});
