import { element } from "../dom.mjs";
import { aspectRatioLabel } from "../presentation.mjs";

const DEFAULT_CANVAS_WIDTH = 1920;

function formatNumber(value) {
  return Number.isInteger(value)
    ? String(value)
    : String(Number(value.toFixed(4)));
}

/**
 * Preview toolbar + read-only canvas. The canvas mirrors the renderer's
 * top-left origin coordinates of the selected Composition scene: layers are
 * placed in design pixels scaled through the `--u` canvas unit, so a 1920×1080
 * scene fits any rendered canvas size. No titles, revision ids or layer counts
 * are drawn inside the frame. Empty scenes and missing revisions get explicit
 * placeholders; loading/failed overlays and the unsupported-track note remain
 * truthful. When a real PreviewFrame render is ready its PNG replaces the
 * approximate DOM layers and the status badge says so; loading, failed and
 * timed-out frames stay on the approximate preview with a fallback badge.
 */
export function renderStageCanvas({
  document,
  copy,
  view: _view,
  canvasSpec,
  selection,
  selectedScene,
  mediaUrl = null,
  previewFrame = null,
  previewFrameAtPlayhead = false,
  revisionState = "ready",
  unsupportedTrackCount = 0,
  onPreviewFrameLoad = null,
  onPreviewFrameError = null,
  onRetryPreviewFrame = null,
  onSelectLayer,
  draftTransform = null,
  onDragLayer = null,
}) {
  const stageToolbar = element(document, "div");
  stageToolbar.className = "previewtoolbar";
  const heading = element(document, "span", copy("stage.preview"));
  heading.className = "preview-title";
  stageToolbar.append(heading);

  const frameEntry =
    previewFrame && typeof previewFrame === "object" ? previewFrame : null;
  const frameReady =
    frameEntry?.state === "ready" &&
    typeof frameEntry.url === "string" &&
    frameEntry.url !== "";
  let statusKey = "stage.previewStatus.approx";
  let statusTone = "neutral";
  if (revisionState === "loading") {
    statusKey = "stage.previewStatus.loading";
    statusTone = "wait";
  } else if (revisionState === "failed") {
    statusKey = "stage.previewStatus.failed";
    statusTone = "failed";
  } else if (!selectedScene) {
    statusKey = "stage.previewStatus.noScene";
    statusTone = "wait";
  } else if (unsupportedTrackCount > 0) {
    statusKey = "stage.previewStatus.unsupportedTracks";
    statusTone = "failed";
  } else if (frameReady) {
    statusKey = previewFrameAtPlayhead
      ? "stage.previewStatus.framePlayhead"
      : "stage.previewStatus.frame";
    statusTone = "ok";
  } else if (frameEntry?.state === "loading") {
    statusKey = previewFrameAtPlayhead
      ? "stage.previewStatus.frameLoadingPlayhead"
      : "stage.previewStatus.frameLoading";
    statusTone = "wait";
  } else if (
    frameEntry?.state === "timeout" ||
    (frameEntry?.state === "failed" &&
      !["unsupported", "fonts"].includes(frameEntry.reason))
  ) {
    statusKey = "stage.previewStatus.frameFallback";
    statusTone = "warn";
  }
  const meta = element(document, "div");
  meta.className = "preview-meta";
  const width = Number(canvasSpec?.width);
  const height = Number(canvasSpec?.height);
  const hasCanvasSpec = width > 0 && height > 0;
  if (hasCanvasSpec) {
    const aspect = aspectRatioLabel(canvasSpec);
    const spec = element(
      document,
      "span",
      aspect ? `${width}×${height} · ${aspect}` : `${width}×${height}`,
    );
    spec.className = "stat-pill preview-spec";
    meta.append(spec);
  }
  const previewStatus = element(document, "span");
  const toneClass =
    statusTone === "ok"
      ? "ok"
      : statusTone === "failed"
        ? "danger"
        : statusTone === "warn"
          ? "warn"
          : "neutral";
  previewStatus.className = `preview-status badge badge-${toneClass}`;
  previewStatus.setAttribute("role", "status");
  previewStatus.setAttribute("data-status", statusKey);
  previewStatus.setAttribute(
    "data-preview-source",
    frameReady ? "frame" : "approx",
  );
  previewStatus.append(
    element(
      document,
      "span",
      copy(statusKey, { count: unsupportedTrackCount }),
    ),
  );
  meta.append(previewStatus);
  if (
    typeof onRetryPreviewFrame === "function" &&
    (frameEntry?.state === "timeout" ||
      (frameEntry?.state === "failed" &&
        !["unsupported", "fonts"].includes(frameEntry.reason)))
  ) {
    const retry = element(document, "button", copy("stage.previewRetryFrame"));
    retry.type = "button";
    retry.className = "preview-retry";
    retry.addEventListener("click", () => onRetryPreviewFrame());
    meta.append(retry);
  }
  stageToolbar.append(meta);

  const stage = element(document, "div");
  stage.className = "stage";
  const canvas = element(document, "div");
  canvas.className = "canvas";
  const designWidth = hasCanvasSpec ? width : DEFAULT_CANVAS_WIDTH;
  if (hasCanvasSpec) {
    canvas.setAttribute(
      "style",
      `aspect-ratio:${canvasSpec.width}/${canvasSpec.height};--u:calc(100cqw / ${formatNumber(designWidth)});`,
    );
  } else {
    canvas.setAttribute("style", `--u:calc(100cqw / ${DEFAULT_CANVAS_WIDTH});`);
  }
  const unit = (value) => `calc(${formatNumber(value)} * var(--u))`;
  const finiteNumber = (value, fallback) =>
    value !== "" &&
    value !== null &&
    value !== undefined &&
    Number.isFinite(Number(value))
      ? Number(value)
      : fallback;
  const previewLayers = element(document, "div");
  previewLayers.className = "preview-layers";
  const layers = selectedScene?.layers ?? [];
  if (frameReady) {
    canvas.setAttribute("data-frame-source", "frame");
    const frameImage = element(document, "img");
    frameImage.className = "stage-frame";
    frameImage.setAttribute("src", frameEntry.url);
    frameImage.setAttribute(
      "alt",
      copy(
        previewFrameAtPlayhead ? "stage.frameAltPlayhead" : "stage.frameAlt",
      ),
    );
    if (typeof onPreviewFrameError === "function") {
      frameImage.addEventListener("error", () => onPreviewFrameError());
    }
    if (typeof onPreviewFrameLoad === "function") {
      frameImage.addEventListener("load", () => onPreviewFrameLoad());
    }
    canvas.append(frameImage);
  }
  if (!frameReady)
    for (const layer of layers.slice(0, 6)) {
      const kind = layer.content?.kind ?? "rect";
      const layerNode = element(document, "button");
      layerNode.type = "button";
      layerNode.className = `preview-layer ${kind}`;
      const isSelected =
        selection.kind === "object" && selection.objectId === layer.id;
      let suppressClick = false;
      layerNode.setAttribute("aria-pressed", String(isSelected));
      layerNode.addEventListener("click", () => {
        if (suppressClick) {
          suppressClick = false;
          return;
        }
        if (selectedScene) onSelectLayer(layer.id);
      });
      const layerOpacity = Number.isFinite(layer.opacity) ? layer.opacity : 1;
      const color = layer.content?.color;
      const hasColor =
        color && [color.r, color.g, color.b, color.a].every(Number.isFinite);
      const colorCss = hasColor
        ? `rgba(${color.r}, ${color.g}, ${color.b}, ${(color.a / 255).toFixed(3)})`
        : "";
      const transform = layer.transform ?? {};
      const draft =
        isSelected && draftTransform && typeof draftTransform === "object"
          ? draftTransform
          : null;
      const positionX = finiteNumber(draft?.x, finiteNumber(transform.x, 0));
      const positionY = finiteNumber(draft?.y, finiteNumber(transform.y, 0));
      const scaleX = finiteNumber(
        draft?.scaleX,
        finiteNumber(transform.scale_x, 1),
      );
      const scaleY = finiteNumber(
        draft?.scaleY,
        finiteNumber(transform.scale_y, 1),
      );
      const rotation = finiteNumber(
        draft?.rotation,
        finiteNumber(transform.rotation_deg, 0),
      );
      const transformCss = `rotate(${rotation}deg) scale(${scaleX}, ${scaleY})`;
      const baseParts = [
        `left:${unit(positionX)}`,
        `top:${unit(positionY)}`,
        `opacity:${layerOpacity}`,
        `transform:${transformCss}`,
      ];
      if (isSelected && typeof onDragLayer === "function") {
        let drag = null;
        let moved = false;
        const dragPoint = (event, state) => {
          const deltaX = Number(event.clientX) - state.clientX;
          const deltaY = Number(event.clientY) - state.clientY;
          if (!Number.isFinite(deltaX) || !Number.isFinite(deltaY)) return null;
          return {
            x: Math.round((state.x + deltaX * state.unitsPerPixel) * 100) / 100,
            y: Math.round((state.y + deltaY * state.unitsPerPixel) * 100) / 100,
          };
        };
        layerNode.addEventListener("pointerdown", (event) => {
          if (event.button !== undefined && event.button !== 0) return;
          const rect =
            typeof canvas.getBoundingClientRect === "function"
              ? canvas.getBoundingClientRect()
              : null;
          const pixelWidth = Number(rect?.width);
          if (!Number.isFinite(pixelWidth) || pixelWidth <= 0) return;
          drag = {
            pointerId: event.pointerId,
            clientX: Number(event.clientX),
            clientY: Number(event.clientY),
            x: positionX,
            y: positionY,
            unitsPerPixel: designWidth / pixelWidth,
          };
          moved = false;
          if (typeof layerNode.setPointerCapture === "function") {
            layerNode.setPointerCapture(event.pointerId);
          }
        });
        layerNode.addEventListener("pointermove", (event) => {
          if (!drag || event.pointerId !== drag.pointerId) return;
          const next = dragPoint(event, drag);
          if (!next) return;
          moved = true;
          if (layerNode.style) {
            layerNode.style.left = unit(next.x);
            layerNode.style.top = unit(next.y);
          }
        });
        layerNode.addEventListener("pointerup", (event) => {
          if (!drag || event.pointerId !== drag.pointerId) return;
          const state = drag;
          drag = null;
          if (!moved) return;
          const next = dragPoint(event, state);
          if (!next) return;
          suppressClick = true;
          if (typeof setTimeout === "function") {
            setTimeout(() => {
              suppressClick = false;
            }, 0);
          }
          onDragLayer(layer.id, next);
        });
        layerNode.addEventListener("pointercancel", () => {
          drag = null;
          moved = false;
        });
      }
      if (kind === "text") {
        layerNode.textContent = layer.content?.text ?? "";
        const fontSize =
          Number.isFinite(layer.content?.font_size) &&
          layer.content.font_size > 0
            ? layer.content.font_size
            : 48;
        const styleParts = [...baseParts, `font-size:${unit(fontSize)}`];
        if (hasColor) styleParts.push(`color:${colorCss}`);
        if (
          Number.isFinite(layer.content?.max_width) &&
          layer.content.max_width > 0
        ) {
          styleParts.push(`max-width:${unit(layer.content.max_width)}`);
        }
        if (
          Number.isFinite(layer.content?.line_height) &&
          layer.content.line_height > 0
        ) {
          styleParts.push(`line-height:${layer.content.line_height}`);
        }
        layerNode.setAttribute("style", styleParts.join(";"));
      } else if (kind === "image") {
        const assetId = layer.content?.asset?.asset_id ?? "";
        const previewUrl =
          typeof mediaUrl === "function"
            ? mediaUrl(layer.content?.asset?.content_hash)
            : null;
        const imageWidth =
          Number(layer.content?.width) > 0 ? Number(layer.content.width) : 320;
        const imageHeight =
          Number(layer.content?.height) > 0
            ? Number(layer.content.height)
            : 180;
        layerNode.setAttribute(
          "style",
          [
            ...baseParts,
            `width:${unit(imageWidth)}`,
            `height:${unit(imageHeight)}`,
          ].join(";"),
        );
        if (previewUrl) {
          const image = element(document, "img");
          image.className = "stage-image";
          image.setAttribute("src", previewUrl);
          image.setAttribute(
            "alt",
            copy("stage.imageLayerAlt", { id: assetId }),
          );
          layerNode.setAttribute(
            "aria-label",
            copy("stage.imageLayer", { id: assetId }),
          );
          layerNode.append(image);
        } else {
          layerNode.textContent = copy("stage.imageLayer", { id: assetId });
        }
      } else {
        layerNode.textContent = "";
        layerNode.setAttribute("aria-label", copy("stage.shapeLayer"));
        const rectWidth =
          Number(layer.content?.width) > 0 ? Number(layer.content.width) : 200;
        const rectHeight =
          Number(layer.content?.height) > 0
            ? Number(layer.content.height)
            : 120;
        const radius = Math.max(0, Number(layer.content?.corner_radius) || 0);
        const styleParts = [
          ...baseParts,
          `width:${unit(rectWidth)}`,
          `height:${unit(rectHeight)}`,
          `border-radius:${unit(radius)}`,
        ];
        if (hasColor)
          styleParts.push(`background:${colorCss}`, `border-color:${colorCss}`);
        layerNode.setAttribute("style", styleParts.join(";"));
      }
      previewLayers.append(layerNode);
    }
  if (!frameReady) {
    canvas.append(previewLayers);
    if (revisionState === "ready") {
      if (!selectedScene) {
        const empty = element(document, "div");
        empty.className = "stage-empty";
        empty.append(element(document, "strong", copy("stage.noScenes")));
        canvas.append(empty);
      } else if (layers.length === 0) {
        const empty = element(document, "div");
        empty.className = "stage-empty";
        empty.append(
          element(document, "strong", copy("stage.emptyTitle")),
          element(document, "p", copy("stage.emptyHint")),
        );
        canvas.append(empty);
      }
    }
  }
  const viewport = element(document, "div");
  viewport.className = "stage-viewport";
  viewport.append(canvas);
  stage.append(viewport);
  if (revisionState === "loading" || revisionState === "failed") {
    const overlay = element(document, "div");
    overlay.className = "stage-overlay show";
    overlay.setAttribute("role", "status");
    overlay.setAttribute("aria-live", "polite");
    overlay.append(
      element(
        document,
        "strong",
        copy(
          revisionState === "loading"
            ? "stage.overlay.loadingTitle"
            : "stage.overlay.failedTitle",
        ),
      ),
      element(
        document,
        "p",
        copy(
          revisionState === "loading"
            ? "stage.overlay.loadingHint"
            : "stage.overlay.failedHint",
        ),
      ),
    );
    stage.append(overlay);
  } else if (unsupportedTrackCount > 0) {
    const warning = element(document, "div");
    warning.className = "stage-warning";
    warning.setAttribute("role", "status");
    warning.append(
      element(
        document,
        "span",
        copy("stage.trackLimitNote", { count: unsupportedTrackCount }),
      ),
    );
    stage.append(warning);
  }
  return [stageToolbar, stage];
}
