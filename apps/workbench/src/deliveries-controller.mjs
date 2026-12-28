/**
 * Delivery history state slice: current/all-project reports, filters, details
 * expansion and scope toggling. Host reads and project fallback are injected.
 */
export function createDeliveriesController({
  bridge,
  render,
  getContext,
  getProjects,
  loadAllProjects,
  isCurrentResponse,
}) {
  let deliveries = null;
  let deliveriesState = "idle";
  let scope = "project";
  let statusFilter = "all";
  let allDeliveries = [];
  let allDeliveriesState = "idle";
  let detailsOpenId = null;

  async function loadCurrent() {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    deliveriesState = "loading";
    render();
    try {
      const loaded = await bridge.listProjectDeliveries({ projectId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      deliveries = Array.isArray(loaded) ? loaded : [];
      deliveriesState = "ready";
    } catch {
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      deliveries = null;
      deliveriesState = "failed";
    }
    render();
  }

  async function loadAll() {
    if (!bridge) return;
    allDeliveriesState = "loading";
    render();
    try {
      const projects = getProjects();
      const targetProjects =
        projects.length > 0 ? projects : await loadAllProjects();
      const results = await Promise.all(
        targetProjects.map(async (project) => ({
          project,
          reports: await bridge.listProjectDeliveries({
            projectId: project.projectId,
          }),
        })),
      );
      allDeliveries = results.flatMap(({ project, reports }) =>
        (Array.isArray(reports) ? reports : []).map((report) => ({
          project,
          report,
        })),
      );
      allDeliveriesState = "ready";
    } catch {
      allDeliveries = [];
      allDeliveriesState = "failed";
    }
    render();
  }

  function toggleScope() {
    const context = getContext();
    if (scope === "all") {
      scope = "project";
      if (context.projectId) void loadCurrent();
      else render();
    } else {
      scope = "all";
      void loadAll();
    }
  }

  function setFilter(key) {
    statusFilter = key;
    render();
  }

  function clearFilters() {
    const context = getContext();
    scope = "project";
    statusFilter = "all";
    if (context.projectId) void loadCurrent();
    else render();
  }

  function toggleDetails(acceptanceId) {
    detailsOpenId = detailsOpenId === acceptanceId ? null : acceptanceId;
    render();
  }

  function reset() {
    deliveries = null;
    deliveriesState = "idle";
    scope = "project";
    statusFilter = "all";
    allDeliveries = [];
    allDeliveriesState = "idle";
    detailsOpenId = null;
  }

  return {
    get deliveries() {
      return deliveries;
    },
    get deliveriesState() {
      return deliveriesState;
    },
    get scope() {
      return scope;
    },
    get statusFilter() {
      return statusFilter;
    },
    get allDeliveries() {
      return allDeliveries;
    },
    get allDeliveriesState() {
      return allDeliveriesState;
    },
    get detailsOpenId() {
      return detailsOpenId;
    },
    loadCurrent,
    loadAll,
    toggleScope,
    setFilter,
    clearFilters,
    toggleDetails,
    reset,
  };
}
