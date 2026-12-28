import { VIEWS } from "./editor-context.mjs";

/**
 * Local-only non-authoritative editor position memory. It stores no draft
 * content, no Revision, no domain facts: only view, stable selection IDs and
 * playhead per workspace+actor+project so a restart can reopen where the user
 * was. Failures are silent and never affect Host data.
 */
const PREFIX = "autov.workspace-session.v1";
const RESERVED_IDS = new Set(["__proto__", "constructor", "prototype"]);

export function workspaceSessionKey(workspaceId, actorId) {
  return `${PREFIX}:${encodeURIComponent(workspaceId ?? "default")}:${encodeURIComponent(actorId ?? "anonymous")}`;
}

function validId(value) {
  return (
    typeof value === "string" &&
    value.length > 0 &&
    value.length <= 512 &&
    !RESERVED_IDS.has(value)
  );
}

export function sanitizeSelection(selection) {
  if (!selection || typeof selection !== "object") return { kind: "none" };
  if (selection.kind === "scene" && validId(selection.sceneId)) {
    return { kind: "scene", sceneId: selection.sceneId };
  }
  if (
    selection.kind === "object" &&
    validId(selection.sceneId) &&
    validId(selection.objectId)
  ) {
    return {
      kind: "object",
      sceneId: selection.sceneId,
      objectId: selection.objectId,
    };
  }
  if (selection.kind === "segment" && validId(selection.segmentId)) {
    return { kind: "segment", segmentId: selection.segmentId };
  }
  if (selection.kind === "clip" && validId(selection.trackId)) {
    const clean = { kind: "clip", trackId: selection.trackId };
    if (validId(selection.clipId)) clean.clipId = selection.clipId;
    return clean;
  }
  return { kind: "none" };
}

export function sanitizeEditorPosition(value) {
  if (!value || typeof value !== "object") {
    return { view: "brief", selection: { kind: "none" }, playheadMs: 0 };
  }
  return {
    view: VIEWS.includes(value.view) ? value.view : "brief",
    selection: sanitizeSelection(value.selection),
    playheadMs:
      Number.isFinite(value.playheadMs) && value.playheadMs >= 0
        ? value.playheadMs
        : 0,
  };
}

export function readWorkspaceSession(storage, workspaceId, actorId) {
  const empty = { lastProjectId: null, positions: {} };
  if (!storage?.getItem) return empty;
  try {
    const raw = storage.getItem(workspaceSessionKey(workspaceId, actorId));
    if (!raw) return empty;
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") return empty;
    const positions = {};
    if (parsed.positions && typeof parsed.positions === "object") {
      for (const [projectId, value] of Object.entries(parsed.positions)) {
        if (!validId(projectId) || !value || typeof value !== "object")
          continue;
        positions[projectId] = sanitizeEditorPosition(value);
      }
    }
    return {
      lastProjectId:
        validId(parsed.lastProjectId) &&
        Object.prototype.hasOwnProperty.call(positions, parsed.lastProjectId)
          ? parsed.lastProjectId
          : null,
      positions,
    };
  } catch {
    return empty;
  }
}

function writeWorkspaceSession(storage, workspaceId, actorId, session) {
  if (!storage?.setItem) return false;
  try {
    storage.setItem(
      workspaceSessionKey(workspaceId, actorId),
      JSON.stringify({
        lastProjectId: session.lastProjectId ?? null,
        positions: session.positions ?? {},
      }),
    );
    return true;
  } catch {
    return false;
  }
}

export function readProjectPosition(storage, workspaceId, actorId, projectId) {
  if (!validId(projectId)) return null;
  return (
    readWorkspaceSession(storage, workspaceId, actorId).positions[projectId] ??
    null
  );
}

export function rememberProjectPosition(
  storage,
  workspaceId,
  actorId,
  projectId,
  position,
) {
  if (!validId(projectId)) return null;
  const session = readWorkspaceSession(storage, workspaceId, actorId);
  const clean = sanitizeEditorPosition(position);
  session.positions[projectId] = clean;
  session.lastProjectId = projectId;
  writeWorkspaceSession(storage, workspaceId, actorId, session);
  return clean;
}

export function lastSessionProjectId(storage, workspaceId, actorId) {
  return readWorkspaceSession(storage, workspaceId, actorId).lastProjectId;
}
