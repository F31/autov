function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/** Timeline grid driven by the selected scene layers and current selection. */
export function renderTimeline({
  document,
  copy,
  selectedScene,
  selection,
  onSelectLayer
}) {
  const timeline = element(document, "div");
  timeline.className = "timeline";
  const timelineHead = element(document, "div");
  timelineHead.className = "timeline-head";
  timelineHead.append(element(document, "span", copy("timeline.title")), element(document, "span", copy("timeline.sequence")));
  const tracksLabel = element(document, "div");
  tracksLabel.className = "tracks-label";
  for (const key of ["timeline.visual", "timeline.audio", "timeline.caption"]) {
    tracksLabel.append(element(document, "span", copy(key)));
  }
  const tracks = element(document, "div");
  tracks.className = "tracks";
  const layers = selectedScene?.layers ?? [];
  for (let index = 0; index < 3; index += 1) {
    const layer = layers[index];
    if (layer) {
      const clip = element(document, "button", layer.id);
      clip.type = "button";
      clip.className = "track-clip";
      clip.setAttribute("aria-pressed", String(selection.kind === "object" && selection.objectId === layer.id));
      clip.addEventListener("click", () => onSelectLayer(layer.id));
      tracks.append(clip);
    } else {
      tracks.append(element(document, "div", copy("timeline.empty")));
    }
  }
  timeline.append(timelineHead, tracksLabel, tracks);
  return timeline;
}
