import { element } from "../dom.mjs";
/**
 * Workbench project bar: project selector, project menu trigger, revision/save
 * badges, view tabs, checks and assistant entry. State/actions are injected.
 */
export function renderWorkbenchProjectBar({
  document,
  copy,
  markFocusable,
  projects,
  currentProjectId,
  statusReady,
  projectMenuOpen,
  revisionNumber,
  saveState,
  draftText,
  view,
  views,
  checks,
  leftPaneOpen = true,
  onSelectProject,
  onToggleMenu,
  onChangeView,
  onChecks,
  onToggleLeftPane = null,
  onExport = () => {},
  onCandidate = () => {},
  onToggleAssistant
}) {
  const projectSelect = element(document, "select");
  projectSelect.className = "project-select";
  markFocusable(projectSelect, "project");
  projectSelect.setAttribute("aria-label", copy("projects.label"));
  const placeholder = element(document, "option", projects.length ? copy("projects.choose") : copy("projects.none"));
  placeholder.value = "";
  projectSelect.append(placeholder);
  for (const item of projects) {
    const option = element(document, "option", item.name);
    option.value = item.projectId;
    option.selected = item.projectId === currentProjectId;
    projectSelect.append(option);
  }
  projectSelect.addEventListener("change", () => onSelectProject(projectSelect.value));

  const projectbar = element(document, "div");
  projectbar.className = "projectbar";
  projectbar.append(projectSelect);
  const project = projects.find((item) => item.projectId === currentProjectId);
  if (statusReady && currentProjectId) {
    const menuButton = element(document, "button", `${project?.name ?? ""} ▾`);
    menuButton.className = "menu-trigger";
    markFocusable(menuButton, "project.menu");
    menuButton.type = "button";
    menuButton.setAttribute("aria-label", copy("menu.open", { name: project?.name ?? "" }));
    menuButton.setAttribute("aria-expanded", String(projectMenuOpen));
    menuButton.addEventListener("click", () => onToggleMenu());
    projectbar.append(menuButton);
  }
  const revisionText = revisionNumber === null
    ? copy("editor.noRevision")
    : copy("editor.revision", { number: revisionNumber });
  const revisionBadge = element(document, "span", revisionText);
  revisionBadge.className = "revision-badge";
  projectbar.append(revisionBadge);
  const topSaveKey = saveState === "saving" ? "drafts.saving"
    : saveState === "saved" ? "drafts.savedUnadopted"
      : saveState === "failed" ? "drafts.saveFailed"
        : draftText.length > 0 ? "drafts.unsaved"
          : null;
  if (topSaveKey) {
    const saveBadge = element(document, "span", copy(topSaveKey));
    saveBadge.className = "save-badge";
    projectbar.append(saveBadge);
  }
  const nav = element(document, "nav");
  nav.className = "view-tabs";
  for (const item of views) {
    const button = element(document, "button", copy(`nav.${item}`));
    button.className = "view-tab";
    markFocusable(button, `view.${item}`);
    button.type = "button";
    button.setAttribute("aria-pressed", String(item === view));
    button.addEventListener("click", () => onChangeView(item));
    nav.append(button);
  }
  projectbar.append(nav);
  if (typeof onToggleLeftPane === "function") {
    const leftToggle = element(document, "button", copy(leftPaneOpen ? "leftPane.hide" : "leftPane.show"));
    leftToggle.className = "top-action left-toggle";
    leftToggle.type = "button";
    markFocusable(leftToggle, "left.toggle");
    leftToggle.setAttribute("aria-expanded", String(leftPaneOpen));
    leftToggle.setAttribute("aria-controls", "workbench-left-pane");
    leftToggle.addEventListener("click", () => onToggleLeftPane());
    projectbar.append(leftToggle);
  }
  const checkTop = element(document, "button", checks?.stale
    ? copy("checks.topButtonStale")
    : copy("checks.topButton", { count: checks?.counts?.total ?? 0 }));
  checkTop.className = "top-action";
  markFocusable(checkTop, "tool.checks");
  checkTop.type = "button";
  checkTop.addEventListener("click", () => onChecks());
  projectbar.append(checkTop);
  const candidateButton = element(document, "button", copy("candidates.open"));
  candidateButton.className = "top-action";
  markFocusable(candidateButton, "tool.candidate");
  candidateButton.type = "button";
  candidateButton.addEventListener("click", () => onCandidate());
  projectbar.append(candidateButton);
  const exportButton = element(document, "button", copy("export.label"));
  exportButton.className = "top-action";
  markFocusable(exportButton, "tool.export");
  exportButton.type = "button";
  exportButton.addEventListener("click", () => onExport());
  projectbar.append(exportButton);
  const assistantButton = element(document, "button", copy("assistant.open"));
  assistantButton.className = "top-action";
  assistantButton.type = "button";
  markFocusable(assistantButton, "assistant.open");
  assistantButton.addEventListener("click", () => onToggleAssistant());
  projectbar.append(assistantButton);
  return { projectbar, revisionText };
}
