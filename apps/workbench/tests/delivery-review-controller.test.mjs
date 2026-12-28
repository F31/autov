import test from "node:test";
import assert from "node:assert/strict";
import { createDeliveryReviewController } from "../src/delivery-review-controller.mjs";

test("delivery review controller records notes, reloads scope and handles failure", async () => {
  const calls = [];
  let fail = false;
  let failureCode = null;
  const bridge = {
    async recordAcceptanceReview(input) {
      calls.push(input);
      if (fail) {
        const error = new Error("write failed");
        error.code = failureCode;
        throw error;
      }
    },
  };
  let scope = "project";
  let projectReloads = 0;
  let allReloads = 0;
  let renders = 0;
  const controller = createDeliveryReviewController({
    bridge,
    actorId: "alice",
    render: () => {
      renders += 1;
    },
    getScope: () => scope,
    reloadDeliveries: async () => {
      projectReloads += 1;
    },
    reloadAllDeliveries: async () => {
      allReloads += 1;
    },
  });
  const report = { acceptance_id: "acc-1", job_id: "job-1" };
  controller.setNote("acc-1", "  looks good  ");
  const accepted = controller.review(report, "accept");
  assert.equal(controller.state, "saving");
  assert.equal(controller.acceptanceId, "acc-1");
  await accepted;
  assert.deepEqual(calls[0], {
    actorId: "alice",
    jobId: "job-1",
    decision: "accept",
    note: "looks good",
  });
  assert.equal(controller.state, "accepted");
  assert.equal(projectReloads, 1);
  assert.equal(renders, 2);

  scope = "all";
  await controller.review(report, "reject");
  assert.deepEqual(calls[1], {
    actorId: "alice",
    jobId: "job-1",
    decision: "reject",
    note: "looks good",
  });
  assert.equal(controller.state, "rejected");
  assert.equal(allReloads, 1);
  controller.setNote("acc-1", "");
  await controller.review(
    { acceptance_id: "acc-2", job_id: "job-2" },
    "accept",
  );
  assert.equal(calls[2].note, null);
  fail = true;
  await controller.review(report, "reject");
  assert.equal(controller.state, "failed");
  failureCode = "authorization_required";
  await controller.review(report, "accept");
  assert.equal(controller.state, "approvalRequired");
  controller.reset();
  assert.equal(controller.state, "idle");
  assert.equal(controller.acceptanceId, null);
  assert.deepEqual(controller.notes, {});
});
