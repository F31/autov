/**
 * Project jobs state/action slice: list loading, filter, cancellation outcome
 * and detail loading. Host calls and render/context access are injected.
 */
export function createJobsController({
  bridge,
  render,
  getContext,
  isCurrentResponse,
}) {
  let jobs = [];
  let state = "idle";
  let filter = "all";
  let cancelState = "idle";
  let cancelOutcome = null;
  let detailId = null;
  let details = null;
  let detailState = "idle";

  async function load() {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    state = "loading";
    render();
    try {
      const loaded = await bridge.listProjectJobs({ projectId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      jobs = Array.isArray(loaded) ? loaded : [];
      state = "ready";
    } catch {
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      jobs = [];
      state = "failed";
    }
    render();
  }

  async function cancel(job) {
    const context = getContext();
    if (!bridge || !context.projectId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    cancelState = "cancelling";
    render();
    try {
      const outcome = await bridge.cancelJob({ jobId: job.job_id });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      cancelOutcome = typeof outcome === "string" ? outcome : "unknown";
      cancelState = "done";
      await load();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId))
        cancelState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function toggleDetail(job) {
    const context = getContext();
    if (!bridge || !context.projectId) return;
    if (detailId === job.job_id) {
      detailId = null;
      details = null;
      detailState = "idle";
      render();
      return;
    }
    const projectId = context.projectId;
    const startGeneration = context.generation;
    detailId = job.job_id;
    details = null;
    detailState = "loading";
    render();
    try {
      const result = await bridge.getJobResult({ jobId: job.job_id });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      details = result;
      detailState = "ready";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId))
        detailState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  function setFilter(key) {
    filter = key;
    render();
  }

  function clearFilters() {
    filter = "all";
    render();
  }

  function reset() {
    jobs = [];
    state = "idle";
    filter = "all";
    cancelState = "idle";
    cancelOutcome = null;
    detailId = null;
    details = null;
    detailState = "idle";
  }

  return {
    get jobs() {
      return jobs;
    },
    get state() {
      return state;
    },
    get filter() {
      return filter;
    },
    get cancelState() {
      return cancelState;
    },
    get cancelOutcome() {
      return cancelOutcome;
    },
    get detailId() {
      return detailId;
    },
    get details() {
      return details;
    },
    get detailState() {
      return detailState;
    },
    load,
    cancel,
    toggleDetail,
    setFilter,
    clearFilters,
    reset,
  };
}
