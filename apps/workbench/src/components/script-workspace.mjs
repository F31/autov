import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";
import { sceneIssueSummary } from "../check-issue-index.mjs";
import {
  aspectRatioLabel,
  formatDuration,
  formatTimecode,
  sceneDisplayTitle,
  sceneSummary,
  shotNumber,
} from "../presentation.mjs";

/**
 * Approximate shot visual built from the real layer data (background, text,
 * rectangles, image placeholders). Used on storyboard cards and the inspector
 * visual-plan preview until real preview frames are wired in (B4).
 */
export function renderShotPreview(document, copy, scene, canvasSpec) {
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
  const canvasWidth =
    Number(canvasSpec?.width) > 0 ? Number(canvasSpec.width) : 1920;
  const canvasHeight =
    Number(canvasSpec?.height) > 0 ? Number(canvasSpec.height) : 1080;
  const percent = (value, total) =>
    Math.max(0, Math.min(100, ((Number(value) || 0) / total) * 100));
  for (const layer of layers) {
    const kind = ["text", "image", "rect"].includes(layer.content?.kind)
      ? layer.content.kind
      : "rect";
    const piece = element(document, "span");
    piece.className = `scene-shot-layer ${kind}`;
    const transform = layer.transform ?? {};
    const leftPercent = percent(transform.x, canvasWidth);
    const style = [
      // Text layers keep a bounded box so long titles wrap instead of being
      // clipped at the thumbnail edge.
      `left:${kind === "text" ? Math.min(leftPercent, 16) : leftPercent}%`,
      `top:${percent(transform.y, canvasHeight)}%`,
      `opacity:${Number.isFinite(layer.opacity) ? layer.opacity : 1}`,
    ];
    const rotation = Number.isFinite(transform.rotation_deg)
      ? transform.rotation_deg
      : 0;
    const scaleX = Number.isFinite(transform.scale_x) ? transform.scale_x : 1;
    const scaleY = Number.isFinite(transform.scale_y) ? transform.scale_y : 1;
    if (rotation !== 0 || scaleX !== 1 || scaleY !== 1) {
      style.push(
        `transform:rotate(${rotation}deg) scale(${scaleX}, ${scaleY})`,
      );
    }
    const color = layer.content?.color;
    const hasColor =
      color && [color.r, color.g, color.b, color.a].every(Number.isFinite);
    const colorCss = hasColor
      ? `rgba(${color.r}, ${color.g}, ${color.b}, ${(color.a / 255).toFixed(3)})`
      : "";
    if (kind === "text") {
      piece.textContent = layer.content?.text ?? "";
      if (hasColor) style.push(`color:${colorCss}`);
      const fontSize = Number.isFinite(layer.content?.font_size)
        ? layer.content.font_size
        : 32;
      style.push(
        `font-size:${Math.max(10, Math.min(17, fontSize * 0.2))}px`,
        "width:72%",
      );
    } else if (kind === "image") {
      piece.textContent = copy("stage.imageLayer", {
        id: layer.content?.asset?.asset_id ?? "",
      });
      style.push("background:#243a5b");
    } else {
      const width = Math.max(
        8,
        Math.min(100, percent(layer.content?.width, canvasWidth)),
      );
      const height = Math.max(
        4,
        Math.min(100, percent(layer.content?.height, canvasHeight)),
      );
      style.push(`width:${width}%`, `height:${height}%`);
      if (hasColor) style.push(`background:${colorCss}`);
    }
    piece.setAttribute("style", style.join(";"));
    thumb.append(piece);
  }
  return thumb;
}

function durationBadgeText(scene, copy) {
  const seconds =
    scene?.duration?.kind === "fixed"
      ? durationSeconds(scene.duration.duration)
      : NaN;
  return Number.isFinite(seconds) ? formatDuration(seconds, copy) : "—";
}

function narrationText(scene) {
  const textLayer = (scene?.layers ?? []).find(
    (layer) => layer?.content?.kind === "text",
  );
  return String(textLayer?.content?.text ?? "").trim();
}

function shotThumbFrame(
  document,
  copy,
  scene,
  index,
  canvasSpec,
  previewFrame = null,
  onFrameError = null,
  onFrameLoad = null,
) {
  const frame = element(document, "div");
  frame.className = "scene-shot-frame";
  const frameReady =
    previewFrame?.state === "ready" &&
    typeof previewFrame.url === "string" &&
    previewFrame.url !== "";
  if (frameReady) {
    const image = element(document, "img");
    image.className = "scene-shot-image";
    image.setAttribute("src", previewFrame.url);
    image.setAttribute("alt", "");
    if (typeof onFrameError === "function")
      image.addEventListener("error", () => onFrameError());
    if (typeof onFrameLoad === "function")
      image.addEventListener("load", () => onFrameLoad());
    frame.append(image);
  } else {
    frame.append(renderShotPreview(document, copy, scene, canvasSpec));
  }
  const sequence = element(document, "span", shotNumber(index));
  sequence.className = "shot-index";
  frame.append(sequence);
  const duration = element(document, "span", durationBadgeText(scene, copy));
  duration.className = "shot-duration";
  frame.append(duration);
  let markerKey = "scriptWorkspace.approx";
  let markerState = "approx";
  if (frameReady) {
    markerKey = "scriptWorkspace.frame";
    markerState = "ready";
  } else if (previewFrame?.state === "loading") {
    markerKey = "scriptWorkspace.frameLoading";
    markerState = "loading";
  }
  const approx = element(document, "span", copy(markerKey));
  approx.className = `shot-approx${frameReady ? " is-frame" : ""}`;
  approx.setAttribute("data-frame-state", markerState);
  frame.append(approx);
  return frame;
}

/**
 * Storyboard workspace: a working header with real stats and a card grid of
 * shots plus a trailing "add shot" card. Shot editing lives in the right
 * inspector; the workspace no longer repeats a "shot details" panel. Visible
 * copy never uses machine ids; stable ids stay on data-scene-id and focus keys.
 */
export function renderScriptWorkspace({
  document,
  copy,
  markFocusable,
  scenes,
  selectedScene,
  selectedFrame = null,
  onSelectedFrameLoad = null,
  onSelectedFrameError = null,
  canvasSpec = null,
  checks = null,
  onOpenAnimation: _onOpenAnimation = () => {},
  onSelectScene,
  onAddScene = () => {},
}) {
  const workspace = element(document, "section");
  workspace.className = "script-workspace";
  workspace.setAttribute("aria-label", copy("scriptWorkspace.title"));

  const head = element(document, "div");
  head.className = "creative-head script-head";
  const headCopy = element(document, "div");
  headCopy.className = "creative-head-copy";
  headCopy.append(
    element(document, "h2", copy("scriptWorkspace.title")),
    element(document, "p", copy("scriptWorkspace.hint")),
  );
  const stats = element(document, "div");
  stats.className = "script-stats";
  const shotStat = element(
    document,
    "span",
    copy("scriptWorkspace.statShots", { count: scenes.length }),
  );
  shotStat.className = "stat-pill";
  stats.append(shotStat);
  const hasFixedDurations =
    scenes.length > 0 &&
    scenes.every((scene) => scene?.duration?.kind === "fixed");
  if (hasFixedDurations) {
    const totalMs = scenes.reduce(
      (sum, scene) => sum + durationSeconds(scene.duration.duration) * 1000,
      0,
    );
    const totalStat = element(document, "span", formatTimecode(totalMs));
    totalStat.className = "stat-pill";
    stats.append(totalStat);
  }
  const aspect = aspectRatioLabel(canvasSpec);
  if (aspect) {
    const aspectStat = element(document, "span", aspect);
    aspectStat.className = "stat-pill";
    stats.append(aspectStat);
  }
  headCopy.append(stats);
  head.append(headCopy);

  const headActions = element(document, "div");
  headActions.className = "creative-head-actions";
  const addAction = element(
    document,
    "button",
    copy("scriptWorkspace.addShot"),
  );
  addAction.type = "button";
  addAction.className = "secondary script-add-action";
  markFocusable(addAction, "script.addShot");
  addAction.addEventListener("click", () => onAddScene());
  headActions.append(addAction);
  head.append(headActions);

  const grid = element(document, "div");
  grid.className = "script-grid scene-grid";
  if (scenes.length === 0) {
    const empty = element(document, "div");
    empty.className = "state-panel state-panel-empty script-empty";
    empty.setAttribute("role", "status");
    const emptyTitle = element(
      document,
      "h3",
      copy("scriptWorkspace.noSceneTitle"),
    );
    const emptyHint = element(
      document,
      "p",
      copy("scriptWorkspace.noSceneHint"),
    );
    empty.append(emptyTitle, emptyHint);
    grid.append(empty);
  } else {
    for (const [indexInList, scene] of scenes.entries()) {
      const displayIndex = indexInList + 1;
      const isSelected = selectedScene?.id === scene.id;
      const card = element(document, "button");
      card.type = "button";
      card.className = `script-nav scene-shot scene-card${isSelected ? " active" : ""}`;
      card.setAttribute("data-scene-id", scene.id);
      card.setAttribute("aria-pressed", String(isSelected));
      markFocusable(card, `script.index.${scene.id}`);
      card.append(
        shotThumbFrame(
          document,
          copy,
          scene,
          displayIndex,
          canvasSpec,
          isSelected ? selectedFrame : null,
          isSelected ? onSelectedFrameError : null,
          isSelected ? onSelectedFrameLoad : null,
        ),
      );

      const shotBody = element(document, "div");
      shotBody.className = "scene-shot-body";
      const shotHead = element(document, "div");
      shotHead.className = "scene-shot-head";
      const title = element(
        document,
        "strong",
        sceneDisplayTitle(scene, displayIndex, copy),
      );
      title.className = "scene-shot-title";
      shotHead.append(title);
      const issueSummary = sceneIssueSummary(scene.id, checks);
      if (issueSummary.count > 0) {
        const badge = element(
          document,
          "span",
          copy("storyboard.issueBadge", { count: issueSummary.count }),
        );
        badge.className = `scene-issue-badge badge badge-${issueSummary.worstSeverity === "error" ? "danger" : "warn"}`;
        shotHead.append(badge);
      }
      shotBody.append(shotHead);

      const narration = narrationText(scene);
      const narrationNode = element(
        document,
        "p",
        narration || copy("storyboard.noNarration"),
      );
      narrationNode.className = "scene-shot-narration";
      shotBody.append(narrationNode);

      const foot = element(document, "div");
      foot.className = "scene-shot-foot";
      const meta = element(document, "span", sceneSummary(scene, copy));
      meta.className = "scene-shot-meta";
      const editHint = element(
        document,
        "span",
        copy("scriptWorkspace.editHint"),
      );
      editHint.className = "scene-shot-edit";
      editHint.setAttribute("aria-hidden", "true");
      foot.append(meta, editHint);
      shotBody.append(foot);
      card.append(shotBody);
      card.addEventListener("click", () => onSelectScene(scene.id));
      grid.append(card);
    }
  }

  const addCard = element(document, "button");
  addCard.type = "button";
  addCard.className = "scene-add-card";
  markFocusable(addCard, "script.addScene");
  const plus = element(document, "span", "+");
  plus.className = "scene-add-plus";
  plus.setAttribute("aria-hidden", "true");
  const addLabel = element(document, "span", copy("scriptWorkspace.addShot"));
  addLabel.className = "scene-add-label";
  addCard.append(plus, addLabel);
  addCard.addEventListener("click", () => onAddScene());
  grid.append(addCard);

  workspace.append(head, grid);
  return workspace;
}
