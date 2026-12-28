import test from "node:test";
import assert from "node:assert/strict";
import { createPlaybackController } from "../src/playback-controller.mjs";

test("playback controller ticks transport refs, stops at end and restarts from zero", () => {
  let playhead = 0;
  let rendered = 0;
  let timerFn = null;
  let intervalMs = null;
  const controller = createPlaybackController({
    getPlayheadMs: () => playhead,
    setPlayheadMs: (value) => {
      playhead = value;
    },
    copy: (key, params) => `${key}:${params.current}/${params.total}`,
    render: () => {
      rendered += 1;
    },
    setIntervalImpl: (fn, ms) => {
      timerFn = fn;
      intervalMs = ms;
      return 42;
    },
    clearIntervalImpl: () => {
      timerFn = null;
    },
  });
  const timecode = { textContent: "" };
  const scrub = { value: "0" };
  controller.setRefs({ totalMs: 500, timecode, scrub });
  controller.toggle();
  assert.equal(controller.isPlaying, true);
  assert.equal(rendered, 1);
  assert.equal(intervalMs, 250);
  timerFn();
  assert.equal(playhead, 250);
  assert.equal(scrub.value, "0.25");
  assert.equal(timecode.textContent, "00:00.2 / 00:00.5");
  assert.equal(rendered, 1);
  timerFn();
  assert.equal(playhead, 500);
  assert.equal(controller.isPlaying, false);
  assert.equal(rendered, 2);
  assert.equal(timerFn, null);
  controller.toggle();
  assert.equal(playhead, 0);
  assert.equal(controller.isPlaying, true);
  controller.reset();
  assert.equal(controller.isPlaying, false);
  assert.equal(timerFn, null);
});

test("playback ticks move timeline playhead refs without rebuilding the DOM", () => {
  let playhead = 0;
  let rendered = 0;
  let timerFn = null;
  const controller = createPlaybackController({
    getPlayheadMs: () => playhead,
    setPlayheadMs: (value) => {
      playhead = value;
    },
    copy: (key, params) => `${key}:${params.current}/${params.total}`,
    render: () => {
      rendered += 1;
    },
    setIntervalImpl: (fn) => {
      timerFn = fn;
      return 7;
    },
    clearIntervalImpl: () => {
      timerFn = null;
    },
  });
  const moves = [];
  const playheadRef = {
    setAttribute(name, value) {
      moves.push([name, value]);
    },
  };
  controller.setRefs({
    totalMs: 5000,
    playheadSpanMs: 10000,
    playheads: [playheadRef],
    timecode: { textContent: "" },
    scrub: { value: "0" },
  });
  controller.toggle();
  timerFn();
  assert.equal(playhead, 250);
  assert.equal(rendered, 1);
  assert.equal(moves.at(-1)[0], "style");
  assert.equal(moves.at(-1)[1], "left:2.500%;width:2px");
});
