import test from "node:test";
import assert from "node:assert/strict";
import { createProjectMenuController } from "../src/project-menu-controller.mjs";

test("project menu controller handles versions, backups, menu toggle and invalid JSON", async () => {
  let context = { projectId: "p1", revisionId: "r7", generation: 1 };
  let versionData = [];
  const calls = [];
  let projectReloads = 0;
  let deliveryReloads = 0;
  const bridge = {
    async listNamedVersions() {
      return versionData;
    },
    async nameRevision(args) {
      calls.push({ kind: "name", ...args });
      versionData = [
        {
          version_id: "ver-1",
          label: args.label,
          revision_id: args.revisionId,
        },
      ];
    },
    async restoreNamedVersion(args) {
      calls.push({ kind: "restoreVersion", ...args });
    },
    async createProjectBackup(args) {
      calls.push({ kind: "backup", ...args });
      return { project_id: "p1", revision_count: 1 };
    },
    async restoreProjectBackup(args) {
      calls.push({ kind: "restoreBackup", ...args });
    },
  };
  const controller = createProjectMenuController({
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: (ctx, generation, projectId) =>
      ctx === context &&
      ctx.generation === generation &&
      ctx.projectId === projectId,
    reloadProjects: async () => {
      projectReloads += 1;
    },
    reloadDeliveries: async () => {
      deliveryReloads += 1;
    },
  });
  await controller.loadVersions();
  assert.equal(controller.versions.length, 0);
  controller.setVersionLabel("   ");
  await controller.saveVersion();
  assert.equal(controller.versionActionState, "empty");
  controller.setVersionLabel("  v1  ");
  await controller.saveVersion();
  assert.equal(calls[0].kind, "name");
  assert.equal(calls[0].label, "v1");
  assert.equal(calls[0].projectId, "p1");
  assert.equal(calls[0].revisionId, "r7");
  assert.equal(controller.versionActionState, "saved");
  assert.equal(controller.versionLabel, "");
  assert.equal(controller.versions[0].version_id, "ver-1");
  await controller.restoreVersion(controller.versions[0]);
  assert.equal(calls[1].versionId, "ver-1");
  assert.equal(calls[1].name, "menu.versionCopyName");
  assert.equal(controller.versionActionState, "restored");
  assert.equal(projectReloads, 1);
  await controller.createBackup();
  assert.equal(calls[2].selectedDraftIds.length, 0);
  assert.equal(controller.backupState, "exported");
  assert.deepEqual(JSON.parse(controller.backupJson), {
    project_id: "p1",
    revision_count: 1,
  });
  controller.setBackupJson("{invalid");
  await controller.restoreBackup();
  assert.equal(controller.backupState, "invalid");
  controller.setBackupJson(JSON.stringify({ project_id: "p1" }));
  await controller.restoreBackup();
  assert.equal(controller.backupState, "restored");
  assert.equal(controller.backupJson, "");
  assert.equal(calls[3].kind, "restoreBackup");
  assert.equal(projectReloads, 2);
  await controller.toggleMenu();
  assert.equal(controller.menuOpen, true);
  assert.equal(deliveryReloads, 1);
  await controller.toggleMenu();
  assert.equal(controller.menuOpen, false);
  context = { projectId: "p2", revisionId: "r8", generation: 2 };
  controller.reset();
  assert.equal(controller.menuOpen, false);
  assert.equal(controller.versions.length, 0);
  assert.equal(controller.versionActionState, "idle");
  assert.equal(controller.backupState, "idle");
  assert.equal(controller.backupJson, "");
});
