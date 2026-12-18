export const VIEWS = Object.freeze(["brief", "storyboard", "animation", "timeline"]);

const SELECTION_KINDS = Object.freeze(["none", "scene", "object", "segment", "clip"]);

function assertView(view) {
  if (!VIEWS.includes(view)) {
    throw new RangeError(`Unsupported editor view: ${String(view)}`);
  }
}

function assertSelection(selection) {
  if (!selection || !SELECTION_KINDS.includes(selection.kind)) {
    throw new RangeError("Editor selection needs a supported kind");
  }
  if (selection.kind === "scene" && !selection.sceneId) {
    throw new TypeError("Scene selection requires sceneId");
  }
  if (selection.kind === "object" && (!selection.sceneId || !selection.objectId)) {
    throw new TypeError("Object selection requires sceneId and objectId");
  }
  if (selection.kind === "segment" && !selection.segmentId) {
    throw new TypeError("Segment selection requires segmentId");
  }
  if (selection.kind === "clip" && !selection.trackId) {
    throw new TypeError("Clip selection requires trackId");
  }
}

/**
 * EditorContext is window/session state only. This object is never serialized
 * into a Revision, draft payload, Plan, or check snapshot.
 */
export function createEditorContext(options = {}) {
  const context = {
    projectId: options.projectId ?? null,
    revisionId: options.revisionId ?? null,
    revisionNumber: options.revisionNumber ?? null,
    view: options.view ?? "brief",
    selection: options.selection ?? { kind: "none" },
    playheadMs: options.playheadMs ?? 0,
    locale: options.locale ?? "zh-CN",
    generation: options.generation ?? 0
  };
  assertView(context.view);
  assertSelection(context.selection);
  return context;
}

export function switchView(context, view) {
  assertView(view);
  return { ...context, view, generation: context.generation + 1 };
}

export function select(context, selection) {
  assertSelection(selection);
  return { ...context, selection: { ...selection }, generation: context.generation + 1 };
}

export function setPlayhead(context, playheadMs) {
  if (typeof playheadMs !== "number" || !Number.isFinite(playheadMs) || playheadMs < 0) {
    throw new RangeError("Playhead must be a non-negative finite number");
  }
  return { ...context, playheadMs, generation: context.generation + 1 };
}

export function switchProject(context, project) {
  if (!project || typeof project.projectId !== "string" || !project.projectId) {
    throw new TypeError("Switching projects requires a projectId");
  }
  return {
    ...context,
    projectId: project.projectId,
    revisionId: project.revisionId ?? null,
    revisionNumber: project.revisionNumber ?? null,
    view: "brief",
    selection: { kind: "none" },
    playheadMs: 0,
    generation: context.generation + 1
  };
}

export function beginRequest(context) {
  return { ...context, generation: context.generation + 1 };
}

/** Late results are accepted only for the same request generation and project. */
export function isCurrentResponse(context, generation, projectId = context.projectId) {
  return context.generation === generation && context.projectId === projectId;
}

export function selectionLabelKey(selection) {
  switch (selection.kind) {
    case "scene":
      return { key: "selection.scene", id: selection.sceneId };
    case "object":
      return { key: "selection.object", id: selection.objectId };
    case "segment":
      return { key: "selection.segment", id: selection.segmentId };
    case "clip":
      return { key: "selection.clip", id: selection.clipId ?? selection.trackId };
    default:
      return { key: "selection.none", id: "" };
  }
}
