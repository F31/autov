/**
 * Reconcile a restored or previously selected stable target against the
 * freshly loaded Composition. An invalid object/clip falls back to its scene
 * (or none) and reports a notice; it never applies a fix or reuses list indices.
 */
export function reconcileSelection(selection, composition) {
  const unchanged = { selection, changed: false, noticeKey: null };
  if (!selection || selection.kind === "none") return unchanged;
  const scenes = Array.isArray(composition?.scenes) ? composition.scenes : [];
  if (selection.kind === "scene") {
    if (scenes.some((scene) => scene?.id === selection.sceneId))
      return unchanged;
    const first = scenes.find((scene) => typeof scene?.id === "string");
    const fallback = first
      ? { kind: "scene", sceneId: first.id }
      : { kind: "none" };
    const changed =
      fallback.kind !== "scene" || fallback.sceneId !== selection.sceneId;
    return {
      selection: fallback,
      changed,
      noticeKey: changed ? "editor.targetMissing" : null,
    };
  }
  if (selection.kind === "object") {
    const scene = scenes.find((item) => item?.id === selection.sceneId);
    if (
      scene &&
      Array.isArray(scene.layers) &&
      scene.layers.some((layer) => layer?.id === selection.objectId)
    ) {
      return unchanged;
    }
    if (scene) {
      return {
        selection: { kind: "scene", sceneId: scene.id },
        changed: true,
        noticeKey: "editor.targetMissing",
      };
    }
    const first = scenes.find((item) => typeof item?.id === "string");
    return {
      selection: first
        ? { kind: "scene", sceneId: first.id }
        : { kind: "none" },
      changed: true,
      noticeKey: "editor.targetMissing",
    };
  }
  if (selection.kind === "clip") {
    const tracks = Array.isArray(composition?.tracks) ? composition.tracks : [];
    const track = tracks.find((item) => item?.id === selection.trackId);
    const clipExists =
      !selection.clipId ||
      (track?.items ?? []).some((item) => item?.id === selection.clipId);
    if (track && clipExists) return unchanged;
    return {
      selection:
        track && !selection.clipId
          ? { kind: "clip", trackId: track.id }
          : { kind: "none" },
      changed: true,
      noticeKey: "editor.targetMissing",
    };
  }
  return unchanged;
}
