import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";
import { sceneIssueSummary } from "../check-issue-index.mjs";

/** Storyboard cards built from the real Composition scenes and durations. */
export function renderStoryboard({
  document,
  copy,
  markFocusable,
  scenes,
  selectedScene,
  checks = null,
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
      const layers = scene.layers ?? [];
      const textLayer = layers.find((layer) => layer.content?.kind === "text");
      const narration = String(textLayer?.content?.text ?? "").trim();
      sceneCard.append(element(document, "p", narration
        ? copy("storyboard.narration", { text: narration.length > 80 ? `${narration.slice(0, 79)}…` : narration })
        : copy("storyboard.noNarration")));
      sceneCard.append(element(document, "span", copy("storyboard.layerKinds", {
        text: layers.filter((layer) => layer.content?.kind === "text").length,
        image: layers.filter((layer) => layer.content?.kind === "image").length,
        rect: layers.filter((layer) => layer.content?.kind === "rect").length
      })));
      const animationCount = scene.animations?.length ?? 0;
      if (animationCount > 0) {
        sceneCard.append(element(document, "span", copy("storyboard.animationCount", { count: animationCount })));
      }
      const issueSummary = sceneIssueSummary(scene.id, checks);
      if (issueSummary.count > 0) {
        const badge = element(document, "span", copy("storyboard.issueBadge", { count: issueSummary.count }));
        badge.className = `scene-issue-badge ${issueSummary.worstSeverity ?? "info"}`;
        badge.setAttribute("aria-label", copy("storyboard.issueBadge", { count: issueSummary.count }));
        sceneCard.append(badge);
      }
      sceneCard.addEventListener("click", () => onSelectScene(scene.id));
      cards.append(sceneCard);
    }
  }
  storyboard.append(storyHeader, cards);
  return storyboard;
}
