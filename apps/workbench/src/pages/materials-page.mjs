import { element } from "../dom.mjs";
import { createFilterBar } from "../components/filter-bar.mjs";
import { renderAssetCard } from "../components/asset-card.mjs";
import { renderPageHeader } from "../components/page-header.mjs";
import { renderStatePanel } from "../components/state-panel.mjs";

/**
 * Asset library view. Search results, references, scopes and detail are Host
 * facts injected by the workbench; all queries/mutations stay callbacks.
 */
export function renderMaterialsPage({
  document,
  copy,
  markFocusable,
  statusMessage,
  pageProject,
  projects,
  hasProject,
  query,
  availabilityFilter,
  scopeFilter,
  assetLibrary,
  assetsState,
  thumbnails = {},
  projectAssets,
  purposes,
  detailId,
  detailState,
  detail,
  mediaUrl,
  actionState,
  onQueryChange,
  onClearSearch,
  onAvailabilityFilter,
  onScopeFilter,
  onClearFilters,
  onPurposeChange,
  onToggleReference,
  onToggleDetail,
  onRetry = null,
}) {
  const nodes = [];
  nodes.push(
    renderPageHeader({
      document,
      copy,
      titleKey: "materials.title",
      subtitleKey: "materials.subtitle",
      project: pageProject,
    }),
  );
  if (!hasProject) {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "info",
        titleKey: "materials.chooseProject",
        hintKey: "state.chooseProjectHint",
      }),
    );
    return nodes;
  }
  const importHint = element(document, "p", copy("materials.importHint"));
  importHint.className = "page-hint";
  nodes.push(importHint);

  const toolbar = element(document, "div");
  toolbar.className = "page-toolbar";
  const filters = element(document, "div");
  filters.className = "page-toolbar-group";
  filters.append(
    createFilterBar(document, {
      label: copy("materials.filterLabel"),
      options: ["all", "available", "unavailable"].map((key) => ({
        label: copy(
          key === "all" ? "materials.filter.all" : `materials.${key}`,
        ),
        pressed: availabilityFilter === key,
        onSelect: () => onAvailabilityFilter(key),
      })),
    }),
  );
  filters.append(
    createFilterBar(document, {
      label: copy("materials.scopeFilterLabel"),
      options: ["all", "workspace", "project"].map((key) => ({
        label: copy(
          key === "all"
            ? "materials.scopeFilter.all"
            : `materials.scope.${key}`,
        ),
        pressed: scopeFilter === key,
        onSelect: () => onScopeFilter(key),
      })),
    }),
  );
  if (query || availabilityFilter !== "all" || scopeFilter !== "all") {
    const clearFilters = element(
      document,
      "button",
      copy("materials.clearFilters"),
    );
    clearFilters.type = "button";
    clearFilters.className = "quiet";
    clearFilters.addEventListener("click", () => onClearFilters());
    filters.append(clearFilters);
  }
  const controls = element(document, "div");
  controls.className = "page-toolbar-group page-toolbar-controls";
  const search = element(document, "input");
  search.type = "search";
  search.className = "project-search";
  search.value = query;
  search.placeholder = copy("materials.searchPlaceholder");
  search.setAttribute("aria-label", copy("materials.searchLabel"));
  markFocusable(search, "materials.search");
  search.addEventListener("input", () => onQueryChange(search.value));
  controls.append(search);
  if (query) {
    const clearSearch = element(
      document,
      "button",
      copy("materials.clearSearch"),
    );
    clearSearch.type = "button";
    clearSearch.className = "quiet";
    clearSearch.addEventListener("click", () => onClearSearch());
    controls.append(clearSearch);
  }
  toolbar.append(filters, controls);
  nodes.push(toolbar);
  const visibleAssets = assetLibrary
    .filter((entry) => {
      if (availabilityFilter === "all") return true;
      if (availabilityFilter === "available") return entry.available === true;
      return entry.available === false;
    })
    .filter(
      (entry) =>
        scopeFilter === "all" ||
        (entry.access_scope?.kind ?? "") === scopeFilter,
    );
  if (assetsState === "ready") {
    nodes.push(
      element(
        document,
        "p",
        copy("materials.resultCount", { count: visibleAssets.length }),
      ),
    );
  }
  if (assetsState === "loading" || assetsState === "idle") {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "loading",
        titleKey: "status.loading",
        hintKey: "materials.loadingHint",
        busy: true,
      }),
    );
  } else if (assetsState === "failed") {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        markFocusable,
        tone: "error",
        titleKey: "materials.loadFailed",
        hintKey: "materials.loadFailedHint",
        actionLabelKey: "status.retry",
        onAction: onRetry,
        actionFocusKey: "materials.retry",
      }),
    );
  } else if (visibleAssets.length === 0) {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "empty",
        titleKey: "materials.empty",
        hintKey: "materials.emptyHint",
      }),
    );
  } else {
    const grid = element(document, "div");
    grid.className = "asset-grid";
    for (const entry of visibleAssets) {
      const asset = entry.asset ?? {};
      const purpose = purposes[asset.asset_id] ?? "editing";
      const attached = projectAssets.some(
        (projectAsset) =>
          projectAsset.reference?.asset_id === asset.asset_id &&
          projectAsset.reference?.content_hash === asset.content_hash &&
          projectAsset.reference?.purpose === purpose,
      );
      const owner =
        entry.access_scope?.kind === "project" && entry.owner_project_id
          ? (projects.find(
              (project) => project.projectId === entry.owner_project_id,
            )?.name ?? entry.owner_project_id)
          : null;
      grid.append(
        renderAssetCard({
          document,
          copy,
          markFocusable,
          statusMessage,
          entry,
          ownerName: owner,
          purpose,
          attached,
          detailOpen: detailId === asset.asset_id,
          detailState,
          detail,
          mediaUrl,
          thumbnail: thumbnails[asset.asset_id] ?? null,
          onPurposeChange: (value) => onPurposeChange(asset.asset_id, value),
          onToggleReference,
          onToggleDetail,
        }),
      );
    }
    nodes.push(grid);
  }
  for (const state of ["attaching", "attached", "detached", "failed"]) {
    if (actionState !== state) continue;
    const key =
      state === "attaching"
        ? "materials.attaching"
        : state === "attached"
          ? "materials.attached"
          : state === "detached"
            ? "materials.detached"
            : "materials.actionFailed";
    nodes.push(statusMessage(document, copy(key)));
  }
  return nodes;
}
