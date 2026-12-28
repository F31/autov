import test from "node:test";
import assert from "node:assert/strict";
import { createTimelineController } from "../src/timeline-controller.mjs";

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

test("timeline controller loads by project revision, ignores stale responses and can retry", async () => {
  let context = { projectId: "p1", revisionId: "r7" };
  const requests = [];
  const bridge = {
    resolveTimeline(args) {
      return new Promise((resolve, reject) =>
        requests.push({ args, resolve, reject }),
      );
    },
  };
  let renders = 0;
  const controller = createTimelineController({
    bridge,
    actorId: "alice",
    render: () => {
      renders += 1;
    },
    getContext: () => context,
  });
  controller.ensure(context);
  assert.equal(controller.state, "loading");
  await tick();
  assert.equal(requests.length, 1);
  assert.deepEqual(requests[0].args, {
    actorId: "alice",
    projectId: "p1",
    revisionId: "r7",
  });
  controller.ensure(context);
  await tick();
  assert.equal(requests.length, 1);
  requests[0].resolve({
    revision_id: "r7",
    total_duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
    primary_scene_track: {},
    tracks: [],
  });
  await tick();
  assert.equal(controller.state, "ready");
  assert.equal(controller.resolved.revision_id, "r7");
  assert.ok(renders > 0);

  context = { projectId: "p1", revisionId: "r8" };
  controller.ensure(context);
  await tick();
  assert.equal(requests.length, 2);
  assert.equal(controller.state, "loading");
  assert.equal(controller.resolved, null);
  context = { projectId: "p1", revisionId: "r9" };
  controller.ensure(context);
  await tick();
  assert.equal(requests.length, 3);
  requests[1].resolve({
    revision_id: "r8",
    total_duration: { ticks: 6, timebase_num: 1, timebase_den: 1 },
    primary_scene_track: {},
    tracks: [],
  });
  await tick();
  assert.equal(controller.state, "loading");
  assert.equal(controller.resolved, null);
  requests[2].resolve({
    revision_id: "r9",
    total_duration: { ticks: 7, timebase_num: 1, timebase_den: 1 },
    primary_scene_track: {},
    tracks: [],
  });
  await tick();
  assert.equal(controller.state, "ready");
  assert.equal(controller.resolved.revision_id, "r9");

  context = { projectId: "p1", revisionId: "r10" };
  controller.ensure(context);
  await tick();
  assert.equal(requests.length, 4);
  requests[3].reject({ code: "io" });
  await tick();
  assert.equal(controller.state, "error");
  assert.equal(controller.errorKey, "errors.generic");
  controller.ensure(context);
  await tick();
  assert.equal(requests.length, 4);
  controller.reload(context);
  await tick();
  assert.equal(requests.length, 5);
  requests[4].resolve({
    revision_id: "r10",
    total_duration: { ticks: 8, timebase_num: 1, timebase_den: 1 },
    primary_scene_track: {},
    tracks: [],
  });
  await tick();
  assert.equal(controller.state, "ready");
  assert.equal(controller.resolved.revision_id, "r10");
  controller.reset();
  assert.equal(controller.state, "idle");
  assert.equal(controller.resolved, null);
});
