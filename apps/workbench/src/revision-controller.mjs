/** Loaded Composition Revision state slice for the current EditorContext. */
export function createRevisionController({
  bridge,
  render,
  getContext,
  onRevisionLoaded = null,
}) {
  let revision = null;
  let epoch = 0;
  let state = "idle";

  async function loadRevision() {
    const context = getContext();
    if (!context.projectId || !context.revisionId || !bridge) {
      state = "idle";
      return;
    }
    const projectId = context.projectId;
    const requestedRevisionId = context.revisionId;
    const requestEpoch = epoch;
    state = "loading";
    render();
    const isCurrent = () => {
      const current = getContext();
      return (
        epoch === requestEpoch &&
        current.projectId === projectId &&
        current.revisionId === requestedRevisionId
      );
    };
    try {
      const loaded = await bridge.getRevision({
        revisionId: requestedRevisionId,
      });
      if (!isCurrent()) return;
      revision = loaded;
      state = "ready";
      onRevisionLoaded?.(loaded);
      render();
    } catch {
      if (isCurrent()) {
        revision = null;
        state = "failed";
        render();
      }
    }
  }

  function reset() {
    epoch += 1;
    revision = null;
    state = "idle";
  }

  return {
    get revision() {
      return revision;
    },
    get state() {
      return state;
    },
    loadRevision,
    reset,
  };
}
