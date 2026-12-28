/**
 * Maps a check target to an EditorSelection using stable IDs only.
 * Targets without a selectable editor object stay on the current selection.
 */
export function selectionForCheckTarget(target) {
  if (!target || typeof target.kind !== "string") return null;
  const value = target.target ?? {};
  if (
    target.kind === "scene" &&
    typeof value.scene_id === "string" &&
    value.scene_id
  ) {
    return { kind: "scene", sceneId: value.scene_id };
  }
  if (
    target.kind === "layer" &&
    typeof value.scene_id === "string" &&
    value.scene_id &&
    typeof value.layer_id === "string" &&
    value.layer_id
  ) {
    return {
      kind: "object",
      sceneId: value.scene_id,
      objectId: value.layer_id,
    };
  }
  return null;
}

/** Stable identifier shown next to a localized target kind. */
export function targetIdentity(target) {
  if (!target || typeof target.kind !== "string")
    return { kind: "project", id: "" };
  const value = target.target ?? {};
  const fields = {
    project: "project_id",
    revision: "revision_id",
    scene: "scene_id",
    layer: "layer_id",
    asset: "asset_id",
    draft: "draft_id",
    plan: "plan_id",
    job: "job_id",
    acceptance: "acceptance_id",
  };
  const field = fields[target.kind];
  return {
    kind: target.kind,
    id: field && typeof value[field] === "string" ? value[field] : "",
  };
}
