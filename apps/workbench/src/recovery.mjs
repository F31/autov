/**
 * Local unsaved-copy fallback for a failed or interrupted draft save.
 * It is never authoritative and never treated as a saved Host draft.
 */
const PREFIX = "autov.recovery.v1";

export function recoveryKey(actorId, projectId) {
  if (!actorId || !projectId) return null;
  return `${PREFIX}:${encodeURIComponent(actorId)}:${encodeURIComponent(projectId)}:script:project_root`;
}

export function writeRecoveryCopy(storage, actorId, projectId, copy) {
  if (!storage || !copy || typeof copy.text !== "string") return false;
  const key = recoveryKey(actorId, projectId);
  if (!key) return false;
  try {
    storage.setItem(
      key,
      JSON.stringify({
        text: copy.text,
        baseRevisionId: copy.baseRevisionId ?? null,
        savedAtMs: typeof copy.savedAtMs === "number" ? copy.savedAtMs : null,
      }),
    );
    return true;
  } catch {
    return false;
  }
}

export function readRecoveryCopy(storage, actorId, projectId) {
  if (!storage) return null;
  const key = recoveryKey(actorId, projectId);
  if (!key) return null;
  try {
    const raw = storage.getItem(key);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed.text !== "string") return null;
    return {
      text: parsed.text,
      baseRevisionId:
        typeof parsed.baseRevisionId === "string"
          ? parsed.baseRevisionId
          : null,
      savedAtMs: typeof parsed.savedAtMs === "number" ? parsed.savedAtMs : null,
    };
  } catch {
    return null;
  }
}

export function clearRecoveryCopy(storage, actorId, projectId) {
  if (!storage) return false;
  const key = recoveryKey(actorId, projectId);
  if (!key) return false;
  try {
    storage.removeItem(key);
    return true;
  } catch {
    return false;
  }
}
