import { durationSeconds } from "./format.mjs";

function seconds(value) {
  const result = durationSeconds(value);
  return Number.isFinite(result) && result >= 0 ? result : 0;
}

/**
 * Read-only projection of the real Composition primary placement and tracks.
 * It never invents audio/caption content or writes timeline facts.
 */
export function buildTimelineRows(composition) {
  const scenes = composition?.scenes ?? [];
  const sceneById = new Map(scenes.map((scene) => [scene.id, scene]));
  const placement = composition?.primary_scene_track?.placement;
  const visualClips = [];
  if (placement?.mode === "free") {
    for (const item of placement.explicit_placements ?? []) {
      visualClips.push({
        id: item.track_item_id ?? `${item.scene_id}-${visualClips.length}`,
        kind: "scene",
        sceneId: item.scene_id,
        label: item.scene_id,
        startSeconds: seconds(item.start),
        durationSeconds: seconds(item.duration)
      });
    }
  } else {
    let cursor = 0;
    const gaps = new Map();
    for (const constraint of placement?.constraints ?? []) {
      if (constraint?.kind === "gap" && constraint.after_scene) {
        gaps.set(constraint.after_scene, (gaps.get(constraint.after_scene) ?? 0) + seconds(constraint.duration));
      }
    }
    for (const sceneId of placement?.ordered_refs ?? []) {
      const scene = sceneById.get(sceneId);
      const clipSeconds = seconds(scene?.duration?.kind === "fixed" ? scene.duration.duration : null);
      visualClips.push({
        id: sceneId,
        kind: "scene",
        sceneId,
        label: sceneId,
        startSeconds: cursor,
        durationSeconds: clipSeconds
      });
      cursor += clipSeconds;
      const gapSeconds = gaps.get(sceneId) ?? 0;
      if (gapSeconds > 0) {
        visualClips.push({
          id: `gap-${sceneId}`,
          kind: "gap",
          label: `gap-${sceneId}`,
          startSeconds: cursor,
          durationSeconds: gapSeconds
        });
        cursor += gapSeconds;
      }
    }
  }
  const rows = [...(composition?.tracks ?? [])]
    .sort((left, right) => (left.z_order ?? 0) - (right.z_order ?? 0))
    .map((track) => ({
      id: track.id,
      kind: track.kind,
      muted: track.muted === true,
      locked: track.locked === true,
      clips: (track.items ?? []).map((item) => ({
        id: item.id,
        label: item.source?.kind === "scene" ? item.source.scene_id : item.source?.asset?.asset_id ?? item.id,
        sourceKind: item.source?.kind ?? "unknown",
        startSeconds: seconds(item.start),
        durationSeconds: seconds(item.duration)
      }))
    }));
  return { visualClips, rows };
}
