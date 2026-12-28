/**
 * Checks state slice: Host CheckSnapshot, selected issue detail and
 * revalidation. Selection target application and feedback are injected.
 */
export function createChecksController({
  bridge,
  actorId,
  render,
  getContext,
  isCurrentResponse,
  feedback,
  applySelection,
}) {
  let checks = null;
  let checkDetail = null;

  async function load() {
    const context = getContext();
    if (
      !context.projectId ||
      !bridge ||
      typeof bridge.listChecks !== "function"
    )
      return;
    try {
      checks = await bridge.listChecks({
        actorId,
        projectId: context.projectId,
      });
      checkDetail = null;
      if (
        feedback.message === "checks.notRun" ||
        feedback.message === "checks.detailFailed"
      ) {
        feedback.clear();
      }
    } catch {
      feedback.set("checks.notRun");
    }
    render();
  }

  async function revalidate(issue) {
    const context = getContext();
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const detail = await bridge.revalidateCheckIssue({
        actorId,
        projectId,
        revisionId: checks?.revision_id ?? null,
        issueId: issue.issue_id,
        target: issue.target,
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      checkDetail = detail;
      applySelection(issue.target);
      feedback.clear();
    } catch {
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      checkDetail = null;
      feedback.set("checks.detailFailed");
    }
    render();
  }

  function reset() {
    checks = null;
    checkDetail = null;
  }

  return {
    get checks() {
      return checks;
    },
    get checkDetail() {
      return checkDetail;
    },
    load,
    revalidate,
    reset,
  };
}
