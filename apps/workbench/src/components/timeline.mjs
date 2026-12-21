import { element } from "../dom.mjs";
import { buildTimelineRows } from "../timeline-model.mjs";

/** Read-only timeline projection of the real primary placement and composition tracks. */
export function renderTimeline({
  document,
  copy,
  composition,
  selection,
  onSelectScene = () => {},
  onSelectClip = () => {}
}) {
  const timeline = element(document, "div");
  timeline.className = "timeline";
  const timelineHead = element(document, "div");
  timelineHead.className = "timeline-head";
  timelineHead.append(element(document, "span", copy("timeline.title")), element(document, "span", copy("timeline.sequence")));
  const rows = element(document, "div");
  rows.className = "timeline-rows";
  const model = buildTimelineRows(composition);

  function appendRow(label, clips, options = {}) {
    const row = element(document, "div");
    row.className = `timeline-row${options.unbound ? " unbound" : ""}`;
    row.append(element(document, "span", label));
    const clipList = element(document, "div");
    clipList.className = "track-clips";
    if (clips.length === 0) {
      clipList.append(element(document, "span", copy(options.emptyKey ?? "timeline.empty")));
    } else {
      for (const clip of clips) clipList.append(clip);
    }
    row.append(clipList);
    rows.append(row);
  }

  const visualNodes = [];
  for (const clip of model.visualClips) {
    if (clip.kind === "gap") {
      const gap = element(document, "div", copy("timeline.gap", { seconds: clip.durationSeconds.toFixed(1) }));
      gap.className = "track-clip gap";
      visualNodes.push(gap);
      continue;
    }
    const button = element(document, "button", copy("timeline.sceneClip", {
      id: clip.label, start: clip.startSeconds.toFixed(1), seconds: clip.durationSeconds.toFixed(1)
    }));
    button.type = "button";
    button.className = "track-clip";
    button.setAttribute("aria-pressed", String(selection?.kind === "scene" && selection.sceneId === clip.sceneId));
    button.addEventListener("click", () => onSelectScene(clip.sceneId));
    visualNodes.push(button);
  }
  appendRow(copy("timeline.visual"), visualNodes, { emptyKey: "timeline.noVisual" });

  for (const track of model.rows) {
    const nodes = track.clips.map((clip) => {
      const node = element(document, "button", copy("timeline.trackClip", {
        label: clip.label, start: clip.startSeconds.toFixed(1), seconds: clip.durationSeconds.toFixed(1)
      }));
      node.type = "button";
      node.className = "track-clip";
      node.setAttribute("aria-pressed", String(
        selection?.kind === "clip" && selection.trackId === track.id
        && (!selection.clipId || selection.clipId === clip.id)
      ));
      node.addEventListener("click", () => onSelectClip(track.id, clip.id));
      return node;
    });
    appendRow(copy(`timeline.trackKind.${track.kind}`), nodes, { emptyKey: "timeline.trackEmpty" });
  }
  for (const kind of ["audio", "caption"]) {
    if (model.rows.some((track) => track.kind === kind)) continue;
    appendRow(copy(`timeline.trackKind.${kind}`), [], { unbound: true, emptyKey: `timeline.unbound.${kind}` });
  }
  timeline.append(timelineHead, rows);
  return timeline;
}
