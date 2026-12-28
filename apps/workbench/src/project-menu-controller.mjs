/**
 * Project menu state/action slice: named versions, backups and menu visibility.
 * Host mutations, project refresh and delivery refresh are injected callbacks.
 */
export function createProjectMenuController({
  bridge,
  actorId,
  render,
  getContext,
  isCurrentResponse,
  reloadProjects,
  reloadDeliveries,
  copy = (key) => key,
}) {
  let menuOpen = false;
  let versions = [];
  let versionLabel = "";
  let versionActionState = "idle";
  let backupJson = "";
  let backupState = "idle";

  async function loadVersions() {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const loaded = await bridge.listNamedVersions({ projectId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      versions = Array.isArray(loaded) ? loaded : [];
      render();
    } catch {
      // Leave the localized empty state; the project menu remains usable.
    }
  }

  async function saveVersion() {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const label = versionLabel.trim();
    if (!label) {
      versionActionState = "empty";
      render();
      return;
    }
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      await bridge.nameRevision({
        actorId,
        projectId,
        revisionId: context.revisionId,
        label,
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      versionActionState = "saved";
      versionLabel = "";
      await loadVersions();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId))
        versionActionState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function restoreVersion(version) {
    const context = getContext();
    if (!context.projectId || !bridge || !version) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      await bridge.restoreNamedVersion({
        actorId,
        projectId,
        versionId: version.version_id,
        name: copy("menu.versionCopyName", { label: version.label }),
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      versionActionState = "restored";
      await reloadProjects();
      await loadVersions();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId))
        versionActionState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function createBackup() {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    try {
      const backup = await bridge.createProjectBackup({
        actorId,
        projectId,
        selectedDraftIds: [],
      });
      backupJson = JSON.stringify(backup, null, 2);
      backupState = "exported";
    } catch {
      backupState = "failed";
    }
    render();
  }

  async function restoreBackup() {
    if (!bridge) return;
    try {
      const backup = JSON.parse(backupJson);
      await bridge.restoreProjectBackup({ actorId, backup });
      backupState = "restored";
      backupJson = "";
      await reloadProjects();
      await loadVersions();
    } catch (error) {
      backupState = error instanceof SyntaxError ? "invalid" : "failed";
    }
    render();
  }

  async function toggleMenu() {
    menuOpen = !menuOpen;
    if (menuOpen) {
      await Promise.all([loadVersions(), reloadDeliveries()]);
    } else {
      render();
    }
  }

  function closeMenu() {
    menuOpen = false;
  }

  function setVersionLabel(value) {
    versionLabel = value;
  }

  function setBackupJson(value) {
    backupJson = value;
  }

  function reset() {
    menuOpen = false;
    versions = [];
    versionLabel = "";
    versionActionState = "idle";
    backupJson = "";
    backupState = "idle";
  }

  return {
    get menuOpen() {
      return menuOpen;
    },
    get versions() {
      return versions;
    },
    get versionLabel() {
      return versionLabel;
    },
    get versionActionState() {
      return versionActionState;
    },
    get backupJson() {
      return backupJson;
    },
    get backupState() {
      return backupState;
    },
    loadVersions,
    saveVersion,
    restoreVersion,
    createBackup,
    restoreBackup,
    toggleMenu,
    closeMenu,
    setVersionLabel,
    setBackupJson,
    reset,
  };
}
