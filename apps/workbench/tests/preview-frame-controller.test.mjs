import test from "node:test";
import assert from "node:assert/strict";
import { createPreviewFrameController } from "../src/preview-frame-controller.mjs";

const HASH = "d".repeat(64);
const FONTS = [
  {
    family: "Noto Sans SC",
    path: "C:/fonts/NotoSansSC.ttf",
    sha256: "e".repeat(64),
  },
];
const FPS = { num: 30, den: 1 };
const mediaUrl = (hash) =>
  hash === HASH ? `autov-media://localhost/${hash}` : null;

function makeController(overrides = {}) {
  let context = { projectId: "p1" };
  const controller = createPreviewFrameController({
    bridge: {
      async previewFrame() {
        throw new Error("previewFrame should not be called");
      },
      async getJobResult() {
        throw new Error("getJobResult should not be called");
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    getFonts: () => FONTS,
    requestNonce: () => "nonce-1",
    mediaUrl,
    sleep: async () => {},
    ...overrides,
  });
  return {
    controller,
    setContext: (next) => {
      context = next;
    },
  };
}

async function waitForEntry(
  controller,
  query = { revisionId: "r7", frameIndex: 0, fps: FPS },
) {
  for (let attempt = 0; attempt < 50; attempt += 1) {
    const entry = controller.entryFor(query);
    if (entry && entry.state !== "loading") return entry;
    await new Promise((resolve) => setTimeout(resolve, 0));
  }
  throw new Error("preview frame controller did not settle");
}

test("preview frame controller reports unsupported bridges and missing fonts without calling Host", async () => {
  const { controller } = makeController({ bridge: {} });
  let renders = 0;
  const unsupported = makeController({
    bridge: {},
    render: () => {
      renders += 1;
    },
  });
  const pending = unsupported.controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  assert.equal(pending.state, "loading");
  const failed = await waitForEntry(unsupported.controller);
  assert.equal(failed.state, "failed");
  assert.equal(failed.reason, "unsupported");
  assert.ok(renders >= 1);
  assert.equal(
    unsupported.controller.ensure({
      projectId: "",
      revisionId: "r7",
      frameIndex: 0,
      fps: FPS,
    }),
    null,
  );
  assert.equal(
    unsupported.controller.ensure({
      projectId: "p1",
      revisionId: "r7",
      frameIndex: -1,
      fps: FPS,
    }),
    null,
  );
  assert.equal(
    unsupported.controller.entryFor({
      revisionId: "r7",
      frameIndex: -1,
      fps: FPS,
    }),
    null,
  );

  const noFonts = makeController({ getFonts: () => [] });
  noFonts.controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  const fontEntry = await waitForEntry(noFonts.controller);
  assert.equal(fontEntry.state, "failed");
  assert.equal(fontEntry.reason, "fonts");
  assert.equal(controller.size, 0);
});

test("preview frame controller requests one frame, polls the job and caches the ready media URL", async () => {
  const previewCalls = [];
  let resultCalls = 0;
  const { controller } = makeController({
    bridge: {
      async previewFrame(request) {
        previewCalls.push(request);
        return {
          plan_id: "plan-1",
          frame_index: request.frameIndex,
          job: { job_id: "job-1", state: "queued" },
          created: true,
        };
      },
      async getJobResult({ jobId }) {
        resultCalls += 1;
        if (resultCalls === 1) {
          return { job: { job_id: jobId, state: "running" }, artifacts: [] };
        }
        return {
          job: { job_id: jobId, state: "succeeded" },
          artifacts: [
            {
              artifact: {
                artifact_id: "art-1",
                content_hash: HASH,
                media_type: "image/png",
                kind: "preview_frame",
              },
              path: "C:/workspace/artifacts/preview.png",
            },
          ],
        };
      },
    },
  });
  const first = controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 150,
    fps: FPS,
  });
  const second = controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 150,
    fps: FPS,
  });
  assert.equal(first, second);
  const entry = await waitForEntry(controller, {
    revisionId: "r7",
    frameIndex: 150,
    fps: FPS,
  });
  assert.equal(entry.state, "ready");
  assert.equal(entry.url, `autov-media://localhost/${HASH}`);
  assert.equal(entry.contentHash, HASH);
  assert.equal(entry.artifactId, "art-1");
  assert.equal(entry.planId, "plan-1");
  assert.equal(entry.jobId, "job-1");
  assert.equal(previewCalls.length, 1);
  assert.equal(resultCalls, 2);
  assert.equal(previewCalls[0].actorId, "alice");
  assert.equal(previewCalls[0].projectId, "p1");
  assert.equal(previewCalls[0].revisionId, "r7");
  assert.equal(previewCalls[0].frameIndex, 150);
  assert.deepEqual(previewCalls[0].fps, FPS);
  assert.deepEqual(previewCalls[0].fonts, FONTS);
  assert.equal(previewCalls[0].requestKey, "preview-r7-150-30x1-nonce-1");
  // Cache hit: a later ensure for the same key issues no further Host calls.
  const cached = controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 150,
    fps: FPS,
  });
  assert.equal(cached, entry);
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(previewCalls.length, 1);
  assert.equal(resultCalls, 2);
  // A different frame index or fps is a separate cache entry.
  assert.equal(
    controller.entryFor({ revisionId: "r7", frameIndex: 180, fps: FPS }),
    null,
  );
  assert.equal(
    controller.entryFor({
      revisionId: "r7",
      frameIndex: 150,
      fps: { num: 24, den: 1 },
    }),
    null,
  );
});

test("preview frame controller falls back on failed jobs, missing artifacts and unusable media URLs", async () => {
  const failingBridge = (getJobResult) => ({
    async previewFrame() {
      return {
        plan_id: "plan-1",
        frame_index: 0,
        job: { job_id: "job-1", state: "queued" },
        created: true,
      };
    },
    getJobResult,
  });
  const failedJob = makeController({
    bridge: failingBridge(async () => ({
      job: { job_id: "job-1", state: "failed" },
      artifacts: [],
    })),
  });
  failedJob.controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  const failedEntry = await waitForEntry(failedJob.controller);
  assert.equal(failedEntry.state, "failed");
  assert.equal(failedEntry.reason, "job");

  const missingArtifact = makeController({
    bridge: failingBridge(async () => ({
      job: { job_id: "job-1", state: "succeeded" },
      artifacts: [],
    })),
  });
  missingArtifact.controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  const artifactEntry = await waitForEntry(missingArtifact.controller);
  assert.equal(artifactEntry.state, "failed");
  assert.equal(artifactEntry.reason, "artifact");

  const unusableMedia = makeController({
    bridge: failingBridge(async () => ({
      job: { job_id: "job-1", state: "succeeded" },
      artifacts: [
        {
          artifact: {
            artifact_id: "art-1",
            content_hash: "not-a-hash",
            media_type: "image/png",
            kind: "preview_frame",
          },
        },
      ],
    })),
  });
  unusableMedia.controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  const mediaEntry = await waitForEntry(unusableMedia.controller);
  assert.equal(mediaEntry.state, "failed");
  assert.equal(mediaEntry.reason, "media");
  assert.equal(mediaEntry.url, null);
});

test("preview frame controller records request and job errors as structured fallbacks", async () => {
  const requestError = new Error("preview frame rejected");
  requestError.code = "InvalidInput";
  const requestFailed = makeController({
    bridge: {
      async previewFrame() {
        throw requestError;
      },
      async getJobResult() {
        throw new Error("unreachable");
      },
    },
  });
  requestFailed.controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  const requestEntry = await waitForEntry(requestFailed.controller);
  assert.equal(requestEntry.state, "failed");
  assert.equal(requestEntry.reason, "request");
  assert.equal(requestEntry.detail, "InvalidInput");

  const jobFailed = makeController({
    bridge: {
      async previewFrame() {
        return {
          plan_id: "plan-1",
          job: { job_id: "job-1", state: "running" },
          created: true,
        };
      },
      async getJobResult() {
        throw new Error("host unavailable");
      },
    },
  });
  jobFailed.controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  const jobEntry = await waitForEntry(jobFailed.controller);
  assert.equal(jobEntry.state, "failed");
  assert.equal(jobEntry.reason, "job");
});

test("preview frame controller times out while a job keeps running", async () => {
  let clock = 0;
  let resultCalls = 0;
  const cancelled = [];
  const { controller } = makeController({
    bridge: {
      async previewFrame() {
        return {
          plan_id: "plan-1",
          job: { job_id: "job-1", state: "running" },
          created: true,
        };
      },
      async getJobResult() {
        resultCalls += 1;
        return { job: { job_id: "job-1", state: "running" }, artifacts: [] };
      },
      async cancelJob({ jobId }) {
        cancelled.push(jobId);
      },
    },
    now: () => clock,
    sleep: async (ms) => {
      clock += ms;
    },
    pollIntervalMs: 100,
    timeoutMs: 250,
    maxPolls: 10,
  });
  controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  const entry = await waitForEntry(controller);
  assert.equal(entry.state, "timeout");
  assert.equal(entry.reason, "timeout");
  assert.equal(resultCalls, 4);
  assert.deepEqual(cancelled, ["job-1"]);
});

test("preview frame controller retries a failed frame and drops stale responses after reset or project switch", async () => {
  let attempts = 0;
  const retryHarness = makeController({
    bridge: {
      async previewFrame(request) {
        attempts += 1;
        if (attempts === 1) throw new Error("transient failure");
        return {
          plan_id: "plan-1",
          frame_index: request.frameIndex,
          job: { job_id: "job-1", state: "queued" },
          created: true,
        };
      },
      async getJobResult() {
        return {
          job: { job_id: "job-1", state: "succeeded" },
          artifacts: [
            {
              artifact: {
                artifact_id: "art-1",
                content_hash: HASH,
                media_type: "image/png",
                kind: "preview_frame",
              },
            },
          ],
        };
      },
    },
  });
  retryHarness.controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  const firstFailure = await waitForEntry(retryHarness.controller);
  assert.equal(firstFailure.state, "failed");
  const retried = retryHarness.controller.retry({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  assert.equal(retried.state, "loading");
  const ready = await waitForEntry(retryHarness.controller);
  assert.equal(ready.state, "ready");
  assert.equal(attempts, 2);
  // Retrying an already ready entry returns the cached entry without a call.
  const same = retryHarness.controller.retry({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  assert.equal(same, ready);
  assert.equal(attempts, 2);

  let resolveStarted;
  let renders = 0;
  const resetCancelled = [];
  const stale = makeController({
    render: () => {
      renders += 1;
    },
    bridge: {
      previewFrame: () =>
        new Promise((resolve) => {
          resolveStarted = resolve;
        }),
      async getJobResult() {
        return { job: { job_id: "job-1", state: "succeeded" }, artifacts: [] };
      },
      async cancelJob({ jobId }) {
        resetCancelled.push(jobId);
      },
    },
  });
  stale.controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  await Promise.resolve();
  assert.equal(typeof resolveStarted, "function");
  stale.controller.reset();
  resolveStarted({
    plan_id: "plan-1",
    job: { job_id: "job-1", state: "queued" },
    created: true,
  });
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(stale.controller.size, 0);
  assert.equal(renders, 0);
  assert.deepEqual(resetCancelled, ["job-1"]);

  let resolveLate;
  let lateRenders = 0;
  const switchCancelled = [];
  const switched = makeController({
    render: () => {
      lateRenders += 1;
    },
    bridge: {
      previewFrame: () =>
        new Promise((resolve) => {
          resolveLate = resolve;
        }),
      async getJobResult() {
        return { job: { job_id: "job-1", state: "succeeded" }, artifacts: [] };
      },
      async cancelJob({ jobId }) {
        switchCancelled.push(jobId);
      },
    },
  });
  switched.controller.ensure({
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 0,
    fps: FPS,
  });
  await Promise.resolve();
  assert.equal(typeof resolveLate, "function");
  switched.setContext({ projectId: "p2" });
  resolveLate({
    plan_id: "plan-1",
    job: { job_id: "job-1", state: "queued" },
    created: true,
  });
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(lateRenders, 0);
  assert.deepEqual(switchCancelled, ["job-1"]);
  assert.equal(
    switched.controller.entryFor({ revisionId: "r7", frameIndex: 0, fps: FPS })
      .state,
    "loading",
  );
});

test("preview frame media load errors drop the ready cache once, then fail visibly until retry/load", async () => {
  let attempts = 0;
  const { controller } = makeController({
    bridge: {
      async previewFrame() {
        attempts += 1;
        return {
          plan_id: "plan-1",
          job: { job_id: "job-1", state: "queued" },
          created: true,
        };
      },
      async getJobResult() {
        return {
          job: { job_id: "job-1", state: "succeeded" },
          artifacts: [
            {
              artifact: {
                artifact_id: "art-1",
                content_hash: HASH,
                media_type: "image/png",
                kind: "preview_frame",
              },
            },
          ],
        };
      },
    },
  });
  const query = { projectId: "p1", revisionId: "r7", frameIndex: 0, fps: FPS };
  controller.ensure(query);
  const ready = await waitForEntry(controller);
  assert.equal(ready.state, "ready");
  assert.equal(attempts, 1);

  const recovering = controller.reportMediaError(query);
  assert.equal(recovering.state, "loading");
  const readyAgain = await waitForEntry(controller);
  assert.equal(readyAgain.state, "ready");
  assert.equal(attempts, 2);

  // A successful load clears the one-retry guard, so a later GC error can
  // recover again.
  assert.equal(controller.reportMediaLoad(query), true);
  assert.equal(controller.reportMediaError(query).state, "loading");
  assert.equal((await waitForEntry(controller)).state, "ready");
  assert.equal(attempts, 3);

  // A second failed image load before the load event becomes visible fallback,
  // without an infinite automatic request loop.
  assert.equal(controller.reportMediaError(query), null);
  const failed = controller.entryFor(query);
  assert.equal(failed.state, "failed");
  assert.equal(failed.reason, "media");
  assert.equal(attempts, 3);

  const retried = controller.retry(query);
  assert.equal(retried.state, "loading");
  const recovered = await waitForEntry(controller);
  assert.equal(recovered.state, "ready");
  assert.equal(attempts, 4);
  assert.equal(controller.invalidateReady(), true);
  assert.equal(controller.entryFor(query), null);
  controller.ensure(query);
  assert.equal((await waitForEntry(controller)).state, "ready");
  assert.equal(attempts, 5);
});
