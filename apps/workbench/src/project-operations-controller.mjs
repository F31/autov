/**
 * Project operations state slice: list search/filter, new-project inputs,
 * inline rename state and Host create/rename/fork/state actions.
 */
export function createProjectOperationsController({
  bridge,
  actorId,
  render,
  copy,
  getProjects,
  reloadProjects,
  onCreated
}) {
  let query = "";
  let stateFilter = "all";
  let draftsOnly = false;
  let newProjectName = "";
  let newProjectState = "idle";
  let actionState = "idle";
  let renameProjectId = null;
  let renameProjectValue = "";

  function setQuery(value) {
    query = value;
    render();
  }

  function clearQuery() {
    query = "";
    render();
  }

  function setStateFilter(key) {
    stateFilter = key;
    render();
  }

  function toggleDraftsOnly() {
    draftsOnly = !draftsOnly;
    render();
  }

  function clearFilters() {
    stateFilter = "all";
    draftsOnly = false;
    render();
  }

  function startRename(project) {
    renameProjectId = project.projectId;
    renameProjectValue = project.name;
    render();
  }

  function setRenameValue(value) {
    renameProjectValue = value;
  }

  function cancelRename() {
    renameProjectId = null;
    renameProjectValue = "";
    render();
  }

  async function rename(project) {
    if (!bridge || !project) return;
    const name = renameProjectValue.trim();
    if (!name) {
      actionState = "empty";
      render();
      return;
    }
    try {
      await bridge.renameProject({
        actorId,
        projectId: project.projectId,
        expectedMetadataVersion: project.metadataVersion,
        name
      });
      actionState = "renamed";
      renameProjectId = null;
      renameProjectValue = "";
      await reloadProjects();
    } catch {
      actionState = "failed";
    }
    render();
  }

  async function copyProject(project) {
    if (!bridge || !project) return;
    try {
      await bridge.forkProject({
        actorId,
        projectId: project.projectId,
        name: `${project.name}${copy("projects.copySuffix")}`
      });
      actionState = "copied";
      await reloadProjects();
    } catch {
      actionState = "failed";
    }
    render();
  }

  async function changeState(project, targetState) {
    if (!bridge || !project) return;
    try {
      await bridge.setProjectState({
        actorId,
        projectId: project.projectId,
        expectedMetadataVersion: project.metadataVersion,
        targetState
      });
      actionState = targetState === "archived" ? "archived" : "restored";
      await reloadProjects();
    } catch {
      actionState = "failed";
    }
    render();
  }

  function setNewProjectName(value) {
    newProjectName = value;
  }

  async function createNewProject() {
    if (!bridge) return;
    const name = newProjectName.trim();
    if (!name) {
      newProjectState = "empty";
      render();
      return;
    }
    newProjectState = "creating";
    render();
    try {
      const result = await bridge.createProject({
        actorId,
        name,
        goal: { title: name }
      });
      newProjectName = "";
      newProjectState = "created";
      await reloadProjects();
      const createdId = result?.project?.project_id ?? result?.project?.projectId ?? null;
      const created = getProjects().find((project) => project.projectId === createdId);
      if (created) {
        onCreated(created);
        return;
      }
    } catch {
      newProjectState = "failed";
    }
    render();
  }

  function resetForProjectSwitch() {
    actionState = "idle";
    renameProjectId = null;
    renameProjectValue = "";
    stateFilter = "all";
    draftsOnly = false;
  }

  return {
    get query() { return query; },
    get stateFilter() { return stateFilter; },
    get draftsOnly() { return draftsOnly; },
    get newProjectName() { return newProjectName; },
    get newProjectState() { return newProjectState; },
    get actionState() { return actionState; },
    get renameProjectId() { return renameProjectId; },
    get renameProjectValue() { return renameProjectValue; },
    setQuery,
    clearQuery,
    setStateFilter,
    toggleDraftsOnly,
    clearFilters,
    startRename,
    setRenameValue,
    cancelRename,
    rename,
    copyProject,
    changeState,
    setNewProjectName,
    createNewProject,
    resetForProjectSwitch
  };
}
