/**
 * Delivery manual-review state/action slice. Owns note drafts and request
 * status; Host recordAcceptanceReview write, reload and scope policies are
 * injected by the workbench.
 */
export function createDeliveryReviewController({
  bridge,
  actorId,
  render,
  getScope,
  reloadDeliveries,
  reloadAllDeliveries,
}) {
  let notes = {};
  let state = "idle";
  let acceptanceId = null;

  function setNote(id, value) {
    notes[id] = value;
  }

  async function review(report, decision) {
    if (!bridge || !report?.job_id) return;
    const id = report.acceptance_id;
    acceptanceId = id;
    state = "saving";
    render();
    try {
      const note = (notes[id] ?? "").trim();
      await bridge.recordAcceptanceReview({
        actorId,
        jobId: report.job_id,
        decision,
        note: note || null,
      });
      state = decision === "accept" ? "accepted" : "rejected";
      if (getScope() === "all") await reloadAllDeliveries();
      else await reloadDeliveries();
    } catch (error) {
      state =
        error?.code === "authorization_required"
          ? "approvalRequired"
          : "failed";
    }
    render();
  }

  function reset() {
    notes = {};
    state = "idle";
    acceptanceId = null;
  }

  return {
    get notes() {
      return notes;
    },
    get state() {
      return state;
    },
    get acceptanceId() {
      return acceptanceId;
    },
    setNote,
    review,
    reset,
  };
}
