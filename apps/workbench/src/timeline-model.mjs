import { durationSeconds } from "./format.mjs";

function seconds(value) {
  const result = durationSeconds(value);
  return Number.isFinite(result) && result >= 0 ? result : 0;
}

function sourceLabel(clip, fallback) {
  if (clip.source?.kind === "scene") return clip.source.scene_id;
  if (clip.source?.kind === "asset")
    return clip.source.asset?.asset_id ?? fallback;
  return fallback;
}

/**
 * Formats the Host-resolved timeline for the presentational timeline rows.
 * It performs no placement, gap or track timing resolution locally.
 */
export function buildTimelineRowsFromResolved(resolved) {
  const primary = resolved?.primary_scene_track;
  const placements = (primary?.placements ?? []).map((placement) => ({
    id: placement.scene_id,
    kind: "scene",
    sceneId: placement.scene_id,
    label: placement.scene_id,
    startSeconds: seconds(placement.start),
    durationSeconds: seconds(placement.duration),
  }));
  const gaps = (primary?.gaps ?? []).map((gap) => ({
    id: `gap-${gap.after_scene}-${gap.start?.ticks ?? 0}`,
    kind: "gap",
    label: `gap-${gap.after_scene}`,
    startSeconds: seconds(gap.start),
    durationSeconds: seconds(gap.duration),
  }));
  const visualClips = [...placements, ...gaps].sort(
    (left, right) => left.startSeconds - right.startSeconds,
  );
  const rows = [...(resolved?.tracks ?? [])]
    .sort((left, right) => (left.z_order ?? 0) - (right.z_order ?? 0))
    .map((track) => ({
      id: track.id,
      kind: track.kind,
      muted: track.muted === true,
      locked: track.locked === true,
      clips: (track.clips ?? []).map((clip) => ({
        id: clip.item_id,
        label: sourceLabel(clip, clip.item_id),
        sourceKind: clip.source?.kind ?? "unknown",
        startSeconds: seconds(clip.start),
        durationSeconds: seconds(clip.duration),
      })),
    }));
  return { visualClips, rows };
}
