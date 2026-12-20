import test from "node:test";
import assert from "node:assert/strict";
import { createDraftsController } from "../src/drafts-controller.mjs";

function makeDeps(overrides = {}) {
  const recovery = new Map();
  const calls = [];
  let nonce = 0;
  let hostDrafts = [];
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const bridge = {
    async listEditingDrafts() { return hostDrafts; },
    async saveDraft(request) {
      calls.push(request);
      if (overrides.saveFails) throw new Error("save failed");
      hostDrafts = [{
        draft_id: "draft-1",
        draft_seq: request.expectedSeq + 1,
        kind: "script",
        target: { kind: "project_root" },
        base_revision_id: request.baseRevisionId,
        payload: request.payload
      }];
    }
  };
  const controller = createDraftsController({
    bridge,
    actorId: "alice",
    storage: {},
    render: () => {},
    getContext: () => context,
    isCurrentResponse: (ctx, generation, projectId) =>
      ctx === context && ctx.generation === generation && ctx.projectId === projectId,
    requestNonce: () => `nonce-${++nonce}`,
    readRecoveryCopy: (_storage, _actor, projectId) => recovery.get(projectId) ?? null,
    writeRecoveryCopy: (_storage, _actor, projectId, value) => recovery.set(projectId, value),
    clearRecoveryCopy: (_storage, _actor, projectId) => recovery.delete(projectId)
  });
  return { controller, recovery, calls, context, setHostDrafts: (next) => { hostDrafts = next; } };
}

test("drafts controller backfills host draft, saves with expected seq and clears recovery", async () => {
  const { controller, recovery, calls, context, setHostDrafts } = makeDeps();
  setHostDrafts([{
    draft_id: "draft-old",
    draft_seq: 3,
    kind: "script",
    target: { kind: "project_root" },
    base_revision_id: "r6",
    payload: { text: "Host text" }
  }]);
  await controller.load();
  assert.equal(controller.text, "Host text");
  assert.equal(controller.saveState, "saved");
  assert.equal(controller.draftStale, true);
  controller.input("Edited text");
  assert.equal(controller.text, "Edited text");
  assert.equal(recovery.get("p1").text, "Edited text");
  assert.equal(recovery.get("p1").baseRevisionId, "r7");
  await controller.save();
  assert.equal(calls[0].kind, "script");
  assert.equal(calls[0].baseRevisionId, "r7");
  assert.equal(calls[0].expectedSeq, 3);
  assert.equal(calls[0].payload.text, "Edited text");
  assert.equal(calls[0].requestKey, "workbench-draft-nonce-1");
  assert.equal(controller.text, "");
  assert.equal(controller.saveState, "saved");
  assert.equal(controller.draftStale, false);
  assert.equal(recovery.has("p1"), false);
  assert.equal(controller.drafts[0].draft_seq, 4);
  controller.reset();
  context.projectId = "p2";
  context.revisionId = "r8";
  recovery.set("p2", { text: "Recovered locally", baseRevisionId: "r8", savedAtMs: 1 });
  setHostDrafts([]);
  await controller.load();
  assert.equal(controller.text, "Recovered locally");
  assert.equal(controller.recoveredNotice, true);
  controller.discardRecovery();
  assert.equal(recovery.has("p2"), false);
  assert.equal(controller.text, "");
  assert.equal(controller.recoveredNotice, false);
  assert.equal(controller.saveState, "idle");
});

test("drafts controller keeps input and recovery copy when Host save fails", async () => {
  const { controller, recovery, context, calls } = makeDeps({ saveFails: true });
  context.projectId = "p1";
  controller.input("Keep me");
  await controller.save();
  assert.equal(calls.length, 1);
  assert.equal(controller.saveState, "failed");
  assert.equal(controller.text, "Keep me");
  assert.equal(recovery.get("p1").text, "Keep me");
});
