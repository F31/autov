import test from "node:test";
import assert from "node:assert/strict";
import { createDraftsController } from "../src/drafts-controller.mjs";

function makeDeps(overrides = {}) {
  const recovery = new Map();
  const calls = [];
  let nonce = 0;
  let timerId = 0;
  const timers = new Map();
  let hostDrafts = [];
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const bridge = {
    async listEditingDrafts() {
      return hostDrafts;
    },
    async saveDraft(request) {
      calls.push(request);
      if (overrides.saveFails)
        throw overrides.saveError ?? new Error("save failed");
      hostDrafts = [
        {
          draft_id: "draft-1",
          draft_seq: request.expectedSeq + 1,
          kind: "script",
          target: { kind: "project_root" },
          base_revision_id: request.baseRevisionId,
          payload: request.payload,
        },
      ];
      if (overrides.savePersistsThenFails)
        throw overrides.saveError ?? new Error("response lost");
    },
  };
  const controller = createDraftsController({
    bridge,
    actorId: "alice",
    storage: {},
    render: () => {},
    getContext: () => context,
    isCurrentResponse: (ctx, generation, projectId) =>
      ctx === context &&
      ctx.generation === generation &&
      ctx.projectId === projectId,
    requestNonce: () => `nonce-${++nonce}`,
    readRecoveryCopy: (_storage, _actor, projectId) =>
      recovery.get(projectId) ?? null,
    writeRecoveryCopy: (_storage, _actor, projectId, value) =>
      recovery.set(projectId, value),
    clearRecoveryCopy: (_storage, _actor, projectId) =>
      recovery.delete(projectId),
    schedule: (fn) => {
      timerId += 1;
      timers.set(timerId, fn);
      return timerId;
    },
    cancelSchedule: (id) => {
      timers.delete(id);
    },
  });
  return {
    controller,
    recovery,
    calls,
    context,
    timers,
    setHostDrafts: (next) => {
      hostDrafts = next;
    },
    runScheduled: () => {
      const fns = [...timers.values()];
      timers.clear();
      for (const fn of fns) fn();
    },
  };
}

test("drafts controller backfills host draft, saves with expected seq and clears recovery", async () => {
  const { controller, recovery, calls, context, setHostDrafts } = makeDeps();
  setHostDrafts([
    {
      draft_id: "draft-old",
      draft_seq: 3,
      kind: "script",
      target: { kind: "project_root" },
      base_revision_id: "r6",
      payload: { text: "Host text" },
    },
  ]);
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
  assert.equal(controller.text, "Edited text");
  assert.equal(controller.saveState, "saved");
  assert.equal(controller.draftStale, false);
  assert.equal(recovery.has("p1"), false);
  assert.equal(controller.drafts[0].draft_seq, 4);
  controller.reset();
  context.projectId = "p2";
  context.revisionId = "r8";
  recovery.set("p2", {
    text: "Recovered locally",
    baseRevisionId: "r8",
    savedAtMs: 1,
  });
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
  const { controller, recovery, context, calls } = makeDeps({
    saveFails: true,
  });
  context.projectId = "p1";
  controller.input("Keep me");
  await controller.save();
  assert.equal(calls.length, 1);
  assert.equal(controller.saveState, "failed");
  assert.equal(controller.text, "Keep me");
  assert.equal(recovery.get("p1").text, "Keep me");
});

test("drafts controller reconciles a lost receipt when Host persisted the same draft", async () => {
  const { controller, recovery, calls } = makeDeps({
    savePersistsThenFails: true,
  });
  controller.input("Persisted despite lost response");
  await controller.save();
  assert.equal(calls.length, 1);
  assert.equal(controller.saveState, "saved");
  assert.equal(controller.saveErrorKey, null);
  assert.equal(controller.text, "Persisted despite lost response");
  assert.equal(controller.drafts.length, 1);
  assert.equal(
    controller.drafts[0].payload.text,
    "Persisted despite lost response",
  );
  assert.equal(controller.drafts[0].base_revision_id, "r7");
  assert.equal(recovery.has("p1"), false);
});

test("drafts controller debounces input and flushes the latest text with one timer", async () => {
  const { controller, calls, recovery, timers, runScheduled } = makeDeps();
  controller.input("A");
  assert.equal(timers.size, 1);
  assert.equal(controller.saveState, "saving");
  assert.equal(calls.length, 0);
  controller.input("AB");
  assert.equal(timers.size, 1);
  runScheduled();
  await controller.flush();
  assert.equal(calls.length, 1);
  assert.equal(calls[0].payload.text, "AB");
  assert.equal(calls[0].expectedSeq, 0);
  assert.equal(controller.saveState, "saved");
  assert.equal(controller.text, "AB");
  assert.equal(recovery.has("p1"), false);
});

test("drafts controller invalidates an in-flight receipt when input changes", async () => {
  let resolveFirst;
  let requestCount = 0;
  let hostDrafts = [];
  const requests = [];
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const controller = createDraftsController({
    bridge: {
      async listEditingDrafts() {
        return hostDrafts;
      },
      async saveDraft(request) {
        requests.push(request);
        requestCount += 1;
        if (requestCount === 1)
          await new Promise((resolve) => {
            resolveFirst = resolve;
          });
        hostDrafts = [
          {
            draft_id: "draft-1",
            draft_seq: request.expectedSeq + 1,
            kind: "script",
            target: { kind: "project_root" },
            base_revision_id: request.baseRevisionId,
            payload: request.payload,
          },
        ];
      },
    },
    actorId: "alice",
    storage: {},
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: (() => {
      let n = 0;
      return () => `n${++n}`;
    })(),
    readRecoveryCopy: () => null,
    writeRecoveryCopy: () => {},
    clearRecoveryCopy: () => {},
    schedule: () => 1,
    cancelSchedule: () => {},
  });
  controller.input("First");
  const first = controller.flush();
  controller.input("Second");
  resolveFirst();
  await first;
  assert.equal(requests.length, 2);
  assert.equal(requests[0].payload.text, "First");
  assert.equal(requests[1].payload.text, "Second");
  assert.equal(requests[1].expectedSeq, 1);
  assert.equal(controller.text, "Second");
  assert.equal(controller.saveState, "saved");
});

test("drafts controller classifies concurrent draft conflict and storage failure without dropping input", async () => {
  const conflict = Object.assign(new Error("seq mismatch"), {
    code: "draft_conflict",
  });
  const { controller, calls } = makeDeps({
    saveFails: true,
    saveError: conflict,
  });
  controller.input("my copy");
  await controller.save();
  assert.equal(controller.saveState, "failed");
  assert.equal(controller.saveErrorKey, "drafts.errorConflict");
  assert.equal(controller.text, "my copy");
  assert.equal(calls.length, 1);
  const storageError = Object.assign(new Error("disk full"), { code: "io" });
  const second = makeDeps({ saveFails: true, saveError: storageError });
  second.controller.input("keep copy");
  await second.controller.save();
  assert.equal(second.controller.saveState, "failed");
  assert.equal(second.controller.saveErrorKey, "drafts.errorStorage");
  assert.equal(second.controller.text, "keep copy");
  second.controller.input("retry text");
  assert.equal(second.controller.saveErrorKey, null);

  const readOnlyError = Object.assign(new Error("read only"), {
    code: "project_read_only",
  });
  const readOnly = makeDeps({ saveFails: true, saveError: readOnlyError });
  readOnly.controller.input("archived input still here");
  await readOnly.controller.save();
  assert.equal(readOnly.controller.saveState, "failed");
  assert.equal(readOnly.controller.saveErrorKey, "drafts.errorReadOnly");
  assert.equal(readOnly.controller.text, "archived input still here");

  const busyError = Object.assign(new Error("busy"), { code: "project_busy" });
  const busy = makeDeps({ saveFails: true, saveError: busyError });
  busy.controller.input("busy input still here");
  await busy.controller.save();
  assert.equal(busy.controller.saveErrorKey, "drafts.errorBusy");
});

test("drafts save receipt is not dropped when selection changes its EditorContext generation mid-flight", async () => {
  const { controller, context, calls } = makeDeps();
  controller.input("Selection changed while saving");
  const pending = controller.flush();
  context.generation += 1;
  await pending;
  assert.equal(calls.length, 1);
  assert.equal(controller.saveState, "saved");
  assert.equal(controller.saveErrorKey, null);
});

test("drafts flush skips redundant saves after the latest text is already saved", async () => {
  const { controller, calls, runScheduled } = makeDeps();
  controller.input("Already saved");
  runScheduled();
  await controller.flush();
  assert.equal(calls.length, 1);
  assert.equal(controller.saveState, "saved");
  await controller.flush();
  assert.equal(calls.length, 1);
});

test("drafts controller refreshes the Host sequence after a conflict and then saves the kept input", async () => {
  const conflict = Object.assign(new Error("seq mismatch"), {
    code: "draft_conflict",
  });
  const overrides = { saveFails: true, saveError: conflict };
  const { controller, recovery, calls, setHostDrafts } = makeDeps(overrides);
  controller.input("my copy");
  await controller.save();
  assert.equal(controller.saveState, "failed");
  assert.equal(controller.saveErrorKey, "drafts.errorConflict");
  setHostDrafts([
    {
      draft_id: "draft-1",
      draft_seq: 4,
      kind: "script",
      target: { kind: "project_root" },
      base_revision_id: "r7",
      payload: { text: "other window text" },
    },
  ]);
  overrides.saveFails = false;
  await controller.load();
  assert.equal(controller.drafts[0].draft_seq, 4);
  assert.equal(controller.text, "my copy");
  await controller.save();
  assert.equal(calls.length, 2);
  assert.equal(calls[1].expectedSeq, 4);
  assert.equal(calls[1].payload.text, "my copy");
  assert.equal(controller.saveState, "saved");
  assert.equal(recovery.has("p1"), false);
});
