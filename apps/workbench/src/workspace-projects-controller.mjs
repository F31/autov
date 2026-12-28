/**
 * Workspace project projection state: initial Host load/reload, status and
 * project cards list. Context generation/current revision updates are injected.
 */
export function createWorkspaceProjectsController({
  bridge,
  render,
  getContext,
  setContext,
  isCurrentResponse,
  loadProjects,
  validateBridge,
}) {
  let projects = [];
  let status = "loading";

  async function load() {
    const context = getContext();
    const generation = context.generation + 1;
    setContext({ ...context, generation });
    status = "loading";
    render();
    try {
      validateBridge();
    } catch {
      status = "hostMissing";
      render();
      return;
    }
    try {
      const loaded = await loadProjects();
      if (!isCurrentResponse(getContext(), generation)) return;
      projects = [...loaded];
      status = "ready";
      render();
    } catch {
      if (!isCurrentResponse(getContext(), generation)) return;
      status = "loadFailed";
      render();
    }
  }

  async function reloadProjects() {
    if (!bridge) return;
    const context = getContext();
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const loaded = await loadProjects();
      const currentContext = getContext();
      if (!isCurrentResponse(currentContext, startGeneration, projectId))
        return;
      projects = [...loaded];
      const current = projects.find(
        (project) => project.projectId === currentContext.projectId,
      );
      if (current) {
        setContext({
          ...currentContext,
          revisionId: current.revisionId,
          revisionNumber: current.revisionNumber,
        });
      }
    } catch {
      // Keep the last confirmed project projection; the next explicit reload can recover.
    }
    render();
  }

  return {
    get projects() {
      return projects;
    },
    get status() {
      return status;
    },
    load,
    reloadProjects,
  };
}
