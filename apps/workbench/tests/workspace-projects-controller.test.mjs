import test from "node:test";
import assert from "node:assert/strict";
import { createWorkspaceProjectsController } from "../src/workspace-projects-controller.mjs";

test("workspace projects controller loads, reloads current revision and reports host failures", async () => {
  let context = {
    projectId: null,
    revisionId: null,
    revisionNumber: null,
    generation: 0,
  };
  let renders = 0;
  let failBridge = false;
  let failLoad = false;
  let projects = [
    { projectId: "p1", name: "One", revisionId: "r7", revisionNumber: 7 },
  ];
  const controller = createWorkspaceProjectsController({
    bridge: {},
    render: () => {
      renders += 1;
    },
    getContext: () => context,
    setContext: (next) => {
      context = next;
    },
    isCurrentResponse: (ctx, generation, projectId = ctx.projectId) =>
      context === ctx &&
      context.generation === generation &&
      context.projectId === projectId,
    loadProjects: async () => {
      if (failLoad) throw new Error("load failed");
      return projects;
    },
    validateBridge: () => {
      if (failBridge) throw new Error("host missing");
    },
  });
  await controller.load();
  assert.equal(controller.status, "ready");
  assert.equal(controller.projects[0].projectId, "p1");
  assert.equal(context.generation, 1);
  assert.equal(renders, 2);
  context = { ...context, projectId: "p1" };
  projects = [
    { projectId: "p1", name: "One", revisionId: "r8", revisionNumber: 8 },
  ];
  await controller.reloadProjects();
  assert.equal(context.revisionId, "r8");
  assert.equal(context.revisionNumber, 8);
  failBridge = true;
  await controller.load();
  assert.equal(controller.status, "hostMissing");
  failBridge = false;
  failLoad = true;
  await controller.load();
  assert.equal(controller.status, "loadFailed");
});
