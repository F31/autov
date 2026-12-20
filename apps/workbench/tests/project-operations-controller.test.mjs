import test from "node:test";
import assert from "node:assert/strict";
import { createProjectOperationsController } from "../src/project-operations-controller.mjs";

test("project operations controller handles filters, rename, copy, state and creation", async () => {
  let projects = [{ projectId: "p1", name: "One", metadataVersion: 2 }];
  const calls = [];
  let reloads = 0;
  let createdId = null;
  const bridge = {
    async renameProject(args) { calls.push({ kind: "rename", ...args }); },
    async forkProject(args) { calls.push({ kind: "copy", ...args }); },
    async setProjectState(args) { calls.push({ kind: "state", ...args }); },
    async createProject(args) {
      calls.push({ kind: "create", ...args });
      projects = [...projects, { projectId: "p-new", name: args.name, metadataVersion: 1 }];
      return { project: { project_id: "p-new" } };
    }
  };
  const controller = createProjectOperationsController({
    bridge,
    actorId: "alice",
    render: () => {},
    copy: (key) => `[${key}]`,
    getProjects: () => projects,
    reloadProjects: async () => { reloads += 1; },
    onCreated: (project) => { createdId = project.projectId; }
  });
  controller.setQuery("One");
  assert.equal(controller.query, "One");
  controller.setStateFilter("archived");
  controller.toggleDraftsOnly();
  assert.equal(controller.stateFilter, "archived");
  assert.equal(controller.draftsOnly, true);
  controller.clearFilters();
  assert.equal(controller.stateFilter, "all");
  assert.equal(controller.draftsOnly, false);
  controller.startRename(projects[0]);
  assert.equal(controller.renameProjectId, "p1");
  assert.equal(controller.renameProjectValue, "One");
  controller.setRenameValue("   ");
  await controller.rename(projects[0]);
  assert.equal(controller.actionState, "empty");
  controller.setRenameValue(" Renamed ");
  await controller.rename(projects[0]);
  assert.deepEqual(calls[0], { kind: "rename", actorId: "alice", projectId: "p1", expectedMetadataVersion: 2, name: "Renamed" });
  assert.equal(controller.actionState, "renamed");
  assert.equal(controller.renameProjectId, null);
  assert.equal(controller.renameProjectValue, "");
  await controller.copyProject(projects[0]);
  assert.equal(calls[1].kind, "copy");
  assert.ok(calls[1].name.endsWith("[projects.copySuffix]"));
  await controller.changeState(projects[0], "archived");
  assert.deepEqual(calls[2], { kind: "state", actorId: "alice", projectId: "p1", expectedMetadataVersion: 2, targetState: "archived" });
  assert.equal(controller.actionState, "archived");
  controller.setNewProjectName("   ");
  await controller.createNewProject();
  assert.equal(controller.newProjectState, "empty");
  controller.setNewProjectName("New project");
  await controller.createNewProject();
  assert.equal(calls[3].kind, "create");
  assert.equal(calls[3].goal.title, "New project");
  assert.equal(controller.newProjectName, "");
  assert.equal(controller.newProjectState, "created");
  assert.equal(createdId, "p-new");
  assert.equal(reloads, 4);
  controller.setStateFilter("recycled");
  controller.toggleDraftsOnly();
  controller.resetForProjectSwitch();
  assert.equal(controller.actionState, "idle");
  assert.equal(controller.renameProjectId, null);
  assert.equal(controller.stateFilter, "all");
  assert.equal(controller.draftsOnly, false);
});
