import { errorMessageKey } from "./errors.mjs";
import { durationSeconds } from "./format.mjs";

function goalDraftFromGoal(goal) {
  const fps = goal?.target_fps;
  const duration = goal?.target_duration;
  return {
    title: goal?.title ?? "",
    description: goal?.description ?? "",
    fps: fps ? String(fps.den ? fps.num / fps.den : fps.num) : "",
    width: goal?.target_width != null ? String(goal.target_width) : "",
    height: goal?.target_height != null ? String(goal.target_height) : "",
    targetDuration: duration ? String(durationSeconds(duration)) : "",
    audience: goal?.audience ?? "",
    style: goal?.style ?? "",
    narrationEnabled: goal?.narration_enabled ?? null,
    subtitleEnabled: goal?.subtitle_enabled ?? null,
  };
}

function parseFps(raw) {
  if (String(raw ?? "").trim() === "") return null;
  const value = Number(raw);
  if (!Number.isFinite(value) || value <= 0) return null;
  return Number.isInteger(value)
    ? { num: value, den: 1 }
    : { num: Math.round(value * 1000), den: 1000 };
}

function parsePositiveInt(raw) {
  if (String(raw ?? "").trim() === "") return null;
  const value = Number(raw);
  return Number.isInteger(value) && value > 0 ? value : null;
}

function parseDuration(raw) {
  if (String(raw ?? "").trim() === "") return null;
  const value = Number(raw);
  if (!Number.isFinite(value) || value <= 0) return null;
  return {
    ticks: Math.round(value * 1000),
    timebase_num: 1,
    timebase_den: 1000,
  };
}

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
  onCreated,
}) {
  let query = "";
  let stateFilter = "all";
  let draftsOnly = false;
  let viewMode = "grid";
  let newProjectName = "";
  let newProjectState = "idle";
  let actionState = "idle";
  let renameProjectId = null;
  let renameProjectValue = "";
  let goalProjectId = null;
  let goalDraft = null;
  let goalState = "idle";
  let goalErrorKey = null;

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

  function setViewMode(value) {
    if (value !== "grid" && value !== "list") return;
    viewMode = value;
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
        name,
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
        name: `${project.name}${copy("projects.copySuffix")}`,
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
        targetState,
      });
      actionState =
        targetState === "archived"
          ? "archived"
          : targetState === "recycled"
            ? "recycled"
            : "restored";
      await reloadProjects();
    } catch {
      actionState = "failed";
    }
    render();
  }

  function setNewProjectName(value) {
    newProjectName = value;
  }

  function syncGoal(project) {
    const projectId = project?.projectId ?? null;
    if (projectId === goalProjectId) return;
    goalProjectId = projectId;
    goalDraft = project ? goalDraftFromGoal(project.goal) : null;
    goalState = "idle";
    goalErrorKey = null;
  }

  function setGoalField(field, value) {
    if (!goalDraft) return;
    goalDraft = { ...goalDraft, [field]: value };
    goalState = "dirty";
    goalErrorKey = null;
    render();
  }

  async function saveGoal(project) {
    if (!bridge || !project || !goalDraft) return;
    const title = goalDraft.title.trim();
    const fps = parseFps(goalDraft.fps);
    const width = parsePositiveInt(goalDraft.width);
    const height = parsePositiveInt(goalDraft.height);
    const duration = parseDuration(goalDraft.targetDuration);
    const rawInvalid = (field, raw) =>
      String(raw ?? "").trim() !== "" && field === null;
    if (
      !title ||
      rawInvalid(fps, goalDraft.fps) ||
      rawInvalid(width, goalDraft.width) ||
      rawInvalid(height, goalDraft.height) ||
      rawInvalid(duration, goalDraft.targetDuration)
    ) {
      goalState = "invalid";
      goalErrorKey = "briefWorkspace.invalid";
      render();
      return;
    }
    goalState = "saving";
    goalErrorKey = null;
    render();
    try {
      await bridge.updateProjectGoal({
        actorId,
        projectId: project.projectId,
        expectedMetadataVersion: project.metadataVersion,
        goal: {
          title,
          description: goalDraft.description.trim()
            ? goalDraft.description
            : null,
          target_fps: fps,
          target_width: width,
          target_height: height,
          target_duration: duration,
          audience: goalDraft.audience.trim() ? goalDraft.audience : null,
          style: goalDraft.style.trim() ? goalDraft.style : null,
          narration_enabled: goalDraft.narrationEnabled,
          subtitle_enabled: goalDraft.subtitleEnabled,
        },
      });
      await reloadProjects();
      const refreshed = getProjects().find(
        (item) => item.projectId === project.projectId,
      );
      goalDraft = goalDraftFromGoal(refreshed?.goal ?? goalDraft);
      goalProjectId = project.projectId;
      goalState = "saved";
      goalErrorKey = null;
    } catch (error) {
      goalState = "failed";
      goalErrorKey = errorMessageKey(error);
    }
    render();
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
        goal: { title: name },
      });
      newProjectName = "";
      newProjectState = "created";
      await reloadProjects();
      const createdId =
        result?.project?.project_id ?? result?.project?.projectId ?? null;
      const created = getProjects().find(
        (project) => project.projectId === createdId,
      );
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
    goalProjectId = null;
    goalDraft = null;
    goalState = "idle";
    goalErrorKey = null;
  }

  return {
    get query() {
      return query;
    },
    get stateFilter() {
      return stateFilter;
    },
    get draftsOnly() {
      return draftsOnly;
    },
    get viewMode() {
      return viewMode;
    },
    get newProjectName() {
      return newProjectName;
    },
    get newProjectState() {
      return newProjectState;
    },
    get actionState() {
      return actionState;
    },
    get renameProjectId() {
      return renameProjectId;
    },
    get renameProjectValue() {
      return renameProjectValue;
    },
    get goalDraft() {
      return goalDraft;
    },
    get goalState() {
      return goalState;
    },
    get goalErrorKey() {
      return goalErrorKey;
    },
    setQuery,
    clearQuery,
    setStateFilter,
    toggleDraftsOnly,
    setViewMode,
    clearFilters,
    startRename,
    setRenameValue,
    cancelRename,
    rename,
    copyProject,
    changeState,
    setNewProjectName,
    createNewProject,
    syncGoal,
    setGoalField,
    saveGoal,
    resetForProjectSwitch,
  };
}
