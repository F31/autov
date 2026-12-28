import { errorMessageKey } from "./errors.mjs";

/** Loads and isolates the Host-resolved read-only timeline for the current revision. */
export function createTimelineController({
  bridge,
  actorId,
  render,
  getContext,
}) {
  let key = null;
  let state = "idle";
  let resolved = null;
  let errorKey = null;
  let epoch = 0;

  function contextKey(context) {
    return context?.projectId && context?.revisionId
      ? `${context.projectId}:${context.revisionId}`
      : null;
  }

  function ensure(context) {
    const nextKey = contextKey(context);
    if (!nextKey || !bridge) return;
    if (
      key === nextKey &&
      (state === "loading" || state === "ready" || state === "error")
    )
      return;
    key = nextKey;
    state = "loading";
    resolved = null;
    errorKey = null;
    epoch += 1;
    const requestEpoch = epoch;
    const projectId = context.projectId;
    const revisionId = context.revisionId;
    void Promise.resolve()
      .then(() => bridge.resolveTimeline({ actorId, projectId, revisionId }))
      .then((view) => {
        if (requestEpoch !== epoch || contextKey(getContext()) !== nextKey)
          return;
        resolved = view;
        state = "ready";
        errorKey = null;
        render();
      })
      .catch((error) => {
        if (requestEpoch !== epoch || contextKey(getContext()) !== nextKey)
          return;
        resolved = null;
        state = "error";
        errorKey = errorMessageKey(error);
        render();
      });
  }

  function reload(context) {
    epoch += 1;
    key = null;
    state = "idle";
    resolved = null;
    errorKey = null;
    ensure(context);
    render();
  }

  function reset() {
    epoch += 1;
    key = null;
    state = "idle";
    resolved = null;
    errorKey = null;
  }

  return {
    get key() {
      return key;
    },
    get state() {
      return state;
    },
    get resolved() {
      return resolved;
    },
    get errorKey() {
      return errorKey;
    },
    ensure,
    reload,
    reset,
  };
}
