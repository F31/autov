/**
 * Maps a check target to an EditorSelection using stable IDs only.
 * Targets without a selectable editor object stay on the current selection.
 */
export function selectionForCheckTarget(target) {
  if (!target || typeof target.kind !== "string") return null;
  const value = target.target ?? {};
  if (target.kind === "scene" && typeof value.scene_id === "string" && value.scene_id) {
    return { kind: "scene", sceneId: value.scene_id };
  }
  if (
    target.kind === "layer" &&
    typeof value.scene_id === "string" &&
    value.scene_id &&
    typeof value.layer_id === "string" &&
    value.layer_id
  ) {
    return { kind: "object", sceneId: value.scene_id, objectId: value.layer_id };
  }
  return null;
}
