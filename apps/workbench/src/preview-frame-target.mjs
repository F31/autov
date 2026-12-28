/**
 * Preview-frame policy per editor view. This is a small strategy table so a
 * new view registers its frame semantics here instead of growing conditionals
 * in the workbench render path.
 */
import {
  playheadPreviewFrameTarget,
  scenePreviewFrameTarget,
} from "./preview-requests.mjs";

export const PREVIEW_FRAME_MODES = Object.freeze({
  SHOT_START: "shot-start",
  PLAYHEAD: "playhead",
});

function shotStart({ composition, selectedSceneId, fps }) {
  if (typeof selectedSceneId !== "string" || selectedSceneId === "")
    return null;
  const target = scenePreviewFrameTarget({
    composition,
    sceneId: selectedSceneId,
    fps,
  });
  if (!target) return null;
  return {
    ...target,
    sceneId: selectedSceneId,
    mode: PREVIEW_FRAME_MODES.SHOT_START,
  };
}

function timelinePlayhead(input) {
  const resolved = input.resolvedTimeline;
  if (!resolved || resolved.revision_id !== input.revisionId)
    return shotStart(input);
  const target = playheadPreviewFrameTarget({
    resolvedTimeline: resolved,
    playheadMs: input.playheadMs,
    fps: input.fps,
  });
  if (!target) return shotStart(input); // gap or no placement: keep honest fallback
  return { ...target, mode: PREVIEW_FRAME_MODES.PLAYHEAD };
}

const VIEW_STRATEGIES = Object.freeze({
  animation: shotStart,
  storyboard: shotStart,
  timeline: timelinePlayhead,
});

/**
 * Returns the authoritative scene object plus the frame target for the active
 * view, or null when no honest target exists. A zero-layer placed scene is a
 * valid background frame only in playhead mode; selected-shot starts keep the
 * existing empty-editor state instead of requesting a blank preview job.
 */
export function resolvePreviewFrameTarget(input) {
  if (
    !input ||
    typeof input.view !== "string" ||
    !input.composition ||
    !input.revisionId
  )
    return null;
  const strategy = VIEW_STRATEGIES[input.view];
  if (!strategy) return null;
  const target = strategy(input);
  if (!target) return null;
  const scene =
    (input.scenes ?? []).find((item) => item?.id === target.sceneId) ?? null;
  if (!scene) return null;
  if (
    target.mode !== PREVIEW_FRAME_MODES.PLAYHEAD &&
    (scene.layers ?? []).length === 0
  )
    return null;
  return { ...target, scene };
}
