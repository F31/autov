import { durationSeconds } from "../format.mjs";

function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/** Storyboard cards built from the real Composition scenes and durations. */
export function renderStoryboard({
  document,
  copy,
  markFocusable,
  scenes,
  selectedScene,
  onSelectScene
}) {
  const storyboard = element(document, "div");
  storyboard.className = "storyboard";
  const storyHeader = element(document, "div");
  storyHeader.className = "story-header";
  storyHeader.append(element(document, "span", copy("storyboard.title")), element(document, "span", copy("storyboard.selected")));
  const cards = element(document, "div");
  cards.className = "cards";
  if (scenes.length === 0) {
    cards.append(element(document, "span", copy("stage.noScenes")));
  } else {
    for (const scene of scenes) {
      const sceneCard = element(document, "button", scene.id);
      sceneCard.className = `scene${selectedScene?.id === scene.id ? " active" : ""}`;
      sceneCard.type = "button";
      markFocusable(sceneCard, `storyboard.${scene.id}`);
      sceneCard.setAttribute("aria-pressed", String(selectedScene?.id === scene.id));
      sceneCard.append(element(document, "span", copy("stage.sceneCardMeta", {
        layers: scene.layers?.length ?? 0,
        duration: scene.duration?.kind === "fixed"
          ? durationSeconds(scene.duration.duration).toFixed(1)
          : "—"
      })));
      sceneCard.addEventListener("click", () => onSelectScene(scene.id));
      cards.append(sceneCard);
    }
  }
  storyboard.append(storyHeader, cards);
  return storyboard;
}
