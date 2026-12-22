import { element } from "../dom.mjs";

/** Creative brief surface built from the real Host VideoGoalSpec fields only. */
export function renderBriefWorkspace({ document, copy, goal, onOpenStoryboard = null }) {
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
  const readOnly = element(document, "p", copy("briefWorkspace.readOnly"));
  readOnly.className = "creative-note";
  goalCard.append(element(document, "h3", copy("briefWorkspace.goal")), readOnly);
  if (goal) {
    const goalTitle = element(document, "p", goal.title ?? copy("briefWorkspace.untitled"));
    goalTitle.className = "goal-title";
    goalCard.append(goalTitle);
    const grid = element(document, "div");
    grid.className = "creative-grid";
    const description = element(document, "div");
    description.className = "detail-cell";
    description.append(
      element(document, "span", copy("briefWorkspace.description")),
      element(document, "strong", goal.description || copy("briefWorkspace.notSet"))
    );
    grid.append(description);
    if (goal.target_width && goal.target_height) {
      const resolution = element(document, "div");
      resolution.className = "detail-cell";
      resolution.append(
        element(document, "span", copy("briefWorkspace.resolution")),
        element(document, "strong", `${goal.target_width}×${goal.target_height}`)
      );
      grid.append(resolution);
    } else {
      const resolution = element(document, "div");
      resolution.className = "detail-cell";
      resolution.append(
        element(document, "span", copy("briefWorkspace.resolution")),
        element(document, "strong", copy("briefWorkspace.notSet"))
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
    } else {
      const fpsCell = element(document, "div");
      fpsCell.className = "detail-cell";
      fpsCell.append(
        element(document, "span", copy("briefWorkspace.fps")),
        element(document, "strong", copy("briefWorkspace.notSet"))
      );
      grid.append(fpsCell);
    }
    goalCard.append(grid);
  } else {
    goalCard.append(element(document, "p", copy("briefWorkspace.noGoal")));
  }

  const pending = element(document, "div");
  pending.className = "creative-form creative-gap";
  pending.append(
    element(document, "h3", copy("briefWorkspace.pendingTitle")),
    element(document, "p", copy("briefWorkspace.pendingHint"))
  );
  if (typeof onOpenStoryboard === "function") {
    const openStoryboard = element(document, "button", copy("briefWorkspace.openStoryboard"));
    openStoryboard.type = "button";
    openStoryboard.className = "primary";
    openStoryboard.addEventListener("click", () => onOpenStoryboard());
    pending.append(openStoryboard);
  }
  workspace.append(head, goalCard, pending);
  return workspace;
}
