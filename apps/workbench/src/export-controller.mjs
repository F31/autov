/**
 * Export state slice: prepare/confirm adoption and export_head_changed
 * recovery. Host calls, localized errors and reload callbacks are injected.
 */
export function createExportController({
  bridge,
  actorId,
  render,
  getContext,
  feedback,
  errorMessageKey,
  reloadProjects,
  reloadChecks,
}) {
  let prepared = null;
  let bound = null;

  async function prepare() {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    try {
      prepared = await bridge.prepareExport({
        actorId,
        projectId: context.projectId,
      });
      bound = null;
      feedback.clear();
    } catch (error) {
      prepared = null;
      feedback.set(errorMessageKey(error));
    }
    render();
  }

  async function confirm() {
    const context = getContext();
    if (!context.projectId || !bridge || !prepared) return;
    try {
      bound = await bridge.confirmExport({
        actorId,
        projectId: context.projectId,
        revisionId: prepared.head_revision_id,
        expectedHeadRevisionId: prepared.head_revision_id,
        continueWithDrafts: true,
      });
      prepared = null;
      feedback.clear();
    } catch (error) {
      const message = errorMessageKey(error);
      if (error?.details?.reason === "export_head_changed") {
        await reloadProjects();
        await reloadChecks();
      }
      // Reloads may clear the shared feedback; set the actionable message last.
      feedback.set(message);
    }
    render();
  }

  function clearPrepared() {
    prepared = null;
  }

  function reset() {
    prepared = null;
    bound = null;
  }

  return {
    get prepared() {
      return prepared;
    },
    get bound() {
      return bound;
    },
    prepare,
    confirm,
    clearPrepared,
    reset,
  };
}
