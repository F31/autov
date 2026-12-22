import { element } from "../dom.mjs";

/** Creative brief surface built from the real Host VideoGoalSpec fields only. */
export function renderBriefWorkspace({ document, copy, goal }) {
  const workspace = element(document, "section");
  workspace.className = "creative-surface brief-workspace";
  workspace.setAttribute("aria-label", copy("briefWorkspace.title"));
  const head = element(document, "div");
  head.className = "creative-head";
  const headCopy = element(document, "div");
  headCopy.append(
    element(document, "h2", copy("briefWorkspace.title")),
    element(document, "p", copy("briefWorkspace.hint"))
  );
  head.append(headCopy);

  const goalCard = element(document, "div");
  goalCard.className = "creative-form";
  goalCard.append(element(document, "h3", copy("briefWorkspace.goal")));
  if (goal) {
    goalCard.append(element(document, "p", goal.title ?? copy("briefWorkspace.untitled")));
    goalCard.append(element(document, "p", goal.description || copy("briefWorkspace.noDescription")));
    const grid = element(document, "div");
    grid.className = "creative-grid";
    if (goal.target_width && goal.target_height) {
      const resolution = element(document, "div");
      resolution.className = "detail-cell";
      resolution.append(
        element(document, "span", copy("briefWorkspace.resolution")),
        element(document, "strong", `${goal.target_width}×${goal.target_height}`)
      );
      grid.append(resolution);
    }
    if (goal.target_fps) {
      const fps = goal.target_fps.den ? goal.target_fps.num / goal.target_fps.den : goal.target_fps.num;
      const fpsCell = element(document, "div");
      fpsCell.className = "detail-cell";
      fpsCell.append(
        element(document, "span", copy("briefWorkspace.fps")),
        element(document, "strong", String(fps))
      );
      grid.append(fpsCell);
    }
    if (grid.children.length > 0) goalCard.append(grid);
  } else {
    goalCard.append(element(document, "p", copy("briefWorkspace.noGoal")));
  }

  const pending = element(document, "div");
  pending.className = "creative-form creative-gap";
  pending.append(
    element(document, "h3", copy("briefWorkspace.pendingTitle")),
    element(document, "p", copy("briefWorkspace.pendingHint"))
  );
  workspace.append(head, goalCard, pending);
  return workspace;
}
