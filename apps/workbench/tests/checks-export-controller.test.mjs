import test from "node:test";
import assert from "node:assert/strict";
import { createInteractionFeedback } from "../src/interaction-feedback.mjs";
import { createChecksController } from "../src/checks-controller.mjs";
import { createExportController } from "../src/export-controller.mjs";

test("checks controller loads snapshots, revalidates with selection and handles failure", async () => {
  const context = { projectId: "p1", generation: 1 };
  const feedback = createInteractionFeedback({ render: () => {} });
  let revalidated = null;
  let appliedTarget = null;
  let rejectRevalidate = false;
  const bridge = {
    async listChecks() {
      return {
        revision_id: "r7",
        passed: false,
        counts: { total: 1 },
        issues: [],
      };
    },
    async revalidateCheckIssue(args) {
      if (rejectRevalidate) throw new Error("revalidate failed");
      revalidated = args;
      return { disposition: "resolved" };
    },
  };
  const controller = createChecksController({
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    feedback,
    applySelection: (target) => {
      appliedTarget = target;
    },
  });
  await controller.load();
  assert.equal(controller.checks.revision_id, "r7");
  assert.equal(feedback.message, null);
  const issue = {
    issue_id: "issue-1",
    target: { kind: "layer", target: { scene_id: "s1", layer_id: "l1" } },
  };
  await controller.revalidate(issue);
  assert.deepEqual(revalidated, {
    actorId: "alice",
    projectId: "p1",
    revisionId: "r7",
    issueId: "issue-1",
    target: issue.target,
  });
  assert.equal(controller.checkDetail.disposition, "resolved");
  assert.equal(appliedTarget, issue.target);
  assert.equal(feedback.message, null);
  rejectRevalidate = true;
  await controller.revalidate(issue);
  assert.equal(controller.checkDetail, null);
  assert.equal(feedback.message, "checks.detailFailed");
  controller.reset();
  assert.equal(controller.checks, null);
  assert.equal(controller.checkDetail, null);
});

test("checks load preserves an unrelated undo feedback toast and clears its own error", async () => {
  const context = { projectId: "p1", generation: 1 };
  const feedback = createInteractionFeedback({ render: () => {} });
  let fail = false;
  const controller = createChecksController({
    bridge: {
      async listChecks() {
        if (fail) throw new Error("checks unavailable");
        return { revision_id: "r7", counts: { total: 0 }, issues: [] };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    feedback,
    applySelection: () => {},
  });
  feedback.set("history.undone");
  await controller.load();
  assert.equal(feedback.message, "history.undone");
  fail = true;
  await controller.load();
  assert.equal(feedback.message, "checks.notRun");
  fail = false;
  await controller.load();
  assert.equal(feedback.message, null);
});

test("export controller prepares, confirms and recovers export_head_changed", async () => {
  const context = { projectId: "p1" };
  const feedback = createInteractionFeedback({ render: () => {} });
  let reloadProjects = 0;
  let reloadChecks = 0;
  let confirmArgs = null;
  let confirmError = null;
  const bridge = {
    async prepareExport() {
      return { head_revision_id: "r7", draft_count: 1 };
    },
    async confirmExport(args) {
      if (confirmError) throw confirmError;
      confirmArgs = args;
      return { revision_number: 3 };
    },
  };
  const controller = createExportController({
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    feedback,
    errorMessageKey: (error) => `mapped:${error.details?.reason ?? "generic"}`,
    reloadProjects: async () => {
      reloadProjects += 1;
    },
    reloadChecks: async () => {
      reloadChecks += 1;
      feedback.clear();
    },
  });
  await controller.prepare();
  assert.equal(controller.prepared.head_revision_id, "r7");
  assert.equal(controller.bound, null);
  assert.equal(feedback.message, null);
  await controller.confirm();
  assert.deepEqual(confirmArgs, {
    actorId: "alice",
    projectId: "p1",
    revisionId: "r7",
    expectedHeadRevisionId: "r7",
    continueWithDrafts: true,
  });
  assert.equal(controller.prepared, null);
  assert.equal(controller.bound.revision_number, 3);
  confirmError = { details: { reason: "export_head_changed" } };
  await controller.prepare();
  await controller.confirm();
  assert.equal(feedback.message, "mapped:export_head_changed");
  assert.equal(reloadProjects, 1);
  assert.equal(reloadChecks, 1);
  controller.clearPrepared();
  assert.equal(controller.prepared, null);
  controller.reset();
  assert.equal(controller.bound, null);
});
