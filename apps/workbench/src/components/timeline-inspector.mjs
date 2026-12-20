import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";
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
      for (const item of track.items ?? []) {
        nodes.push(element(document, "p", copy("inspector.trackItemDetail", {
          id: item.id,
          source: item.source?.kind === "scene" ? item.source.scene_id : item.source?.asset?.asset_id ?? "",
          start: durationSeconds(item.start).toFixed(2),
          seconds: durationSeconds(item.duration).toFixed(2)
        })));
      }
    }
  }
  return nodes;
}
