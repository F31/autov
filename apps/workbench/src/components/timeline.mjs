import { element } from "../dom.mjs";
import { buildTimelineRowsFromResolved } from "../timeline-model.mjs";
import { clipDisplayLabel } from "../presentation.mjs";

const PLAYHEAD_WIDTH = "2px";

function fixedPercent(value) {
  return `${(Math.max(0, Math.min(1, value)) * 100).toFixed(3)}%`;
}

/**
 * Read-only timeline projection of the real primary placement and composition tracks.
 * Clip positions and widths are derived from real seconds; the playhead reflects
 * the editor playhead. Returning the element also exposes its playhead refs so
 * playback ticks can move the marker without rebuilding the DOM.
 */
export function renderTimeline({
  document,
  copy,
  markFocusable = () => {},
  resolvedTimeline,
  selection,
  playheadMs = 0,
  totalMs = 0,
  collapsed = false,
  onToggleCollapse = () => {},
  onSelectScene = () => {},
  onSelectClip = () => {},
  draftClip = null,
  onMoveClip = null,
  sceneTitleFor = () => null,
}) {
  const timeline = element(document, "div");
  timeline.className = `timeline${collapsed ? " collapsed" : ""}`;
  const timelineHead = element(document, "div");
  timelineHead.className = "timeline-head";
  timelineHead.append(
    element(document, "span", copy("timeline.title")),
    element(document, "span", copy("timeline.sequence")),
  );
  const collapseButton = element(
    document,
    "button",
    copy(collapsed ? "timeline.expand" : "timeline.collapse"),
  );
  collapseButton.type = "button";
  collapseButton.className = "timeline-collapse";
  collapseButton.setAttribute("aria-expanded", String(!collapsed));
  collapseButton.setAttribute("aria-controls", "workbench-timeline-body");
  markFocusable(collapseButton, "timeline.collapse");
  collapseButton.addEventListener("click", () => onToggleCollapse());
  timelineHead.append(collapseButton);
  const model = buildTimelineRowsFromResolved(resolvedTimeline);
  const clipEnd = Math.max(
    0,
    ...[
      ...model.visualClips,
      ...model.rows.flatMap((track) => track.clips),
    ].map((clip) => clip.startSeconds + clip.durationSeconds),
  );
  const spanSeconds = Math.max(
    Number.isFinite(totalMs) ? totalMs / 1000 : 0,
    clipEnd,
  );
  if (draftClip && Number.isFinite(draftClip.startSeconds)) {
    const draftTrack = model.rows.find(
      (track) => track.id === draftClip.trackId,
    );
    const draftCandidate = draftTrack?.clips.find(
      (clip) => clip.id === draftClip.clipId,
    );
    if (draftCandidate) {
      const maxStart = Math.max(
        0,
        spanSeconds - draftCandidate.durationSeconds,
      );
      draftCandidate.startSeconds = Math.max(
        0,
        Math.min(maxStart, draftClip.startSeconds),
      );
    }
  }
  const spanMs = spanSeconds > 0 ? spanSeconds * 1000 : 1;
  const playheads = [];

  function appendPlayhead(lane) {
    const playhead = element(document, "div");
    playhead.className = "timeline-playhead";
    playhead.setAttribute("aria-hidden", "true");
    playhead.setAttribute(
      "style",
      `left:${fixedPercent((Number.isFinite(playheadMs) ? playheadMs : 0) / spanMs)};width:${PLAYHEAD_WIDTH}`,
    );
    lane.append(playhead);
    playheads.push(playhead);
  }

  function positionClip(node, clip) {
    const start = clip.startSeconds / spanSeconds;
    const width = Math.max(0.005, clip.durationSeconds / spanSeconds);
    node.setAttribute(
      "style",
      `left:${fixedPercent(start)};width:${fixedPercent(width)}`,
    );
  }

  const body = element(document, "div");
  body.className = "timeline-body";
  body.id = "workbench-timeline-body";
  if (spanSeconds > 0) {
    const ruler = element(document, "div");
    ruler.className = "timeline-ruler";
    ruler.append(element(document, "span", copy("timeline.rulerLabel")));
    const rulerLane = element(document, "div");
    rulerLane.className = "timeline-ruler-lane";
    for (let index = 0; index < 5; index += 1) {
      const tick = element(
        document,
        "span",
        `${((spanSeconds * index) / 4).toFixed(1)}s`,
      );
      tick.className = `timeline-tick${index === 0 ? " start" : index === 4 ? " end" : ""}`;
      tick.setAttribute("style", `left:${fixedPercent(index / 4)}`);
      rulerLane.append(tick);
    }
    appendPlayhead(rulerLane);
    ruler.append(rulerLane);
    body.append(ruler);
  }

  const rows = element(document, "div");
  rows.className = "timeline-rows";

  function appendRow(label, clips, options = {}) {
    const row = element(document, "div");
    row.className = `timeline-row${options.unbound ? " unbound" : ""}`;
    row.setAttribute("data-track-kind", options.trackKind ?? "scene");
    if (options.selected) row.setAttribute("data-selected", "true");
    const rowLabel = element(document, "span", label);
    rowLabel.className = "timeline-row-label";
    row.append(rowLabel);
    const clipList = element(document, "div");
    clipList.className = "track-clips";
    if (clips.length === 0) {
      const empty = element(
        document,
        "span",
        copy(options.emptyKey ?? "timeline.empty"),
      );
      empty.className = "timeline-empty";
      clipList.append(empty);
    } else {
      for (const clip of clips) clipList.append(clip);
    }
    appendPlayhead(clipList);
    row.append(clipList);
    rows.append(row);
  }

  const visualNodes = [];
  let sceneClipIndex = 0;
  for (const clip of model.visualClips) {
    if (clip.kind === "gap") {
      const gap = element(
        document,
        "div",
        copy("timeline.gap", { seconds: clip.durationSeconds.toFixed(1) }),
      );
      gap.className = "track-clip gap";
      positionClip(gap, clip);
      visualNodes.push(gap);
      continue;
    }
    sceneClipIndex += 1;
    const sceneLabel =
      sceneTitleFor(clip.sceneId) ??
      clipDisplayLabel(clip, sceneClipIndex, copy);
    const button = element(
      document,
      "button",
      copy("timeline.sceneClip", {
        id: sceneLabel,
        start: clip.startSeconds.toFixed(1),
        seconds: clip.durationSeconds.toFixed(1),
      }),
    );
    button.type = "button";
    button.className = "track-clip";
    button.setAttribute("data-track-kind", "scene");
    button.setAttribute(
      "aria-pressed",
      String(selection?.kind === "scene" && selection.sceneId === clip.sceneId),
    );
    positionClip(button, clip);
    button.addEventListener("click", () => onSelectScene(clip.sceneId));
    visualNodes.push(button);
  }
  appendRow(copy("timeline.visual"), visualNodes, {
    emptyKey: "timeline.noVisual",
    trackKind: "scene",
    selected: selection?.kind === "scene",
  });

  for (const track of model.rows) {
    const nodes = track.clips.map((clip, clipIndex) => {
      const sourceLabel =
        clip.sourceKind === "scene" ? sceneTitleFor(clip.label) : null;
      const clipLabel = clipDisplayLabel(
        { kind: clip.kind, label: sourceLabel ?? clip.label },
        clipIndex + 1,
        copy,
      );
      const node = element(
        document,
        "button",
        copy("timeline.trackClip", {
          label: clipLabel,
          start: clip.startSeconds.toFixed(1),
          seconds: clip.durationSeconds.toFixed(1),
        }),
      );
      node.type = "button";
      node.className = "track-clip";
      node.setAttribute("data-track-kind", track.kind);
      markFocusable(node, `timeline.clip.${track.id}.${clip.id}`);
      node.setAttribute(
        "aria-pressed",
        String(
          selection?.kind === "clip" &&
            selection.trackId === track.id &&
            (!selection.clipId || selection.clipId === clip.id),
        ),
      );
      positionClip(node, clip);
      let suppressClick = false;
      node.addEventListener("click", (event) => {
        if (suppressClick) {
          suppressClick = false;
          event.preventDefault?.();
          event.stopPropagation?.();
          return;
        }
        onSelectClip(track.id, clip.id);
      });
      if (typeof onMoveClip === "function") {
        node.title = copy("timeline.trackClipDragHint");
        node.setAttribute("aria-keyshortcuts", "ArrowLeft ArrowRight");
        let drag = null;
        const samePointer = (event) =>
          drag &&
          (drag.pointerId === undefined ||
            event.pointerId === undefined ||
            drag.pointerId === event.pointerId);
        node.addEventListener("pointerdown", (event) => {
          if ((event.button ?? 0) !== 0 || !(spanSeconds > 0)) return;
          const lane = node.parentElement ?? node.parent;
          const width = Number(lane?.getBoundingClientRect?.().width ?? 0);
          if (!(width > 0)) return;
          drag = {
            pointerId: event.pointerId,
            startX: Number(event.clientX),
            originalStart: clip.startSeconds,
            width,
            nextStart: clip.startSeconds,
            moved: false,
          };
          try {
            node.setPointerCapture?.(event.pointerId);
          } catch {}
        });
        node.addEventListener("pointermove", (event) => {
          if (!samePointer(event)) return;
          const deltaX = Number(event.clientX) - drag.startX;
          if (!Number.isFinite(deltaX) || Math.abs(deltaX) < 3) return;
          drag.moved = true;
          const maxStart = Math.max(0, spanSeconds - clip.durationSeconds);
          const rawStart =
            drag.originalStart + (deltaX / drag.width) * spanSeconds;
          drag.nextStart =
            Math.round(Math.max(0, Math.min(maxStart, rawStart)) * 100) / 100;
          positionClip(node, { ...clip, startSeconds: drag.nextStart });
        });
        const finishDrag = (event, cancelled) => {
          if (!samePointer(event)) return;
          const finished = drag;
          drag = null;
          try {
            node.releasePointerCapture?.(finished.pointerId);
          } catch {}
          if (cancelled) {
            positionClip(node, clip);
            return;
          }
          if (finished.moved && finished.nextStart !== clip.startSeconds) {
            suppressClick = true;
            setTimeout(() => {
              suppressClick = false;
            }, 0);
            onMoveClip(track.id, clip.id, finished.nextStart);
          }
        };
        node.addEventListener("pointerup", (event) => finishDrag(event, false));
        node.addEventListener("pointercancel", (event) =>
          finishDrag(event, true),
        );
        node.addEventListener("keydown", (event) => {
          if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
          event.preventDefault?.();
          const direction = event.key === "ArrowRight" ? 1 : -1;
          const step = event.shiftKey ? 0.5 : 0.1;
          const maxStart = Math.max(0, spanSeconds - clip.durationSeconds);
          const nextStart =
            Math.round(
              Math.max(
                0,
                Math.min(maxStart, clip.startSeconds + direction * step),
              ) * 10,
            ) / 10;
          if (nextStart !== clip.startSeconds)
            onMoveClip(track.id, clip.id, nextStart);
        });
      }
      return node;
    });
    appendRow(copy(`timeline.trackKind.${track.kind}`), nodes, {
      emptyKey: "timeline.trackEmpty",
      trackKind: track.kind,
      selected: selection?.kind === "clip" && selection.trackId === track.id,
    });
  }
  for (const kind of ["audio", "caption"]) {
    if (model.rows.some((track) => track.kind === kind)) continue;
    appendRow(copy(`timeline.trackKind.${kind}`), [], {
      unbound: true,
      emptyKey: `timeline.unbound.${kind}`,
      trackKind: kind,
    });
  }
  body.append(rows);
  timeline.append(timelineHead, body);

  timeline.setPlayhead = (nextMs) => {
    const left = fixedPercent((Number.isFinite(nextMs) ? nextMs : 0) / spanMs);
    for (const playhead of playheads) {
      playhead.setAttribute("style", `left:${left};width:${PLAYHEAD_WIDTH}`);
    }
  };
  timeline.playbackRefs = { playheads, playheadSpanMs: spanMs };
  return timeline;
}
