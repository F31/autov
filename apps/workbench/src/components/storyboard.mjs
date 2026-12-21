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
  selection = null,
  placementMode = null,
  onSelectTextLayer = () => {},
  onOpenAnimation = () => {},
  onMoveScene = () => {},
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
  const scriptList = element(document, "div");
  scriptList.className = "script-list";
  scriptList.append(element(document, "h4", copy("storyboard.scriptListTitle")));
  let scriptRows = 0;
  for (const scene of scenes) {
    for (const layer of scene.layers ?? []) {
      if (layer.content?.kind !== "text") continue;
      const text = String(layer.content.text ?? "").trim();
      const row = element(document, "button", copy("storyboard.scriptRow", {
        scene: scene.id,
        text: text ? (text.length > 60 ? `${text.slice(0, 59)}…` : text) : copy("storyboard.noNarration")
      }));
      row.type = "button";
      row.className = "script-row";
      row.setAttribute("aria-pressed", String(
        selection?.kind === "object" && selection.sceneId === scene.id && selection.objectId === layer.id
      ));
      row.addEventListener("click", () => onSelectTextLayer(scene.id, layer.id));
      scriptList.append(row);
      scriptRows += 1;
    }
  }
  if (scriptRows === 0) scriptList.append(element(document, "p", copy("storyboard.noScriptRows")));
  const actions = element(document, "div");
  actions.className = "storyboard-actions";
  if (scenes.length > 0) {
    actions.append(element(document, "span", copy("storyboard.actionsLabel")));
    for (const scene of scenes) {
      const open = element(document, "button", copy("storyboard.openAnimation", { scene: scene.id }));
      open.type = "button";
      open.className = "scene-animation-action";
      open.addEventListener("click", () => onOpenAnimation(scene.id));
      actions.append(open);
    }
  }
  const orderActions = element(document, "div");
  orderActions.className = "storyboard-order-actions";
  if (scenes.length > 1 && placementMode === "sequential") {
    orderActions.append(element(document, "span", copy("storyboard.orderLabel")));
    scenes.forEach((scene, index) => {
      const earlier = element(document, "button", copy("storyboard.moveEarlier", { scene: scene.id }));
      earlier.type = "button";
      earlier.className = "scene-order-action";
      earlier.disabled = index === 0;
      earlier.addEventListener("click", () => onMoveScene(scene.id, "earlier"));
      const later = element(document, "button", copy("storyboard.moveLater", { scene: scene.id }));
      later.type = "button";
      later.className = "scene-order-action";
      later.disabled = index === scenes.length - 1;
      later.addEventListener("click", () => onMoveScene(scene.id, "later"));
      orderActions.append(earlier, later);
    });
  }
  storyboard.append(storyHeader, cards, scriptList, actions, orderActions);
  return storyboard;
}
