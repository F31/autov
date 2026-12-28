/**
 * Client-local, non-authoritative Undo/Redo hints. Entries are inverse/forward
 * commands that are always replayed through Host PreviewChange and
 * AdoptProposal; this module never stores or becomes a Revision authority.
 */
const PREFIX = "autov.edit-history.v1";
const MAX_ENTRIES = 20;

export function editHistoryKey(workspaceId, actorId, projectId) {
  return `${PREFIX}:${encodeURIComponent(workspaceId ?? "default")}:${encodeURIComponent(actorId ?? "anonymous")}:${encodeURIComponent(projectId ?? "")}`;
}

function validCommands(commands) {
  return (
    Array.isArray(commands) &&
    commands.length > 0 &&
    commands.every(
      (command) =>
        command &&
        typeof command === "object" &&
        typeof command.command === "string",
    )
  );
}

function sanitizeEntry(entry) {
  if (!entry || typeof entry !== "object") return null;
  if (!validCommands(entry.undo) || !validCommands(entry.redo)) return null;
  if (
    entry.afterRevisionId !== null &&
    typeof entry.afterRevisionId !== "string"
  )
    return null;
  return {
    undo: entry.undo,
    redo: entry.redo,
    afterRevisionId: entry.afterRevisionId ?? null,
  };
}

function sanitizeStack(stack) {
  if (!Array.isArray(stack)) return [];
  return stack.map(sanitizeEntry).filter(Boolean).slice(-MAX_ENTRIES);
}

export function readEditHistory(storage, workspaceId, actorId, projectId) {
  const empty = { undo: [], redo: [] };
  if (!projectId || !storage?.getItem) return empty;
  try {
    const raw = storage.getItem(
      editHistoryKey(workspaceId, actorId, projectId),
    );
    if (!raw) return empty;
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || parsed.version !== 1)
      return empty;
    return {
      undo: sanitizeStack(parsed.undo),
      redo: sanitizeStack(parsed.redo),
    };
  } catch {
    return empty;
  }
}

export function rememberEditHistory(
  storage,
  workspaceId,
  actorId,
  projectId,
  history,
) {
  if (!projectId || !storage?.setItem) return false;
  try {
    const payload = {
      version: 1,
      undo: sanitizeStack(history?.undo),
      redo: sanitizeStack(history?.redo),
    };
    storage.setItem(
      editHistoryKey(workspaceId, actorId, projectId),
      JSON.stringify(payload),
    );
    return true;
  } catch {
    return false;
  }
}
