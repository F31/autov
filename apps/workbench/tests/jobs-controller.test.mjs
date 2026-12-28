import test from "node:test";
import assert from "node:assert/strict";
import { createJobsController } from "../src/jobs-controller.mjs";

test("jobs controller loads, cancels, reloads and toggles real result details", async () => {
  let context = { projectId: "p1", generation: 1 };
  let listCalls = 0;
  const calls = [];
  let jobs = [{ job_id: "job-1", state: "running" }];
  const bridge = {
    async listProjectJobs({ projectId }) {
      listCalls += 1;
      return projectId === "p1" ? jobs : [];
    },
    async cancelJob({ jobId }) {
      calls.push(`cancel:${jobId}`);
      return "requested";
    },
    async getJobResult({ jobId }) {
      return {
        job: { job_id: jobId },
        artifacts: [{ artifact: { artifact_id: "art-1" } }],
      };
    },
  };
  const controller = createJobsController({
    bridge,
    render: () => {},
    getContext: () => context,
    isCurrentResponse: (ctx, generation, projectId) =>
      ctx === context &&
      ctx.generation === generation &&
      ctx.projectId === projectId,
  });
  await controller.load();
  assert.equal(controller.state, "ready");
  assert.equal(controller.jobs[0].job_id, "job-1");
  await controller.toggleDetail({ job_id: "job-1" });
  assert.equal(controller.detailId, "job-1");
  assert.equal(controller.detailState, "ready");
  assert.equal(controller.details.artifacts[0].artifact.artifact_id, "art-1");
  await controller.cancel({ job_id: "job-1" });
  assert.equal(controller.cancelState, "done");
  assert.equal(controller.cancelOutcome, "requested");
  assert.deepEqual(calls, ["cancel:job-1"]);
  assert.equal(listCalls, 2);
  controller.setFilter("failed");
  assert.equal(controller.filter, "failed");
  controller.clearFilters();
  assert.equal(controller.filter, "all");
  context = { projectId: "p2", generation: 2 };
  controller.reset();
  assert.equal(controller.state, "idle");
  assert.equal(controller.jobs.length, 0);
  assert.equal(controller.detailId, null);
  assert.equal(controller.cancelOutcome, null);
});
