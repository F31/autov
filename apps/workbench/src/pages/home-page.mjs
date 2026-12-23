import { element } from "../dom.mjs";
import { renderStatePanel } from "../components/state-panel.mjs";
/**
 * Home view. Recent projects are ordered from the dynamic project summary
 * returned by Host; no sample project content lives here.
 */
export function renderHomePage({
  document,
  copy,
  locale,
  projects,
  lastProjectId = null,
  newProjectForm,
  onOpenProject,
  onOpenProjects,
  onOpenMaterials = () => {}
}) {
  const nodes = [];
  const hero = element(document, "section");
  hero.className = "home-hero";
  hero.append(
    element(document, "p", copy("home.kicker")),
    element(document, "h1", copy("home.title")),
    element(document, "p", copy("home.lead"))
  );
  nodes.push(hero);
  const start = element(document, "section");
  start.className = "home-entry-grid";
  start.setAttribute("aria-label", copy("home.startLabel"));
  if (newProjectForm) {
    const goalCard = element(document, "section");
    goalCard.className = "home-entry-card home-goal-entry";
    goalCard.append(newProjectForm);
    start.append(goalCard);
  }
  const importCard = element(document, "section");
  importCard.className = "home-entry-card home-import-card";
  const importHead = element(document, "div");
  importHead.className = "home-entry-head";
  importHead.append(element(document, "h2", copy("home.importTitle")));
  const importBadge = element(document, "span", copy("home.importBadge"));
  importBadge.className = "home-entry-badge";
  importHead.append(importBadge);
  importCard.append(importHead, element(document, "p", copy("home.importNote")));
  const openMaterials = element(document, "button", copy("home.openMaterials"));
  openMaterials.type = "button";
  openMaterials.className = "outline";
  openMaterials.addEventListener("click", () => onOpenMaterials());
  importCard.append(openMaterials);
  start.append(importCard);
  nodes.push(start);
  nodes.push(element(document, "h2", copy("home.recent")));
  if (projects.length === 0) {
    nodes.push(renderStatePanel({
      document,
      copy,
      tone: "empty",
      titleKey: "projects.empty",
      hintKey: "projects.emptyHint"
    }));
  } else {
    const grid = element(document, "div");
    grid.className = "project-grid";
    const recentProjects = [...projects].sort((left, right) =>
      (right.updatedAtMs ?? 0) - (left.updatedAtMs ?? 0)
    );
    for (const project of recentProjects.slice(0, 6)) {
      const card = element(document, "button", project.name);
      card.className = "project-card";
      card.type = "button";
      card.setAttribute("data-card-initial", String(project.name ?? "?").trim().slice(0, 1).toUpperCase());
      if (lastProjectId && project.projectId === lastProjectId) {
        const marker = element(document, "span", copy("home.lastEdited"));
        marker.className = "last-edited-badge";
        card.append(marker);
      }
      card.append(element(document, "span", project.revisionNumber === null
        ? copy("editor.noRevision")
        : copy("editor.revision", { number: project.revisionNumber })));
      if (project.goal?.title) card.append(element(document, "span", copy("projects.goal", { title: project.goal.title })));
      if (project.updatedAtMs) {
        card.append(element(document, "span", copy("projects.updatedAt", {
          value: new Date(project.updatedAtMs).toLocaleString(locale)
        })));
      }
      card.addEventListener("click", () => onOpenProject(project));
      grid.append(card);
    }
    nodes.push(grid);
  }
  const openAll = element(document, "button", copy("home.openProjects"));
  openAll.type = "button";
  openAll.addEventListener("click", () => onOpenProjects());
  nodes.push(openAll);
  return nodes;
}
