/**
 * Draft editing and recovery state slice: Host draft list, edit buffer, save
 * receipts, debounce autosave, stale base marker and local recovery copy.
 */
function classifySaveError(error) {
  const code = error?.code;
  if (code === "draft_conflict" || code === "idempotency_conflict")
    return "drafts.errorConflict";
  if (code === "project_read_only") return "drafts.errorReadOnly";
  if (code === "project_busy") return "drafts.errorBusy";
  const message = String(error?.message ?? "").toLowerCase();
  if (
    code === "io" ||
    code === "database" ||
    /full|disk|space|locked|busy|存储|磁盘/.test(message)
  ) {
    return "drafts.errorStorage";
  }
  return "drafts.errorGeneric";
}

export function createDraftsController({
  bridge,
  actorId,
  storage,
  render,
  getContext,
  isCurrentResponse: _isCurrentResponse,
  requestNonce,
  readRecoveryCopy,
  writeRecoveryCopy,
  clearRecoveryCopy,
  debounceMs = 350,
  schedule = globalThis.setTimeout.bind(globalThis),
  cancelSchedule = globalThis.clearTimeout.bind(globalThis),
}) {
  let drafts = [];
  let text = "";
  let saveState = "idle";
  let saveErrorKey = null;
  let recoveredNotice = false;
  let draftStale = false;
  let editVersion = 0;
  let savedVersion = 0;
  let timer = null;
  let savePromise = null;
  let savingRequested = false;
  let inFlightVersion = null;
  let epoch = 0;

  function isCurrentProject(requestEpoch, projectId) {
    return epoch === requestEpoch && getContext().projectId === projectId;
  }

  function cancelTimer() {
    if (timer !== null) {
      cancelSchedule(timer);
      timer = null;
    }
  }

  function scheduleSave() {
    cancelTimer();
    timer = schedule(() => {
      timer = null;
      void save();
    }, debounceMs);
  }

  async function load() {
    cancelTimer();
    saveErrorKey = null;
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startEpoch = epoch;
    try {
      const loaded = await bridge.listEditingDrafts({ actorId, projectId });
      if (!isCurrentProject(startEpoch, projectId)) return;
      drafts = Array.isArray(loaded) ? loaded : [];
      const recovered = readRecoveryCopy(storage, actorId, projectId);
      if (recovered && recovered.text.length > 0 && text.length === 0) {
        text = recovered.text;
        editVersion += 1;
        savedVersion = editVersion;
        recoveredNotice = true;
        draftStale = Boolean(
          recovered.baseRevisionId &&
            context.revisionId &&
            recovered.baseRevisionId !== context.revisionId,
        );
        if (!draftStale && context.projectId && bridge) {
          saveState = "saving";
          scheduleSave();
        }
      }
      const hostDraft = drafts.find(
        (draft) =>
          draft.kind === "script" && draft.target?.kind === "project_root",
      );
      if (
        text.length === 0 &&
        hostDraft &&
        typeof hostDraft.payload?.text === "string"
      ) {
        text = hostDraft.payload.text;
        editVersion += 1;
        savedVersion = editVersion;
        saveState = "saved";
        draftStale = Boolean(
          hostDraft.base_revision_id &&
            context.revisionId &&
            hostDraft.base_revision_id !== context.revisionId,
        );
      }
      render();
    } catch {
      // Keep the localized empty state; draft loading errors do not discard input.
    }
  }

  function input(value) {
    const context = getContext();
    text = value;
    editVersion += 1;
    saveErrorKey = null;
    saveState = text.trim().length > 0 ? "saving" : "idle";
    writeRecoveryCopy(storage, actorId, context.projectId, {
      text,
      baseRevisionId: context.revisionId,
      savedAtMs: Date.now(),
    });
    cancelTimer();
    if (text.trim().length > 0 && context.projectId && bridge) scheduleSave();
  }

  /**
   * Persist the latest non-empty edit now (debounce flush / explicit save).
   * Input that changes while a request is in flight invalidates that receipt
   * and queues another save; late responses never mark newer text as saved.
   */
  function save() {
    cancelTimer();
    const context = getContext();
    if (!context.projectId || !bridge || text.trim().length === 0)
      return Promise.resolve();
    if (savePromise) {
      if (inFlightVersion !== editVersion) savingRequested = true;
      return savePromise;
    }
    let lastResponse = null;
    savePromise = (async () => {
      try {
        do {
          savingRequested = false;
          const requestContext = getContext();
          if (!requestContext.projectId || text.trim().length === 0) break;
          if (!requestContext.revisionId) {
            saveState = "failed";
            lastResponse = {
              generation: requestContext.generation,
              projectId: requestContext.projectId,
            };
            break;
          }
          const payload = text;
          const version = editVersion;
          inFlightVersion = version;
          const baseRevisionId = requestContext.revisionId;
          const projectId = requestContext.projectId;
          const startEpoch = epoch;
          const existing = drafts.find(
            (draft) =>
              draft.kind === "script" && draft.target?.kind === "project_root",
          );
          const expectedSeq = existing?.draft_seq ?? 0;
          saveState = "saving";
          saveErrorKey = null;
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
                requestKey: `workbench-draft-${requestNonce()}`,
              });
              return await bridge.listEditingDrafts({ actorId, projectId });
            })();
            if (!isCurrentProject(startEpoch, projectId)) return;
            lastResponse = { epoch: startEpoch, projectId };
            drafts = Array.isArray(reloaded) ? reloaded : [];
            if (version === editVersion) {
              savedVersion = version;
              saveState = "saved";
              saveErrorKey = null;
              recoveredNotice = false;
              draftStale = false;
              clearRecoveryCopy(storage, actorId, projectId);
            } else {
              saveState = "saving";
              savingRequested = text.trim().length > 0;
            }
          } catch (error) {
            if (!isCurrentProject(startEpoch, projectId)) return;
            let reconciled = null;
            if (typeof bridge.listEditingDrafts === "function") {
              try {
                const loaded = await bridge.listEditingDrafts({
                  actorId,
                  projectId,
                });
                if (!isCurrentProject(startEpoch, projectId)) return;
                if (Array.isArray(loaded)) reconciled = loaded;
              } catch {
                // Keep the original save error; receipt reconciliation is best-effort.
              }
            }
            const persisted = reconciled?.find(
              (draft) =>
                draft.kind === "script" &&
                draft.target?.kind === "project_root" &&
                draft.base_revision_id === baseRevisionId &&
                draft.payload?.text === payload,
            );
            if (persisted) {
              lastResponse = { epoch: startEpoch, projectId };
              drafts = reconciled;
              if (version === editVersion) {
                savedVersion = version;
                saveState = "saved";
                saveErrorKey = null;
                recoveredNotice = false;
                draftStale = false;
                clearRecoveryCopy(storage, actorId, projectId);
              } else {
                saveState = "saving";
                savingRequested = text.trim().length > 0;
              }
              continue;
            }
            lastResponse = { epoch: startEpoch, projectId };
            saveState = "failed";
            saveErrorKey = classifySaveError(error);
            return;
          }
        } while (
          savingRequested ||
          (savedVersion !== editVersion && text.trim().length > 0)
        );
      } finally {
        savePromise = null;
        inFlightVersion = null;
        if (
          lastResponse &&
          isCurrentProject(lastResponse.epoch, lastResponse.projectId)
        ) {
          render();
        }
      }
    })();
    return savePromise;
  }

  function discardRecovery() {
    const context = getContext();
    if (!context.projectId) return;
    cancelTimer();
    saveErrorKey = null;
    clearRecoveryCopy(storage, actorId, context.projectId);
    if (recoveredNotice) {
      text = "";
      editVersion += 1;
      savedVersion = editVersion;
      saveState = "idle";
      recoveredNotice = false;
      draftStale = false;
    }
    void load();
  }

  function reset() {
    cancelTimer();
    epoch += 1;
    editVersion += 1;
    savedVersion = editVersion;
    savingRequested = false;
    drafts = [];
    text = "";
    saveState = "idle";
    saveErrorKey = null;
    recoveredNotice = false;
    draftStale = false;
  }

  return {
    get drafts() {
      return drafts;
    },
    get text() {
      return text;
    },
    get saveState() {
      return saveState;
    },
    get saveErrorKey() {
      return saveErrorKey;
    },
    get recoveredNotice() {
      return recoveredNotice;
    },
    get draftStale() {
      return draftStale;
    },
    load,
    input,
    save,
    flush() {
      if (saveState !== "failed" && savedVersion === editVersion) {
        cancelTimer();
        return savePromise ?? Promise.resolve();
      }
      return save();
    },
    discardRecovery,
    reset,
  };
}
