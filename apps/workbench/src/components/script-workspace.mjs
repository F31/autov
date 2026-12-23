import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";
import { sceneIssueSummary } from "../check-issue-index.mjs";

function renderShotPreview(document, copy, scene, canvasSpec) {
  const thumb = element(document, "div");
  thumb.className = "scene-shot-thumb";
  thumb.setAttribute("aria-hidden", "true");
  const layers = (scene.layers ?? []).slice(0, 6);
  if (layers.length === 0) {
    const empty = element(document, "span", copy("scriptWorkspace.emptyShot"));
    empty.className = "shot-empty";
    thumb.append(empty);
    return thumb;
  }
  const canvasWidth = Number(canvasSpec?.width) > 0 ? Number(canvasSpec.width) : 1920;
  const canvasHeight = Number(canvasSpec?.height) > 0 ? Number(canvasSpec.height) : 1080;
  const percent = (value, total) => Math.max(0, Math.min(100, (Number(value) || 0) / total * 100));
  for (const layer of layers) {
    const kind = ["text", "image", "rect"].includes(layer.content?.kind) ? layer.content.kind : "rect";
    const piece = element(document, "span");
    piece.className = `scene-shot-layer ${kind}`;
    const transform = layer.transform ?? {};
    const style = [
      `left:${percent(transform.x, canvasWidth)}%`,
      `top:${percent(transform.y, canvasHeight)}%`,
      `opacity:${Number.isFinite(layer.opacity) ? layer.opacity : 1}`
    ];
    const rotation = Number.isFinite(transform.rotation_deg) ? transform.rotation_deg : 0;
    const scaleX = Number.isFinite(transform.scale_x) ? transform.scale_x : 1;
    const scaleY = Number.isFinite(transform.scale_y) ? transform.scale_y : 1;
    if (rotation !== 0 || scaleX !== 1 || scaleY !== 1) {
      style.push(`transform:rotate(${rotation}deg) scale(${scaleX}, ${scaleY})`);
    }
    const color = layer.content?.color;
    const hasColor = color && [color.r, color.g, color.b, color.a].every(Number.isFinite);
    const colorCss = hasColor
      ? `rgba(${color.r}, ${color.g}, ${color.b}, ${(color.a / 255).toFixed(3)})`
      : "";
    if (kind === "text") {
      piece.textContent = layer.content?.text ?? "";
      if (hasColor) style.push(`color:${colorCss}`);
      const fontSize = Number.isFinite(layer.content?.font_size) ? layer.content.font_size : 32;
      style.push(`font-size:${Math.max(8, Math.min(22, fontSize * 0.28))}px`);
    } else if (kind === "image") {
      piece.textContent = copy("stage.imageLayer", { id: layer.content?.asset?.asset_id ?? "" });
      style.push("background:#243a5b");
    } else {
      const width = Math.max(8, Math.min(100, percent(layer.content?.width, canvasWidth)));
      const height = Math.max(4, Math.min(100, percent(layer.content?.height, canvasHeight)));
      style.push(`width:${width}%`, `height:${height}%`);
      if (hasColor) style.push(`background:${colorCss}`);
    }
    piece.setAttribute("style", style.join(";"));
    thumb.append(piece);
  }
  return thumb;
}

/**
 * Script workspace for the storyboard view: a shot index on the left and the
 * selected shot's narration/layers/actions on the right. Real Composition data
 * only; every mutation is delegated to the existing Host preview callbacks.
 */
export function renderScriptWorkspace({
  document,
  copy,
  markFocusable,
  scenes,
  selectedScene,
  canvasSpec = null,
  checks = null,
  selection = null,
  placementMode = null,
  onSelectTextLayer = () => {},
  onOpenAnimation = () => {},
  onMoveScene = () => {},
  onSelectScene
}) {
  const workspace = element(document, "section");
  workspace.className = "script-workspace";
  workspace.setAttribute("aria-label", copy("scriptWorkspace.title"));
  const head = element(document, "div");
  head.className = "creative-head";
  const headCopy = element(document, "div");
  headCopy.append(
    element(document, "h2", copy("scriptWorkspace.title")),
    element(document, "p", copy("scriptWorkspace.hint"))
  );
  head.append(headCopy);

  const layout = element(document, "div");
  layout.className = "script-layout";
  const index = element(document, "div");
  index.className = "script-index scene-shot-grid";
  index.append(element(document, "h3", copy("scriptWorkspace.index")));
  if (scenes.length === 0) {
    index.append(element(document, "p", copy("stage.noScenes")));
  } else {
    for (const [indexInList, scene] of scenes.entries()) {
      const isSelected = selectedScene?.id === scene.id;
      const nav = element(document, "button", scene.id);
      nav.type = "button";
      nav.className = `script-nav scene-shot${isSelected ? " active" : ""}`;
      markFocusable(nav, `script.index.${scene.id}`);
      nav.setAttribute("aria-pressed", String(isSelected));
      nav.append(renderShotPreview(document, copy, scene, canvasSpec));
      const shotBody = element(document, "div");
      shotBody.className = "scene-shot-body";
      const shotHead = element(document, "div");
      shotHead.className = "scene-shot-head";
      const sequence = element(document, "span", copy("scriptWorkspace.sequence", { index: indexInList + 1 }));
      sequence.className = "script-index-number";
      const meta = element(document, "span", copy("stage.sceneCardMeta", {
        layers: scene.layers?.length ?? 0,
        duration: scene.duration?.kind === "fixed"
          ? durationSeconds(scene.duration.duration).toFixed(1)
          : "—"
      }));
      meta.className = "scene-shot-meta";
      shotHead.append(sequence, meta);
      shotBody.append(shotHead);
      const title = element(document, "strong", scene.id);
      title.className = "scene-shot-title";
      shotBody.append(title);
      const textLayer = (scene.layers ?? []).find((layer) => layer.content?.kind === "text");
      const text = String(textLayer?.content?.text ?? "").trim();
      const narration = element(document, "p", text
        ? copy("storyboard.narration", { text: text.length > 56 ? `${text.slice(0, 55)}…` : text })
        : copy("storyboard.noNarration"));
      shotBody.append(narration);
      const issueSummary = sceneIssueSummary(scene.id, checks);
      if (issueSummary.count > 0) {
        const badge = element(document, "span", copy("storyboard.issueBadge", { count: issueSummary.count }));
        badge.className = `scene-issue-badge ${issueSummary.worstSeverity ?? "info"}`;
        shotBody.append(badge);
      }
      nav.append(shotBody);
      nav.addEventListener("click", () => onSelectScene(scene.id));
      index.append(nav);
    }
  }

  const detail = element(document, "div");
  detail.className = "script-detail";
  detail.append(element(document, "h3", copy("scriptWorkspace.detail")));
  if (!selectedScene) {
    detail.append(element(document, "p", copy("scriptWorkspace.selectShot")));
  } else {
    detail.append(element(document, "h4", selectedScene.id));
    const layers = selectedScene.layers ?? [];
    detail.append(element(document, "p", copy("stage.sceneCardMeta", {
      layers: layers.length,
      duration: selectedScene.duration?.kind === "fixed"
        ? durationSeconds(selectedScene.duration.duration).toFixed(1)
        : "—"
    })));
    detail.append(element(document, "p", copy("storyboard.layerKinds", {
      text: layers.filter((layer) => layer.content?.kind === "text").length,
      image: layers.filter((layer) => layer.content?.kind === "image").length,
      rect: layers.filter((layer) => layer.content?.kind === "rect").length
    })));
    const animationCount = selectedScene.animations?.length ?? 0;
    if (animationCount > 0) {
      detail.append(element(document, "p", copy("storyboard.animationCount", { count: animationCount })));
    }
    const issueSummary = sceneIssueSummary(selectedScene.id, checks);
    if (issueSummary.count > 0) {
      const badge = element(document, "span", copy("storyboard.issueBadge", { count: issueSummary.count }));
      badge.className = `scene-issue-badge ${issueSummary.worstSeverity ?? "info"}`;
      detail.append(badge);
    }

    const scriptList = element(document, "div");
    scriptList.className = "script-list";
    scriptList.append(element(document, "h4", copy("storyboard.scriptListTitle")));
    const textLayers = layers.filter((layer) => layer.content?.kind === "text");
    if (textLayers.length === 0) {
      scriptList.append(element(document, "p", copy("storyboard.noScriptRows")));
    } else {
      for (const layer of textLayers) {
        const text = String(layer.content?.text ?? "").trim();
        const row = element(document, "button", text || copy("storyboard.noNarration"));
        row.type = "button";
        row.className = "script-row";
        markFocusable(row, `script.row.${selectedScene.id}.${layer.id}`);
        row.setAttribute("aria-label", copy("storyboard.scriptRow", {
          scene: selectedScene.id,
          text: text || copy("storyboard.noNarration")
        }));
        row.setAttribute("aria-pressed", String(
          selection?.kind === "object" && selection.sceneId === selectedScene.id
          && selection.objectId === layer.id
        ));
        row.addEventListener("click", () => onSelectTextLayer(selectedScene.id, layer.id));
        scriptList.append(row);
      }
    }
    detail.append(scriptList);

    const actions = element(document, "div");
    actions.className = "storyboard-actions";
    actions.append(element(document, "span", copy("storyboard.actionsLabel")));
    const open = element(document, "button", copy("storyboard.openAnimation", { scene: selectedScene.id }));
    open.type = "button";
    open.className = "scene-animation-action primary";
    open.addEventListener("click", () => onOpenAnimation(selectedScene.id));
    actions.append(open);
    detail.append(actions);

    const orderActions = element(document, "div");
    orderActions.className = "storyboard-order-actions";
    if (scenes.length > 1 && placementMode === "sequential") {
      orderActions.append(element(document, "span", copy("storyboard.orderLabel")));
      const selectedIndex = scenes.findIndex((scene) => scene.id === selectedScene.id);
      const earlier = element(document, "button", copy("storyboard.moveEarlier", { scene: selectedScene.id }));
      earlier.type = "button";
      earlier.className = "scene-order-action";
      earlier.disabled = selectedIndex <= 0;
      earlier.addEventListener("click", () => onMoveScene(selectedScene.id, "earlier"));
      const later = element(document, "button", copy("storyboard.moveLater", { scene: selectedScene.id }));
      later.type = "button";
      later.className = "scene-order-action";
      later.disabled = selectedIndex === scenes.length - 1;
      later.addEventListener("click", () => onMoveScene(selectedScene.id, "later"));
      orderActions.append(earlier, later);
    }
    detail.append(orderActions);
  }

  layout.append(index, detail);
  workspace.append(head, layout);
  return workspace;
}
