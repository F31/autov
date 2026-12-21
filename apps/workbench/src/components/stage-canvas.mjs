import { element } from "../dom.mjs";
/**
 * Preview toolbar + canvas. It renders real layer properties from the
 * selected Composition scene; selecting a layer is delegated to a callback.
 */
export function renderStageCanvas({
  document,
  copy,
  view,
  revisionText,
  canvasSpec,
  selection,
  selectedScene,
  selectionLabel,
  mediaUrl = null,
  onSelectLayer
}) {
  const stageToolbar = element(document, "div");
  stageToolbar.className = "previewtoolbar";
  stageToolbar.append(element(document, "span", copy(`panel.${view}`)), element(document, "span", copy("stage.preview")));
  const stage = element(document, "div");
  stage.className = "stage";
  const canvas = element(document, "div");
  canvas.className = "canvas";
  if (Number(canvasSpec?.width) > 0 && Number(canvasSpec?.height) > 0) {
    canvas.setAttribute("style", `aspect-ratio:${canvasSpec.width}/${canvasSpec.height};`);
  }
  const previewLayers = element(document, "div");
  previewLayers.className = "preview-layers";
  for (const layer of (selectedScene?.layers ?? []).slice(0, 6)) {
    const kind = layer.content?.kind ?? "rect";
    const layerNode = element(document, "button");
    layerNode.type = "button";
    layerNode.className = `preview-layer ${kind}`;
    layerNode.setAttribute("aria-pressed", String(selection.kind === "object" && selection.objectId === layer.id));
    layerNode.addEventListener("click", () => {
      if (selectedScene) onSelectLayer(layer.id);
    });
    const layerOpacity = Number.isFinite(layer.opacity) ? layer.opacity : 1;
    const color = layer.content?.color;
    const hasColor = color && [color.r, color.g, color.b, color.a].every(Number.isFinite);
    const colorCss = hasColor
      ? `rgba(${color.r}, ${color.g}, ${color.b}, ${(color.a / 255).toFixed(3)})`
      : "";
    const transform = layer.transform ?? {};
    const transformX = Number.isFinite(transform.x) ? transform.x : 0;
    const transformY = Number.isFinite(transform.y) ? transform.y : 0;
    const scaleX = Number.isFinite(transform.scale_x) ? transform.scale_x : 1;
    const scaleY = Number.isFinite(transform.scale_y) ? transform.scale_y : 1;
    const rotation = Number.isFinite(transform.rotation_deg) ? transform.rotation_deg : 0;
    const transformCss = `translate(${transformX}px, ${transformY}px) scale(${scaleX}, ${scaleY}) rotate(${rotation}deg)`;
    if (kind === "text") {
      layerNode.textContent = layer.content?.text ?? "";
      const styleParts = [`opacity:${layerOpacity}`, `transform:${transformCss}`];
      if (hasColor) {
        const fontSize = Math.min(42, Math.max(14, (layer.content?.font_size ?? 32) / 2.4));
        styleParts.push(`color:${colorCss}`, `font-size:${fontSize}px`);
      }
      layerNode.setAttribute("style", styleParts.join(";"));
    } else if (kind === "image") {
      const assetId = layer.content?.asset?.asset_id ?? "";
      const previewUrl = typeof mediaUrl === "function" ? mediaUrl(layer.content?.asset?.content_hash) : null;
      layerNode.setAttribute("style", `opacity:${layerOpacity};transform:${transformCss}`);
      if (previewUrl) {
        const image = element(document, "img");
        image.className = "stage-image";
        image.setAttribute("src", previewUrl);
        image.setAttribute("alt", copy("stage.imageLayerAlt", { id: assetId }));
        layerNode.setAttribute("aria-label", copy("stage.imageLayer", { id: assetId }));
        layerNode.append(image);
      } else {
        layerNode.textContent = copy("stage.imageLayer", { id: assetId });
      }
    } else {
      layerNode.textContent = "";
      layerNode.setAttribute("aria-label", copy("stage.shapeLayer"));
      const width = Math.min(560, Math.max(32, (Number(layer.content?.width) || 200) / 3));
      const height = Math.min(320, Math.max(18, (Number(layer.content?.height) || 120) / 3));
      const radius = Math.min(36, Math.max(0, Number(layer.content?.corner_radius) || 0));
      const styleParts = [
        `width:${width}px`,
        `height:${height}px`,
        `border-radius:${radius}px`,
        `opacity:${layerOpacity}`,
        `transform:${transformCss}`
      ];
      if (hasColor) styleParts.push(`background:${colorCss}`, `border-color:${colorCss}`);
      layerNode.setAttribute("style", styleParts.join(";"));
    }
    previewLayers.append(layerNode);
  }
  canvas.append(
    element(document, "h2", copy(`panel.${view}`)),
    element(document, "p", copy(selectionLabel.key, { id: selectionLabel.id })),
    element(document, "p", revisionText),
    element(document, "p", selectedScene
      ? copy("stage.sceneMeta", { layers: selectedScene.layers?.length ?? 0 })
      : copy("stage.noScenes")),
    previewLayers
  );
  stage.append(canvas);
  return [stageToolbar, stage];
}
