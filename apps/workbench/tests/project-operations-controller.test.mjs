import test from "node:test";
import assert from "node:assert/strict";
import { createProjectOperationsController } from "../src/project-operations-controller.mjs";

test("project operations controller handles filters, rename, copy, state and creation", async () => {
  let projects = [{ projectId: "p1", name: "One", metadataVersion: 2 }];
  const calls = [];
  let reloads = 0;
  let createdId = null;
  const bridge = {
    async renameProject(args) {
      calls.push({ kind: "rename", ...args });
    },
    async forkProject(args) {
      calls.push({ kind: "copy", ...args });
    },
    async setProjectState(args) {
      calls.push({ kind: "state", ...args });
    },
    async createProject(args) {
      calls.push({ kind: "create", ...args });
      projects = [
        ...projects,
        { projectId: "p-new", name: args.name, metadataVersion: 1 },
      ];
      return { project: { project_id: "p-new" } };
    },
  };
  const controller = createProjectOperationsController({
    bridge,
    actorId: "alice",
    render: () => {},
    copy: (key) => `[${key}]`,
    getProjects: () => projects,
    reloadProjects: async () => {
      reloads += 1;
    },
    onCreated: (project) => {
      createdId = project.projectId;
    },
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
  assert.equal(controller.viewMode, "grid");
  controller.setViewMode("list");
  assert.equal(controller.viewMode, "list");
  controller.setViewMode("bogus");
  assert.equal(controller.viewMode, "list");
  controller.startRename(projects[0]);
  assert.equal(controller.renameProjectId, "p1");
  assert.equal(controller.renameProjectValue, "One");
  controller.setRenameValue("   ");
  await controller.rename(projects[0]);
  assert.equal(controller.actionState, "empty");
  controller.setRenameValue(" Renamed ");
  await controller.rename(projects[0]);
  assert.deepEqual(calls[0], {
    kind: "rename",
    actorId: "alice",
    projectId: "p1",
    expectedMetadataVersion: 2,
    name: "Renamed",
  });
  assert.equal(controller.actionState, "renamed");
  assert.equal(controller.renameProjectId, null);
  assert.equal(controller.renameProjectValue, "");
  await controller.copyProject(projects[0]);
  assert.equal(calls[1].kind, "copy");
  assert.ok(calls[1].name.endsWith("[projects.copySuffix]"));
  await controller.changeState(projects[0], "archived");
  assert.deepEqual(calls[2], {
    kind: "state",
    actorId: "alice",
    projectId: "p1",
    expectedMetadataVersion: 2,
    targetState: "archived",
  });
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
  await controller.changeState(projects[0], "recycled");
  assert.equal(calls.at(-1).targetState, "recycled");
  assert.equal(controller.actionState, "recycled");
  controller.setStateFilter("recycled");
  controller.toggleDraftsOnly();
  controller.resetForProjectSwitch();
  assert.equal(controller.actionState, "idle");
  assert.equal(controller.renameProjectId, null);
  assert.equal(controller.stateFilter, "all");
  assert.equal(controller.draftsOnly, false);
  assert.equal(controller.viewMode, "list");
});

test("project operations controller edits and saves video goals through metadata CAS", async () => {
  let projects = [
    {
      projectId: "p1",
      name: "One",
      metadataVersion: 2,
      goal: {
        title: "Old goal",
        description: "Old description",
        target_fps: { num: 30, den: 1 },
        target_width: 1920,
        target_height: 1080,
        target_duration: { ticks: 30, timebase_num: 1, timebase_den: 1 },
        audience: "Learners",
        style: "Technical",
        narration_enabled: true,
        subtitle_enabled: false,
      },
    },
  ];
  const calls = [];
  let reloads = 0;
  const bridge = {
    async updateProjectGoal(args) {
      calls.push(args);
      projects = [
        {
          ...projects[0],
          metadataVersion: args.expectedMetadataVersion + 1,
          goal: args.goal,
        },
      ];
      return {
        project_id: "p1",
        metadata_version: args.expectedMetadataVersion + 1,
        goal: args.goal,
      };
    },
  };
  const controller = createProjectOperationsController({
    bridge,
    actorId: "alice",
    render: () => {},
    copy: (key) => key,
    getProjects: () => projects,
    reloadProjects: async () => {
      reloads += 1;
    },
    onCreated: () => {},
  });
  controller.syncGoal(projects[0]);
  assert.equal(controller.goalDraft.title, "Old goal");
  assert.equal(controller.goalDraft.fps, "30");
  assert.equal(controller.goalDraft.targetDuration, "30");
  assert.equal(controller.goalDraft.narrationEnabled, true);
  controller.setGoalField("title", "New goal");
  controller.setGoalField("fps", "24");
  controller.setGoalField("width", "1280");
  controller.setGoalField("targetDuration", "45");
  controller.setGoalField("audience", "Developers");
  controller.setGoalField("narrationEnabled", false);
  assert.equal(controller.goalState, "dirty");
  await controller.saveGoal(projects[0]);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].expectedMetadataVersion, 2);
  assert.equal(calls[0].goal.title, "New goal");
  assert.deepEqual(calls[0].goal.target_fps, { num: 24, den: 1 });
  assert.equal(calls[0].goal.target_width, 1280);
  assert.deepEqual(calls[0].goal.target_duration, {
    ticks: 45000,
    timebase_num: 1,
    timebase_den: 1000,
  });
  assert.equal(calls[0].goal.audience, "Developers");
  assert.equal(calls[0].goal.narration_enabled, false);
  assert.equal(controller.goalState, "saved");
  assert.equal(controller.goalDraft.title, "New goal");
  assert.equal(reloads, 1);
  controller.setGoalField("fps", "0");
  await controller.saveGoal(projects[0]);
  assert.equal(calls.length, 1);
  assert.equal(controller.goalState, "invalid");
  assert.equal(controller.goalErrorKey, "briefWorkspace.invalid");
});
