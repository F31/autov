import { element } from "../dom.mjs";
import { createFilterBar } from "../components/filter-bar.mjs";
import { renderPageHeader } from "../components/page-header.mjs";
import { renderStatePanel } from "../components/state-panel.mjs";

const PROJECT_STATE_TONES = Object.freeze({
  active: "ok",
  archived: "warn",
  recycled: "neutral",
});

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
  onOpen,
}) {
  const nodes = [];
  nodes.push(
    renderPageHeader({
      document,
      copy,
      titleKey: "projects.title",
      subtitleKey: "projects.subtitle",
    }),
  );
  if (newProjectForm) nodes.push(newProjectForm);

  const toolbar = element(document, "div");
  toolbar.className = "page-toolbar";
  const filters = element(document, "div");
  filters.className = "page-toolbar-group";
  filters.append(
    createFilterBar(document, {
      label: copy("projects.filtersLabel"),
      options: [
        ...["all", "active", "archived", "recycled"].map((key) => ({
          label: copy(`projects.filter.${key}`),
          pressed: stateFilter === key,
          onSelect: () => onStateFilter(key),
        })),
        {
          label: copy("projects.draftsOnly"),
          pressed: draftsOnly,
          onSelect: () => onToggleDrafts(),
        },
      ],
    }),
  );
  if (stateFilter !== "all" || draftsOnly) {
    const clearProjectFilters = element(
      document,
      "button",
      copy("projects.clearFilters"),
    );
    clearProjectFilters.type = "button";
    clearProjectFilters.className = "quiet";
    clearProjectFilters.addEventListener("click", () => onClearFilters());
    filters.append(clearProjectFilters);
  }
  const controls = element(document, "div");
  controls.className = "page-toolbar-group page-toolbar-controls";
  const search = element(document, "input");
  search.type = "search";
  search.className = "project-search";
  search.value = query;
  search.placeholder = copy("projects.searchPlaceholder");
  search.setAttribute("aria-label", copy("projects.searchLabel"));
  markFocusable(search, "projects.search");
  search.addEventListener("input", () => onQueryChange(search.value));
  controls.append(search);
  if (query) {
    const clearSearch = element(
      document,
      "button",
      copy("projects.clearSearch"),
    );
    clearSearch.type = "button";
    clearSearch.className = "quiet";
    clearSearch.addEventListener("click", () => onClearQuery());
    controls.append(clearSearch);
  }
  const viewToggle = element(document, "div");
  viewToggle.className = "project-view-toggle";
  viewToggle.setAttribute("role", "group");
  viewToggle.setAttribute("aria-label", copy("projects.viewModeLabel"));
  for (const mode of ["grid", "list"]) {
    const viewButton = element(
      document,
      "button",
      copy(`projects.viewMode.${mode}`),
    );
    viewButton.type = "button";
    viewButton.className = "project-view-mode";
    viewButton.setAttribute("aria-pressed", String(viewMode === mode));
    markFocusable(viewButton, `projects.viewMode.${mode}`);
    viewButton.addEventListener("click", () => onViewModeChange(mode));
    viewToggle.append(viewButton);
  }
  controls.append(viewToggle);
  toolbar.append(filters, controls);
  nodes.push(toolbar);

  const filtered = projects
    .filter((project) =>
      project.name.toLowerCase().includes(query.trim().toLowerCase()),
    )
    .filter(
      (project) =>
        stateFilter === "all" || (project.state ?? "active") === stateFilter,
    )
    .filter(
      (project) => !draftsOnly || (project.draftSummary?.draft_count ?? 0) > 0,
    );
  const resultCount = element(
    document,
    "p",
    copy("projects.resultCount", { count: filtered.length }),
  );
  resultCount.className = "page-result-count";
  nodes.push(resultCount);
  if (filtered.length === 0) {
    const hasProjectFilter =
      query.trim().length > 0 || stateFilter !== "all" || draftsOnly;
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "empty",
        titleKey: "projects.empty",
        hintKey: hasProjectFilter
          ? "projects.emptyFilteredHint"
          : "projects.emptyHint",
      }),
    );
  } else {
    const grid = element(document, "div");
    grid.className = viewMode === "list" ? "project-list" : "project-grid";
    for (const project of filtered) {
      const card = element(document, "article");
      card.className =
        viewMode === "list" ? "project-card project-card-list" : "project-card";
      card.setAttribute(
        "data-card-initial",
        String(project.name ?? "?")
          .trim()
          .slice(0, 1)
          .toUpperCase(),
      );
      const projectState = project.state ?? "active";
      const heading = element(document, "h3", project.name);
      heading.className = "project-title";
      card.append(heading);

      const meta = element(document, "div");
      meta.className = "project-card-meta";
      const stateBadge = element(
        document,
        "span",
        copy(`projects.state.${projectState}`),
      );
      stateBadge.className = `badge badge-${PROJECT_STATE_TONES[projectState] ?? "neutral"} project-state`;
      meta.append(stateBadge);
      if (project.goal?.title)
        meta.append(
          element(
            document,
            "p",
            copy("projects.goal", { title: project.goal.title }),
          ),
        );
      if (project.updatedAtMs) {
        meta.append(
          element(
            document,
            "p",
            copy("projects.updatedAt", {
              value: new Date(project.updatedAtMs).toLocaleString(locale),
            }),
          ),
        );
      }
      card.append(meta);

      const draftCount = project.draftSummary?.draft_count ?? 0;
      const drafts = element(
        document,
        "p",
        draftCount === 0
          ? copy("drafts.none")
          : copy("drafts.count", { count: draftCount }),
      );
      drafts.className = "project-drafts";
      card.append(drafts);
      if (project.resumePosition?.view) {
        const resume = element(
          document,
          "p",
          copy("projects.resumeView", {
            view: copy(`nav.${project.resumePosition.view}`),
          }),
        );
        resume.className = "project-resume";
        card.append(resume);
      }

      if (renameId === project.projectId) {
        const renameForm = element(document, "div");
        renameForm.className = "project-rename-form";
        const nameInput = element(document, "input");
        nameInput.type = "text";
        nameInput.setAttribute("aria-label", copy("projects.renameLabel"));
        nameInput.value = renameValue;
        nameInput.addEventListener("input", () =>
          onRenameValue(nameInput.value),
        );
        const saveName = element(
          document,
          "button",
          copy("projects.renameSave"),
        );
        saveName.type = "button";
        saveName.className = "primary";
        saveName.addEventListener("click", () => onRenameSave(project));
        const cancelName = element(
          document,
          "button",
          copy("projects.renameCancel"),
        );
        cancelName.type = "button";
        cancelName.className = "secondary";
        cancelName.addEventListener("click", () => onRenameCancel());
        renameForm.append(nameInput, saveName, cancelName);
        card.append(renameForm);
      } else {
        const open = element(document, "button", copy("projects.continue"));
        open.className = "secondary project-continue";
        open.type = "button";
        open.addEventListener("click", () => onOpen(project));
        card.append(open);

        const more = element(document, "details");
        more.className = "project-more";
        const moreToggle = element(document, "summary", "•••");
        moreToggle.className = "project-more-toggle";
        moreToggle.setAttribute("aria-label", copy("projects.more"));
        more.append(moreToggle);
        const moreMenu = element(document, "div");
        moreMenu.className = "project-more-menu";
        const rename = element(document, "button", copy("projects.rename"));
        rename.type = "button";
        rename.className = "quiet";
        rename.addEventListener("click", () => onRenameStart(project));
        const copyProjectButton = element(
          document,
          "button",
          copy("projects.copy"),
        );
        copyProjectButton.type = "button";
        copyProjectButton.className = "quiet";
        copyProjectButton.addEventListener("click", () => onCopy(project));
        const stateButton = element(
          document,
          "button",
          projectState === "active"
            ? copy("projects.archive")
            : copy("projects.restore"),
        );
        stateButton.type = "button";
        stateButton.className = "quiet";
        stateButton.addEventListener("click", () =>
          onStateChange(
            project,
            projectState === "active" ? "archived" : "active",
          ),
        );
        moreMenu.append(rename, copyProjectButton, stateButton);
        if (projectState !== "recycled") {
          const recycleButton = element(
            document,
            "button",
            copy("projects.recycle"),
          );
          recycleButton.type = "button";
          recycleButton.className = "quiet danger";
          recycleButton.addEventListener("click", () =>
            onStateChange(project, "recycled"),
          );
          moreMenu.append(recycleButton);
        }
        more.append(moreMenu);
        card.append(more);
      }
      grid.append(card);
    }
    nodes.push(grid);
  }
  for (const state of [
    "renamed",
    "copied",
    "archived",
    "recycled",
    "restored",
    "empty",
    "failed",
  ]) {
    if (actionState === state)
      nodes.push(statusMessage(document, copy(`projects.action.${state}`)));
  }
  return nodes;
}
