import test from "node:test";
import assert from "node:assert/strict";
import { createWorkspaceUiController } from "../src/workspace-ui-controller.mjs";
import { createRevisionController } from "../src/revision-controller.mjs";

test("workspace UI controller owns active page, assistant and new layer text", () => {
  let renders = 0;
  const ui = createWorkspaceUiController({
    render: () => {
      renders += 1;
    },
  });
  assert.equal(ui.activePage, "workbench");
  assert.equal(ui.assistantOpen, false);
  ui.setActivePage("materials");
  assert.equal(ui.activePage, "materials");
  assert.equal(renders, 0);
  ui.setAssistantOpen(true);
  assert.equal(ui.assistantOpen, true);
  assert.equal(ui.toggleAssistant(), false);
  assert.equal(renders, 1);
  ui.toggleAssistant();
  assert.equal(ui.assistantOpen, true);
  ui.setNewLayerText("Hello");
  assert.equal(ui.newLayerText, "Hello");
  assert.equal(ui.toolPanel, null);
  assert.equal(ui.toggleToolPanel("checks"), "checks");
  assert.equal(ui.toggleToolPanel("export"), "export");
  assert.equal(ui.toolPanel, "export");
  ui.closeToolPanel();
  assert.equal(ui.toolPanel, null);
  ui.toggleToolPanel("candidate");
  assert.equal(ui.timelineCollapsed, false);
  assert.equal(ui.toggleTimelineCollapsed(), true);
  ui.resetForProjectSwitch();
  assert.equal(ui.timelineCollapsed, false);
  assert.equal(ui.activePage, "materials");
  assert.equal(ui.assistantOpen, false);
  assert.equal(ui.newLayerText, "");
  assert.equal(ui.toolPanel, null);
});

test("revision controller loads via Host and clears on failure", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  let renders = 0;
  let fail = false;
  const bridge = {
    async getRevision({ revisionId }) {
      if (fail) throw new Error("revision failed");
      return {
        revision_id: revisionId,
        composition: { scenes: [{ id: "scene-1" }] },
      };
    },
  };
  const controller = createRevisionController({
    bridge,
    render: () => {
      renders += 1;
    },
    getContext: () => context,
  });
  const loading = controller.loadRevision();
  assert.equal(controller.state, "loading");
  await loading;
  assert.equal(controller.revision.revision_id, "r7");
  assert.equal(controller.revision.composition.scenes[0].id, "scene-1");
  assert.equal(controller.state, "ready");
  assert.equal(renders, 2);
  fail = true;
  await controller.loadRevision();
  assert.equal(controller.revision, null);
  assert.equal(controller.state, "failed");
  controller.reset();
  assert.equal(controller.revision, null);
  assert.equal(controller.state, "idle");
});

test("revision load still applies when selection changes its generation mid-flight", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const controller = createRevisionController({
    bridge: {
      async getRevision() {
        return {
          revision_id: "r7",
          composition: { scenes: [{ id: "scene-1" }] },
        };
      },
    },
    render: () => {},
    getContext: () => context,
  });
  const pending = controller.loadRevision();
  context.generation += 1;
  await pending;
  assert.equal(controller.revision.revision_id, "r7");
});

test("workspace UI controller collapses the left pane by default only for storyboard and remembers toggles per view", () => {
  const ui = createWorkspaceUiController({ render: () => {} });
  assert.equal(ui.isLeftPaneOpen("storyboard"), false);
  assert.equal(ui.isLeftPaneOpen("brief"), true);
  assert.equal(ui.isLeftPaneOpen("animation"), true);
  assert.equal(ui.isLeftPaneOpen("timeline"), true);
  assert.equal(ui.toggleLeftPane("storyboard"), true);
  assert.equal(ui.isLeftPaneOpen("storyboard"), true);
  assert.equal(ui.toggleLeftPane("storyboard"), false);
  assert.equal(ui.isLeftPaneOpen("storyboard"), false);
  assert.equal(ui.toggleLeftPane("brief"), false);
  assert.equal(ui.isLeftPaneOpen("brief"), false);
  ui.resetForProjectSwitch();
  assert.equal(ui.isLeftPaneOpen("storyboard"), false);
  assert.equal(ui.isLeftPaneOpen("brief"), true);
});

test("assistant pin state resets when the assistant closes or the project switches", () => {
  const ui = createWorkspaceUiController({ render: () => {} });
  assert.equal(ui.assistantPinned, false);
  ui.setAssistantOpen(true);
  assert.equal(ui.toggleAssistantPinned(), true);
  assert.equal(ui.assistantPinned, true);
  assert.equal(ui.toggleAssistant(), false);
  assert.equal(ui.assistantPinned, false);
  ui.setAssistantOpen(true);
  ui.toggleAssistantPinned();
  assert.equal(ui.assistantPinned, true);
  ui.setAssistantOpen(false);
  assert.equal(ui.assistantPinned, false);
  ui.setAssistantOpen(true);
  ui.toggleAssistantPinned();
  assert.equal(ui.assistantPinned, true);
  ui.resetForProjectSwitch();
  assert.equal(ui.assistantOpen, false);
  assert.equal(ui.assistantPinned, false);
});
