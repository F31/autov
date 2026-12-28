import test from "node:test";
import assert from "node:assert/strict";
import { createDeliveriesController } from "../src/deliveries-controller.mjs";

test("deliveries controller loads scopes, toggles details and clears filters", async () => {
  let context = { projectId: "p1", generation: 1 };
  const bridge = {
    async listProjectDeliveries({ projectId }) {
      return projectId === "p1"
        ? [{ acceptance_id: "acc-1", delivery_status: "accepted" }]
        : [{ acceptance_id: "acc-2", delivery_status: "blocked" }];
    },
  };
  const controller = createDeliveriesController({
    bridge,
    render: () => {},
    getContext: () => context,
    getProjects: () => [{ projectId: "p1" }, { projectId: "p2" }],
    loadAllProjects: async () => [],
    isCurrentResponse: (ctx, generation, projectId) =>
      ctx === context &&
      ctx.generation === generation &&
      ctx.projectId === projectId,
  });
  await controller.loadCurrent();
  assert.equal(controller.deliveriesState, "ready");
  assert.equal(controller.deliveries[0].acceptance_id, "acc-1");
  controller.toggleDetails("acc-1");
  assert.equal(controller.detailsOpenId, "acc-1");
  controller.toggleDetails("acc-1");
  assert.equal(controller.detailsOpenId, null);
  controller.toggleScope();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(controller.scope, "all");
  assert.equal(controller.allDeliveriesState, "ready");
  assert.equal(controller.allDeliveries.length, 2);
  assert.equal(controller.allDeliveries[0].project.projectId, "p1");
  controller.setFilter("accepted");
  assert.equal(controller.statusFilter, "accepted");
  controller.clearFilters();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(controller.scope, "project");
  assert.equal(controller.statusFilter, "all");
  context = { projectId: "p2", generation: 2 };
  controller.reset();
  assert.equal(controller.deliveries, null);
  assert.equal(controller.deliveriesState, "idle");
  assert.equal(controller.detailsOpenId, null);
  assert.equal(controller.allDeliveries.length, 0);
  assert.equal(controller.allDeliveriesState, "idle");
});
