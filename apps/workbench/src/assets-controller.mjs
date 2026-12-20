/**
 * Asset library state/action slice: search/filter query state, project asset
 * references, purposes and attach/detach lifecycle. Host calls are injected.
 */
export function createAssetsController({ bridge, actorId, render, getContext, isCurrentResponse, requestNonce }) {
  let library = [];
  let libraryState = "idle";
  let query = "";
  let availabilityFilter = "all";
  let scopeFilter = "all";
  let purposes = {};
  let projectAssets = [];
  let actionState = "idle";

  async function loadLibrary() {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    libraryState = "loading";
    render();
    try {
      const loaded = await bridge.searchAssetLibrary({
        projectId,
        query,
        includeUnavailable: true
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      library = Array.isArray(loaded) ? loaded : [];
      libraryState = "ready";
      void loadProjectAssets();
    } catch {
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      library = [];
      libraryState = "failed";
    }
    render();
  }

  async function loadProjectAssets() {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const loaded = await bridge.listProjectAssets({ projectId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      projectAssets = Array.isArray(loaded) ? loaded : [];
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) projectAssets = [];
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function toggleReference(asset, attached, purpose = "editing") {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    actionState = "attaching";
    render();
    try {
      if (attached) {
        await bridge.detachAsset({
          actorId,
          projectId,
          assetId: asset.asset_id,
          contentHash: asset.content_hash,
          purpose
        });
      } else {
        await bridge.attachAsset({
          actorId,
          projectId,
          assetId: asset.asset_id,
          contentHash: asset.content_hash,
          purpose,
          requestKey: `workbench-asset-${requestNonce()}`
        });
      }
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      actionState = attached ? "detached" : "attached";
      await loadProjectAssets();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) actionState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  function setQuery(value) {
    query = value;
    void loadLibrary();
  }

  function clearSearch() {
    query = "";
    void loadLibrary();
  }

  function setAvailabilityFilter(key) {
    availabilityFilter = key;
    render();
  }

  function setScopeFilter(key) {
    scopeFilter = key;
    render();
  }

  function clearFilters() {
    query = "";
    availabilityFilter = "all";
    scopeFilter = "all";
    void loadLibrary();
  }

  function setPurpose(assetId, value) {
    purposes[assetId] = value;
    render();
  }

  function reset() {
    library = [];
    libraryState = "idle";
    query = "";
    availabilityFilter = "all";
    scopeFilter = "all";
    purposes = {};
    projectAssets = [];
    actionState = "idle";
  }

  return {
    get library() { return library; },
    get libraryState() { return libraryState; },
    get query() { return query; },
    get availabilityFilter() { return availabilityFilter; },
    get scopeFilter() { return scopeFilter; },
    get purposes() { return purposes; },
    get projectAssets() { return projectAssets; },
    get actionState() { return actionState; },
    loadLibrary,
    loadProjectAssets,
    toggleReference,
    setQuery,
    clearSearch,
    setAvailabilityFilter,
    setScopeFilter,
    clearFilters,
    setPurpose,
    reset
  };
}
