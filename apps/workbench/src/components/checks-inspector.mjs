import { element } from "../dom.mjs";
import { targetIdentity } from "../locate.mjs";

/**
 * Video checks inspector. Checks/detail data comes from Host; refresh,
 * locate and revalidate are workbench callbacks.
 */
export function appendChecksInspector(parent, {
  document,
  copy,
  markFocusable,
  statusMessage,
  checks,
  checkDetail,
  onRefresh,
  onLocate,
  onRevalidate
}) {
  const checkButton = element(document, "button", copy("checks.refresh"));
  markFocusable(checkButton, "checks.refresh");
  checkButton.type = "button";
  checkButton.addEventListener("click", () => onRefresh());
  parent.append(element(document, "h3", copy("checks.label")), checkButton);
  if (checks === null) {
    parent.append(statusMessage(document, copy("checks.notRun")));
  } else if (checks.stale) {
    parent.append(statusMessage(document, copy("checks.stale")));
  } else if (checks.passed) {
    parent.append(statusMessage(document, copy("checks.passed")));
  } else if ((checks.counts?.blocking ?? 0) > 0) {
    parent.append(statusMessage(document, copy("checks.blocked")));
  } else if (checks.complete === false) {
    parent.append(statusMessage(document, copy("checks.incompleteStatus")));
  } else {
    parent.append(statusMessage(document, copy("checks.issuesFound")));
  }
  if (checks && !checks.stale && !checks.passed) {
    parent.append(element(document, "p", copy("checks.count", { count: checks.counts?.total ?? 0 })));
    if (checks.counts) {
      parent.append(element(document, "p", copy("checks.countsDetail", {
        error: checks.counts.error ?? 0,
        warning: checks.counts.warning ?? 0,
        info: checks.counts.info ?? 0,
        blocking: checks.counts.blocking ?? 0
      })));
    }
  }
  if (checks) {
    parent.append(element(document, "p", copy("checks.meta", {
      version: checks.rule_set_version ?? "—",
      digest: String(checks.input_digest ?? "").slice(0, 12) || "—",
      complete: copy(checks.complete ? "checks.complete" : "checks.incomplete")
    })));
    const scopes = checks.scopes ?? [];
    if (scopes.length > 0) {
      parent.append(element(document, "h4", copy("checks.coverageLabel")));
      for (const status of scopes) {
        parent.append(element(document, "p", copy("checks.coverageItem", {
          scope: copy(`checks.scope.${status.scope}`),
          coverage: copy(`checks.coverage.${status.coverage}`),
          count: status.issue_count ?? 0
        })));
      }
    }
    if ((checks.draft_counts?.total ?? 0) > 0) {
      parent.append(element(document, "p", copy("checks.draftCount", { count: checks.draft_counts.total })));
    }
    if (checks.stale && checks.stale_reason) {
      parent.append(statusMessage(document, copy("checks.staleReason", { reason: checks.stale_reason })));
    }
  }
  const issueList = checks ? [...(checks.issues ?? []), ...(checks.draft_issues ?? [])] : [];
  if (issueList.length > 0) {
    parent.append(element(document, "h3", copy("checks.issuesTitle")));
    for (const issue of issueList) {
      const row = element(document, "div");
      row.className = "issue-row";
      const severity = element(document, "span", copy(`checks.severity.${issue.severity ?? "info"}`));
      severity.className = `severity ${issue.severity ?? "info"}`;
      row.append(severity);
      row.append(element(document, "span", issue.rule_id));
      const identity = targetIdentity(issue.target);
      row.append(element(document, "span", `${copy(`checks.target.${identity.kind}`)} ${identity.id}`));
      const locateButton = element(document, "button", copy("checks.locate"));
      markFocusable(locateButton, `check.locate.${issue.issue_id}`);
      locateButton.type = "button";
      locateButton.addEventListener("click", () => onLocate(issue));
      row.append(locateButton);
      const recheckButton = element(document, "button", copy("checks.recheck"));
      markFocusable(recheckButton, `check.recheck.${issue.issue_id}`);
      recheckButton.type = "button";
      recheckButton.addEventListener("click", () => onRevalidate(issue));
      row.append(recheckButton);
      if (issue.message) row.append(element(document, "div", issue.message));
      if (issue.suggestion) row.append(element(document, "div", copy("checks.suggestion", { text: issue.suggestion })));
      if (issue.missing_evidence) row.append(element(document, "div", copy("checks.missingEvidence")));
      if ((issue.evidence_refs ?? []).length > 0) {
        row.append(element(document, "div", copy("checks.evidenceCount", { count: issue.evidence_refs.length })));
        row.append(element(document, "div", copy("checks.evidenceList", {
          refs: issue.evidence_refs.slice(0, 3).map((ref) => String(ref).slice(0, 12)).join(", ")
        })));
      }
      parent.append(row);
    }
  }
  if (checkDetail) {
    parent.append(statusMessage(document, copy("checks.detail", {
      disposition: copy(`checks.disposition.${checkDetail.disposition}`)
    })));
  }
}
