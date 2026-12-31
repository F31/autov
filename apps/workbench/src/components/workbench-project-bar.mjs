import { element } from "../dom.mjs";
/**
 * Workbench project bar: three groups — project identity (name + version/save
 * badges), pill view switcher and the tool action group where export is the
 * single primary action. Every navigation/action intent is injected.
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
  canUndo = false,
  canRedo = false,
  onUndo = () => {},
  onRedo = () => {},
  onOpenProjects = null,
  onToggleMenu,
  onChangeView,
  onChecks,
  onToggleLeftPane = null,
  onExport = () => {},
  onCandidate = () => {},
  onToggleAssistant,
  aiAvailable = false,
}) {
  const projectbar = element(document, "div");
  projectbar.className = "projectbar";
  if (typeof onOpenProjects === "function") {
    const back = element(document, "button");
    const backGlyph = element(document, "span", "←");
    backGlyph.setAttribute("aria-hidden", "true");
    back.append(backGlyph);
    back.type = "button";
    back.className = "project-back icon-action";
    back.setAttribute("aria-label", copy("editor.backToProjects"));
    markFocusable(back, "project.back");
    back.addEventListener("click", () => onOpenProjects());
    projectbar.append(back);
  }

  if (typeof onToggleLeftPane === "function" && !leftPaneOpen) {
    const leftToggle = element(document, "button");
    leftToggle.className = "top-action icon-action left-toggle";
    leftToggle.type = "button";
    markFocusable(leftToggle, "left.toggle");
    leftToggle.setAttribute("data-icon", "panel");
    leftToggle.setAttribute("aria-label", copy("leftPane.show"));
    leftToggle.title = copy("leftPane.show");
    leftToggle.setAttribute("aria-expanded", String(leftPaneOpen));
    leftToggle.setAttribute("aria-controls", "workbench-left-pane");
    leftToggle.addEventListener("click", () => onToggleLeftPane());
    projectbar.append(leftToggle);
  }

  const project = projects.find((item) => item.projectId === currentProjectId);
  const crumb = element(document, "div");
  crumb.className = "projectcrumb";
  if (statusReady && currentProjectId) {
    const menuButton = element(document, "button", `${project?.name ?? ""} ▾`);
    menuButton.className = "menu-trigger project-name";
    menuButton.type = "button";
    markFocusable(menuButton, "project.menu");
    menuButton.setAttribute(
      "aria-label",
      copy("menu.open", { name: project?.name ?? "" }),
    );
    menuButton.setAttribute("aria-expanded", String(projectMenuOpen));
    menuButton.addEventListener("click", () => onToggleMenu());
    crumb.append(menuButton);
  }
  const meta = element(document, "div");
  meta.className = "projectcrumb-meta";
  const hasRevision = revisionNumber !== null && revisionNumber !== undefined;
  const revisionText = hasRevision
    ? copy("editor.revision", { number: revisionNumber })
    : copy("editor.noRevision");
  const revisionBadge = element(document, "span", revisionText);
  revisionBadge.className = `revision-badge badge ${hasRevision ? "badge-neutral" : "badge-warn"}`;
  meta.append(revisionBadge);
  const saveBadge = saveStatusBadge(
    document,
    copy,
    saveState,
    draftText,
    hasRevision,
  );
  if (saveBadge) meta.append(saveBadge);
  crumb.append(meta);
  projectbar.append(crumb);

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

  const actions = element(document, "div");
  actions.className = "projectbar-actions";
  const undoButton = element(document, "button");
  const undoGlyph = element(document, "span", "↶");
  undoGlyph.setAttribute("aria-hidden", "true");
  undoButton.append(undoGlyph);
  undoButton.className = "top-action icon-action history-action";
  undoButton.type = "button";
  undoButton.disabled = !canUndo;
  undoButton.setAttribute("aria-label", copy("history.undo"));
  undoButton.setAttribute("aria-keyshortcuts", "Control+Z Meta+Z");
  undoButton.title = copy(canUndo ? "history.undo" : "history.undoUnavailable");
  markFocusable(undoButton, "history.undo");
  undoButton.addEventListener("click", () => onUndo());
  const redoButton = element(document, "button");
  const redoGlyph = element(document, "span", "↷");
  redoGlyph.setAttribute("aria-hidden", "true");
  redoButton.append(redoGlyph);
  redoButton.className = "top-action icon-action history-action";
  redoButton.type = "button";
  redoButton.disabled = !canRedo;
  redoButton.setAttribute("aria-label", copy("history.redo"));
  redoButton.setAttribute(
    "aria-keyshortcuts",
    "Control+Shift+Z Meta+Shift+Z Control+Y",
  );
  redoButton.title = copy(canRedo ? "history.redo" : "history.redoUnavailable");
  markFocusable(redoButton, "history.redo");
  redoButton.addEventListener("click", () => onRedo());

  let assistantButton = null;
  if (aiAvailable === true) {
    assistantButton = element(document, "button", copy("assistant.open"));
    assistantButton.className = "top-action quiet-action assistant-action";
    assistantButton.setAttribute("data-icon", "assistant");
    assistantButton.setAttribute("aria-label", copy("assistant.open"));
    assistantButton.title = copy("assistant.open");
    assistantButton.type = "button";
    markFocusable(assistantButton, "assistant.open");
    assistantButton.addEventListener("click", () => onToggleAssistant());
  }

  const candidateButton = element(document, "button", copy("candidates.open"));
  candidateButton.className = "top-action quiet-action";
  candidateButton.setAttribute("data-icon", "candidates");
  candidateButton.setAttribute("aria-label", copy("candidates.open"));
  candidateButton.title = copy("candidates.open");
  markFocusable(candidateButton, "tool.candidate");
  candidateButton.type = "button";
  candidateButton.addEventListener("click", () => onCandidate());

  const checkLabel = checks?.stale
    ? copy("checks.topButtonStale")
    : copy("checks.topButton", { count: checks?.counts?.total ?? 0 });
  const checkTone = checks?.stale
    ? " is-stale"
    : (checks?.counts?.total ?? 0) > 0
      ? " has-issues"
      : " is-clear";
  const checkTop = element(document, "button", checkLabel);
  checkTop.className = `top-action secondary-action check-action${checkTone}`;
  checkTop.setAttribute("data-icon", "checks");
  checkTop.setAttribute("aria-label", checkLabel);
  checkTop.title = checkLabel;
  markFocusable(checkTop, "tool.checks");
  checkTop.type = "button";
  checkTop.addEventListener("click", () => onChecks());

  const exportButton = element(document, "button", copy("export.label"));
  exportButton.className = "top-action primary export-action";
  exportButton.setAttribute("data-icon", "export");
  exportButton.setAttribute("aria-label", copy("export.label"));
  exportButton.title = copy("export.label");
  markFocusable(exportButton, "tool.export");
  exportButton.type = "button";
  exportButton.addEventListener("click", () => onExport());

  actions.append(
    undoButton,
    redoButton,
    ...(assistantButton ? [assistantButton] : []),
    candidateButton,
    checkTop,
    exportButton,
  );
  projectbar.append(actions);
  return { projectbar, revisionText };
}

function saveStatusBadge(document, copy, saveState, draftText, hasRevision) {
  let key = null;
  let tone = "neutral";
  if (saveState === "saving") {
    key = "drafts.saving";
    tone = "info";
  } else if (saveState === "saved") {
    key = "drafts.savedUnadopted";
    tone = "warn";
  } else if (saveState === "failed") {
    key = "drafts.saveFailed";
    tone = "danger";
  } else if (String(draftText ?? "").length > 0) {
    key = "drafts.unsaved";
    tone = "warn";
  } else if (hasRevision) {
    key = "editor.savedLocal";
    tone = "ok";
  }
  if (!key) return null;
  const badge = element(document, "span", copy(key));
  badge.className = `save-badge badge badge-${tone}`;
  badge.setAttribute("role", "status");
  return badge;
}
