import { durationSeconds } from "./format.mjs";

/**
 * Pure synchronization of Inspector candidate defaults when selection changes.
 * Returns the next UI values; Host and persistence remain outside this module.
 */
export function syncInspectorDefaults({
  selectedLayer,
  selectedScene,
  selectedFixedDuration,
  selectedTextLayer,
  candidateOpacityLayerId,
  candidateOpacity,
  candidateTransformLayerId,
  candidateTransform,
  candidateDurationSceneId,
  candidateDuration,
  candidateTextTargetKey,
  candidateText,
  revisionChanged = false,
}) {
  if (selectedLayer) {
    if (revisionChanged || candidateOpacityLayerId !== selectedLayer.id) {
      candidateOpacity = String(selectedLayer.opacity ?? 1);
      candidateOpacityLayerId = selectedLayer.id;
    }
    if (revisionChanged || candidateTransformLayerId !== selectedLayer.id) {
      const currentTransform = selectedLayer.transform ?? {};
      candidateTransform = {
        x: String(currentTransform.x ?? 0),
        y: String(currentTransform.y ?? 0),
        scaleX: String(currentTransform.scale_x ?? 1),
        scaleY: String(currentTransform.scale_y ?? 1),
        rotation: String(currentTransform.rotation_deg ?? 0),
      };
      candidateTransformLayerId = selectedLayer.id;
    }
  }
  if (
    selectedScene &&
    selectedFixedDuration &&
    (revisionChanged || candidateDurationSceneId !== selectedScene.id)
  ) {
    candidateDuration = String(durationSeconds(selectedFixedDuration));
    candidateDurationSceneId = selectedScene.id;
  }
  if (selectedTextLayer) {
    const targetKey = `${selectedScene.id}:${selectedTextLayer.id}`;
    if (revisionChanged || candidateTextTargetKey !== targetKey) {
      candidateText = selectedTextLayer.content?.text ?? "";
      candidateTextTargetKey = targetKey;
    }
  }
  return {
    candidateOpacityLayerId,
    candidateOpacity,
    candidateTransformLayerId,
    candidateTransform,
    candidateDurationSceneId,
    candidateDuration,
    candidateTextTargetKey,
    candidateText,
  };
}
