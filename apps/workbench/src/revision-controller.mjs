/** Loaded Composition Revision state slice for the current EditorContext. */
export function createRevisionController({ bridge, render, getContext, onRevisionLoaded = null }) {
  let revision = null;
  let epoch = 0;

  async function loadRevision() {
    const context = getContext();
    if (!context.projectId || !context.revisionId || !bridge) return;
    const projectId = context.projectId;
    const requestedRevisionId = context.revisionId;
    const requestEpoch = epoch;
    const isCurrent = () => {
      const current = getContext();
      return epoch === requestEpoch
        && current.projectId === projectId
        && current.revisionId === requestedRevisionId;
    };
    try {
      const loaded = await bridge.getRevision({ revisionId: requestedRevisionId });
      if (!isCurrent()) return;
      revision = loaded;
      onRevisionLoaded?.(loaded);
      render();
    } catch {
      if (isCurrent()) revision = null;
    }
  }

  function reset() {
    epoch += 1;
    revision = null;
  }

  return {
    get revision() {
      return revision;
    },
    loadRevision,
    reset
  };
}
