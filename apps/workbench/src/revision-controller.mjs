/** Loaded Composition Revision state slice for the current EditorContext. */
export function createRevisionController({ bridge, render, getContext, isCurrentResponse, onRevisionLoaded = null }) {
  let revision = null;

  async function loadRevision() {
    const context = getContext();
    if (!context.projectId || !context.revisionId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const loaded = await bridge.getRevision({ revisionId: context.revisionId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      revision = loaded;
      onRevisionLoaded?.(loaded);
      render();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) revision = null;
    }
  }

  function reset() {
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
