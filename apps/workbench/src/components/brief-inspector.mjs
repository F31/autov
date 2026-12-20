function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/** Brief inspector: read-only video settings projected from the real goal. */
export function renderBriefInspector({ document, copy, goal }) {
  const nodes = [element(document, "h3", copy("inspector.videoSettings"))];
  if (goal) {
    nodes.push(element(document, "p", copy("inspector.goalTitle", { title: goal.title ?? "" })));
    if (goal.description) nodes.push(element(document, "p", copy("inspector.goalDescription", { description: goal.description })));
    if (goal.target_fps) {
      const fps = goal.target_fps.den ? goal.target_fps.num / goal.target_fps.den : goal.target_fps.num;
      nodes.push(element(document, "p", copy("inspector.goalFps", { fps })));
    }
    if (goal.target_width && goal.target_height) {
      nodes.push(element(document, "p", copy("inspector.goalDimensions", {
        width: goal.target_width,
        height: goal.target_height
      })));
    }
  } else {
    nodes.push(element(document, "p", copy("inspector.noGoal")));
  }
  return nodes;
}
