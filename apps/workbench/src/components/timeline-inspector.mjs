function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/** Read-only inspector for the real timeline composition tracks/placement. */
export function renderTimelineInspector({ document, copy, composition }) {
  const nodes = [element(document, "h3", copy("inspector.timelineTracks"))];
  const primary = composition?.primary_scene_track;
  if (primary) {
    nodes.push(element(document, "p", copy("inspector.primaryTrack", { id: primary.id })));
    const placement = primary.placement ?? {};
    if (placement.mode === "sequential") {
      const refs = placement.ordered_refs ?? [];
      nodes.push(element(document, "p", copy("inspector.placement.sequential", {
        count: refs.length,
        scenes: refs.join(", ")
      })));
    } else if (placement.mode === "free") {
      nodes.push(element(document, "p", copy("inspector.placement.free", {
        count: (placement.explicit_placements ?? []).length
      })));
    }
  }
  const tracks = composition?.tracks ?? [];
  if (tracks.length === 0) {
    nodes.push(element(document, "p", copy("inspector.noTracks")));
  } else {
    for (const track of tracks) {
      nodes.push(element(document, "p", copy("inspector.trackItem", {
        id: track.id,
        kind: copy(`inspector.trackKind.${track.kind}`),
        items: (track.items ?? []).length,
        flags: copy("inspector.trackFlags", { muted: track.muted ?? false, locked: track.locked ?? false })
      })));
    }
  }
  return nodes;
}
