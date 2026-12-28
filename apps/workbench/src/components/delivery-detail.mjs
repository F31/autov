import { element } from "../dom.mjs";
/**
 * Acceptance report details + manual review controls. Review state, notes and
 * Host writes are owned by the workbench and injected through callbacks.
 */
export function appendDeliveryDetail(
  row,
  report,
  {
    document,
    copy,
    markFocusable,
    statusMessage,
    locale,
    projectName = null,
    openId,
    notes,
    reviewState,
    reviewAcceptanceId,
    onToggle,
    onNoteChange,
    onReview,
  },
) {
  const isOpen = openId === report.acceptance_id;
  const toggle = element(
    document,
    "button",
    copy(isOpen ? "delivery.hideDetails" : "delivery.showDetails"),
  );
  toggle.type = "button";
  markFocusable(toggle, `delivery.detail.${report.acceptance_id}`);
  toggle.addEventListener("click", () => onToggle(report.acceptance_id));
  row.append(toggle);
  if (!isOpen) return;
  const detail = element(document, "div");
  detail.className = "delivery-detail";
  if (projectName)
    detail.append(
      element(
        document,
        "p",
        copy("delivery.projectItem", { name: projectName }),
      ),
    );
  detail.append(
    element(
      document,
      "p",
      copy("delivery.jobPlan", {
        job: report.job_id ?? "",
        plan: report.plan_id ?? "",
        hash: String(report.plan_hash ?? "").slice(0, 12),
      }),
    ),
  );
  if (report.goal?.title)
    detail.append(
      element(
        document,
        "p",
        copy("delivery.goalTitle", { title: report.goal.title }),
      ),
    );
  detail.append(
    element(
      document,
      "p",
      copy("delivery.technical", { status: report.technical_status ?? "" }),
    ),
  );
  detail.append(
    element(
      document,
      "p",
      copy("delivery.policy", { status: report.policy_status ?? "" }),
    ),
  );
  detail.append(
    element(
      document,
      "p",
      copy("delivery.review", { status: report.review_status ?? "" }),
    ),
  );
  detail.append(
    element(
      document,
      "p",
      copy("delivery.outputs", {
        count: (report.required_outputs ?? []).length,
      }),
    ),
  );
  detail.append(
    element(
      document,
      "p",
      copy("delivery.losses", { count: (report.losses ?? []).length }),
    ),
  );
  detail.append(
    element(
      document,
      "p",
      copy("delivery.warnings", { count: (report.warnings ?? []).length }),
    ),
  );
  detail.append(
    element(
      document,
      "p",
      copy("delivery.evidenceRefs", {
        count: (report.evidence_refs ?? []).length,
      }),
    ),
  );
  for (const output of report.required_outputs ?? []) {
    detail.append(
      element(
        document,
        "p",
        copy("delivery.outputItem", {
          kind: output.artifact_kind ?? "",
          mediaType: output.media_type ?? "",
          state: copy(
            output.satisfied
              ? "delivery.outputSatisfied"
              : "delivery.outputMissing",
          ),
          artifacts: (output.artifacts ?? []).length,
        }),
      ),
    );
  }
  for (const loss of report.losses ?? [])
    detail.append(
      element(document, "p", copy("delivery.lossItem", { text: loss })),
    );
  for (const warning of report.warnings ?? [])
    detail.append(
      element(document, "p", copy("delivery.warningItem", { text: warning })),
    );
  for (const evidence of report.evidence_refs ?? []) {
    detail.append(
      element(
        document,
        "p",
        copy("delivery.evidenceItem", { hash: String(evidence).slice(0, 12) }),
      ),
    );
  }
  if (report.review) {
    detail.append(
      element(
        document,
        "p",
        copy("delivery.reviewRecord", {
          decision: copy(`delivery.decision.${report.review.decision}`),
          actor: report.review.actor ?? "",
          time: new Date(report.review.reviewed_at_ms).toLocaleString(locale),
        }),
      ),
    );
    if (report.review.note)
      detail.append(
        element(
          document,
          "p",
          copy("delivery.reviewRecordNote", { note: report.review.note }),
        ),
      );
  }
  if (report.updated_at_ms) {
    detail.append(
      element(
        document,
        "p",
        copy("delivery.updatedAt", {
          value: new Date(report.updated_at_ms).toLocaleString(locale),
        }),
      ),
    );
  }
  const noteInput = element(document, "input");
  noteInput.type = "text";
  noteInput.className = "field";
  noteInput.setAttribute("aria-label", copy("delivery.reviewNote"));
  noteInput.value = notes[report.acceptance_id] ?? "";
  noteInput.addEventListener("input", () =>
    onNoteChange(report.acceptance_id, noteInput.value),
  );
  detail.append(noteInput);
  const saving =
    reviewState === "saving" && reviewAcceptanceId === report.acceptance_id;
  const accept = element(document, "button", copy("delivery.accept"));
  accept.type = "button";
  accept.disabled = saving;
  accept.addEventListener("click", () => onReview(report, "accept"));
  const reject = element(document, "button", copy("delivery.reject"));
  reject.type = "button";
  reject.disabled = saving;
  reject.addEventListener("click", () => onReview(report, "reject"));
  detail.append(accept, reject);
  if (reviewAcceptanceId === report.acceptance_id) {
    const key =
      reviewState === "saving"
        ? "delivery.reviewSaving"
        : reviewState === "accepted"
          ? "delivery.reviewAccepted"
          : reviewState === "rejected"
            ? "delivery.reviewRejected"
            : reviewState === "approvalRequired"
              ? "delivery.reviewApprovalRequired"
              : reviewState === "failed"
                ? "delivery.reviewFailed"
                : null;
    if (key) detail.append(statusMessage(document, copy(key)));
  }
  row.append(detail);
}
