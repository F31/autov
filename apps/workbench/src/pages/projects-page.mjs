import { element } from "../dom.mjs";
import { createFilterBar } from "../components/filter-bar.mjs";
import { renderStatePanel } from "../components/state-panel.mjs";

/**
 * Projects view. All project facts and filters are injected by the workbench;
 * Host mutations (rename/copy/state/create) stay behind callbacks.
 */
export function renderProjectsPage({
  document,
  copy,
  markFocusable,
  statusMessage,
  locale,
  projects,
  newProjectForm,
  query,
  stateFilter,
  draftsOnly,
  viewMode = "grid",
  actionState,
  renameId,
  renameValue,
  onQueryChange,
  onClearQuery,
  onStateFilter,
  onToggleDrafts,
  onViewModeChange = () => {},
  onClearFilters,
  onRenameStart,
  onRenameValue,
  onRenameSave,
  onRenameCancel,
  onCopy,
  onStateChange,
  onOpen
}) {
  const nodes = [];
  nodes.push(element(document, "h1", copy("projects.title")));
  if (newProjectForm) nodes.push(newProjectForm);
  const search = element(document, "input");
  search.type = "search";
  search.className = "project-search";
  search.value = query;
  search.placeholder = copy("projects.searchPlaceholder");
  search.setAttribute("aria-label", copy("projects.searchLabel"));
  markFocusable(search, "projects.search");
  search.addEventListener("input", () => onQueryChange(search.value));
  nodes.push(search);
  if (query) {
    const clearSearch = element(document, "button", copy("projects.clearSearch"));
    clearSearch.type = "button";
    clearSearch.addEventListener("click", () => onClearQuery());
    nodes.push(clearSearch);
  }
  nodes.push(createFilterBar(document, {
    label: copy("projects.filtersLabel"),
    options: [
      ...["all", "active", "archived", "recycled"].map((key) => ({
        label: copy(`projects.filter.${key}`),
        pressed: stateFilter === key,
        onSelect: () => onStateFilter(key)
      })),
      {
        label: copy("projects.draftsOnly"),
        pressed: draftsOnly,
        onSelect: () => onToggleDrafts()
      }
    ]
  }));
  if (stateFilter !== "all" || draftsOnly) {
    const clearProjectFilters = element(document, "button", copy("projects.clearFilters"));
    clearProjectFilters.type = "button";
    clearProjectFilters.addEventListener("click", () => onClearFilters());
    nodes.push(clearProjectFilters);
  }
  const filtered = projects
    .filter((project) => project.name.toLowerCase().includes(query.trim().toLowerCase()))
    .filter((project) => stateFilter === "all" || (project.state ?? "active") === stateFilter)
    .filter((project) => !draftsOnly || (project.draftSummary?.draft_count ?? 0) > 0);
  nodes.push(element(document, "p", copy("projects.resultCount", { count: filtered.length })));
  const viewToggle = element(document, "div");
  viewToggle.className = "project-view-toggle";
  viewToggle.setAttribute("role", "group");
  viewToggle.setAttribute("aria-label", copy("projects.viewModeLabel"));
  for (const mode of ["grid", "list"]) {
    const viewButton = element(document, "button", copy(`projects.viewMode.${mode}`));
    viewButton.type = "button";
    viewButton.className = "project-view-mode";
    viewButton.setAttribute("aria-pressed", String(viewMode === mode));
    markFocusable(viewButton, `projects.viewMode.${mode}`);
    viewButton.addEventListener("click", () => onViewModeChange(mode));
    viewToggle.append(viewButton);
  }
  nodes.push(viewToggle);
  if (filtered.length === 0) {
    const hasProjectFilter = query.trim().length > 0 || stateFilter !== "all" || draftsOnly;
    nodes.push(renderStatePanel({
      document,
      copy,
      tone: "empty",
      titleKey: "projects.empty",
      hintKey: hasProjectFilter ? "projects.emptyFilteredHint" : "projects.emptyHint"
    }));
  } else {
    const grid = element(document, "div");
    grid.className = viewMode === "list" ? "project-list" : "project-grid";
    for (const project of filtered) {
      const card = element(document, "article");
      card.className = viewMode === "list" ? "project-card project-card-list" : "project-card";
      card.setAttribute("data-card-initial", String(project.name ?? "?").trim().slice(0, 1).toUpperCase());
      card.append(element(document, "h3", project.name));
      card.append(element(document, "p", copy(`projects.state.${project.state ?? "active"}`)));
      if (project.goal?.title) card.append(element(document, "p", copy("projects.goal", { title: project.goal.title })));
      if (project.updatedAtMs) {
        card.append(element(document, "p", copy("projects.updatedAt", {
          value: new Date(project.updatedAtMs).toLocaleString(locale)
        })));
      }
      if (renameId === project.projectId) {
        const nameInput = element(document, "input");
        nameInput.type = "text";
        nameInput.setAttribute("aria-label", copy("projects.renameLabel"));
        nameInput.value = renameValue;
        nameInput.addEventListener("input", () => onRenameValue(nameInput.value));
        const saveName = element(document, "button", copy("projects.renameSave"));
        saveName.type = "button";
        saveName.addEventListener("click", () => onRenameSave(project));
        const cancelName = element(document, "button", copy("projects.renameCancel"));
        cancelName.type = "button";
        cancelName.addEventListener("click", () => onRenameCancel());
        card.append(nameInput, saveName, cancelName);
      } else {
        const rename = element(document, "button", copy("projects.rename"));
        rename.type = "button";
        rename.addEventListener("click", () => onRenameStart(project));
        const copyProjectButton = element(document, "button", copy("projects.copy"));
        copyProjectButton.type = "button";
        copyProjectButton.addEventListener("click", () => onCopy(project));
        const state = project.state ?? "active";
        const stateButton = element(document, "button", state === "active"
          ? copy("projects.archive")
          : copy("projects.restore"));
        stateButton.type = "button";
        stateButton.addEventListener("click", () => onStateChange(project, state === "active" ? "archived" : "active"));
        const recycleButton = state === "recycled"
          ? null
          : element(document, "button", copy("projects.recycle"));
        if (recycleButton) {
          recycleButton.type = "button";
          recycleButton.addEventListener("click", () => onStateChange(project, "recycled"));
        }
        card.append(rename, copyProjectButton, stateButton);
        if (recycleButton) card.append(recycleButton);
      }
      const draftCount = project.draftSummary?.draft_count ?? 0;
      card.append(element(document, "p", draftCount === 0
        ? copy("drafts.none")
        : copy("drafts.count", { count: draftCount })));
      if (project.resumePosition?.view) {
        card.append(element(document, "p", copy("projects.resumeView", {
          view: copy(`nav.${project.resumePosition.view}`)
        })));
      }
      const open = element(document, "button", copy("projects.continue"));
      open.className = "primary";
      open.type = "button";
      open.addEventListener("click", () => onOpen(project));
      card.append(open);
      grid.append(card);
    }
    nodes.push(grid);
  }
  for (const state of ["renamed", "copied", "archived", "recycled", "restored", "empty", "failed"]) {
    if (actionState === state) nodes.push(statusMessage(document, copy(`projects.action.${state}`)));
  }
  return nodes;
}
