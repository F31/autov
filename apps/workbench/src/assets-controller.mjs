/**
 * Asset library state/action slice: search/filter query state, project asset
 * references, purposes and attach/detach lifecycle. Host calls are injected.
 */
export function createAssetsController({
  bridge,
  actorId,
  render,
  getContext,
  isCurrentResponse,
  requestNonce,
}) {
  let library = [];
  let libraryState = "idle";
  let query = "";
  let availabilityFilter = "all";
  let scopeFilter = "all";
  let purposes = {};
  let projectAssets = [];
  let actionState = "idle";
  let thumbnails = {};
  let thumbnailToken = 0;

  async function loadThumbnails(
    entries,
    context,
    startGeneration,
    projectId,
    token,
  ) {
    if (typeof bridge.getAsset !== "function") return;
    const candidates = entries.filter((entry) => {
      const mediaType = String(entry?.asset?.media_type ?? "").toLowerCase();
      return (
        (mediaType.startsWith("image/") || mediaType.startsWith("video/")) &&
        typeof entry?.asset?.asset_id === "string"
      );
    });
    if (candidates.length === 0) return;
    const loaded = await Promise.all(
      candidates.map(async (entry) => {
        try {
          const detail = await bridge.getAsset({
            assetId: entry.asset.asset_id,
          });
          const thumbnail = (detail?.representations ?? []).find(
            (representation) =>
              representation.representation_kind === "thumbnail" &&
              typeof representation.content_hash === "string",
          );
          return thumbnail
            ? [
                entry.asset.asset_id,
                {
                  content_hash: thumbnail.content_hash,
                  media_type: thumbnail.media_type ?? "image/png",
                },
              ]
            : null;
        } catch {
          return null;
        }
      }),
    );
    if (
      token !== thumbnailToken ||
      !isCurrentResponse(context, startGeneration, projectId)
    )
      return;
    const next = { ...thumbnails };
    for (const pair of loaded) if (pair) next[pair[0]] = pair[1];
    thumbnails = next;
    render();
  }

  async function loadLibrary() {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    const token = ++thumbnailToken;
    libraryState = "loading";
    render();
    try {
      const loaded = await bridge.searchAssetLibrary({
        projectId,
        query,
        includeUnavailable: true,
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      library = Array.isArray(loaded) ? loaded : [];
      libraryState = "ready";
      void loadProjectAssets();
      void loadThumbnails(library, context, startGeneration, projectId, token);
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
      if (isCurrentResponse(context, startGeneration, projectId))
        projectAssets = [];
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
          purpose,
        });
      } else {
        await bridge.attachAsset({
          actorId,
          projectId,
          assetId: asset.asset_id,
          contentHash: asset.content_hash,
          purpose,
          requestKey: `workbench-asset-${requestNonce()}`,
        });
      }
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      actionState = attached ? "detached" : "attached";
      await loadProjectAssets();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId))
        actionState = "failed";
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
    thumbnailToken += 1;
    library = [];
    libraryState = "idle";
    query = "";
    availabilityFilter = "all";
    scopeFilter = "all";
    purposes = {};
    projectAssets = [];
    actionState = "idle";
    thumbnails = {};
  }

  return {
    get library() {
      return library;
    },
    get libraryState() {
      return libraryState;
    },
    get query() {
      return query;
    },
    get availabilityFilter() {
      return availabilityFilter;
    },
    get scopeFilter() {
      return scopeFilter;
    },
    get purposes() {
      return purposes;
    },
    get projectAssets() {
      return projectAssets;
    },
    get thumbnails() {
      return thumbnails;
    },
    get actionState() {
      return actionState;
    },
    loadLibrary,
    loadProjectAssets,
    toggleReference,
    setQuery,
    clearSearch,
    setAvailabilityFilter,
    setScopeFilter,
    clearFilters,
    setPurpose,
    reset,
  };
}
