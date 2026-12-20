/**
 * Draft editing and recovery state slice: Host draft list, edit buffer, save
 * receipts, stale base marker and short-lived local recovery copy lifecycle.
 */
export function createDraftsController({
  bridge,
  actorId,
  storage,
  render,
  getContext,
  isCurrentResponse,
  requestNonce,
  readRecoveryCopy,
  writeRecoveryCopy,
  clearRecoveryCopy
}) {
  let drafts = [];
  let text = "";
  let saveState = "idle";
  let recoveredNotice = false;
  let draftStale = false;

  async function load() {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const loaded = await bridge.listEditingDrafts({ actorId, projectId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      drafts = Array.isArray(loaded) ? loaded : [];
      const recovered = readRecoveryCopy(storage, actorId, projectId);
      if (recovered && recovered.text.length > 0 && text.length === 0) {
        text = recovered.text;
        recoveredNotice = true;
      }
      const hostDraft = drafts.find((draft) => draft.kind === "script" && draft.target?.kind === "project_root");
      if (text.length === 0 && hostDraft && typeof hostDraft.payload?.text === "string") {
        text = hostDraft.payload.text;
        saveState = "saved";
        draftStale = Boolean(hostDraft.base_revision_id && context.revisionId && hostDraft.base_revision_id !== context.revisionId);
      }
      render();
    } catch {
      // Keep the localized empty state; draft loading errors do not discard input.
    }
  }

  function input(value) {
    const context = getContext();
    text = value;
    writeRecoveryCopy(storage, actorId, context.projectId, {
      text,
      baseRevisionId: context.revisionId,
      savedAtMs: Date.now()
    });
  }

  async function save() {
    const context = getContext();
    if (!context.projectId || !bridge || text.trim().length === 0) return;
    const payload = text;
    const baseRevisionId = context.revisionId;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    if (!baseRevisionId) {
      saveState = "failed";
      render();
      return;
    }
    const existing = drafts.find((draft) => draft.kind === "script" && draft.target?.kind === "project_root");
    const expectedSeq = existing?.draft_seq ?? 0;
    saveState = "saving";
    render();
    try {
      const reloaded = await (async () => {
        await bridge.saveDraft({
          actorId,
          projectId,
          kind: "script",
          target: { kind: "project_root" },
          baseRevisionId,
          expectedSeq,
          payload: { text: payload },
          requestKey: `workbench-draft-${requestNonce()}`
        });
        return await bridge.listEditingDrafts({ actorId, projectId });
      })();
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      drafts = reloaded;
      text = "";
      saveState = "saved";
      recoveredNotice = false;
      draftStale = false;
      clearRecoveryCopy(storage, actorId, projectId);
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) saveState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  function discardRecovery() {
    const context = getContext();
    if (!context.projectId) return;
    clearRecoveryCopy(storage, actorId, context.projectId);
    if (recoveredNotice) {
      text = "";
      saveState = "idle";
      recoveredNotice = false;
      draftStale = false;
    }
    void load();
  }

  function reset() {
    drafts = [];
    text = "";
    saveState = "idle";
    recoveredNotice = false;
    draftStale = false;
  }

  return {
    get drafts() { return drafts; },
    get text() { return text; },
    get saveState() { return saveState; },
    get recoveredNotice() { return recoveredNotice; },
    get draftStale() { return draftStale; },
    load,
    input,
    save,
    discardRecovery,
    reset
  };
}
