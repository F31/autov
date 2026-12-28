import { element } from "../dom.mjs";
import { createFilterBar } from "../components/filter-bar.mjs";
import { appendMediaPreview } from "../components/media-preview.mjs";
import { renderPageHeader } from "../components/page-header.mjs";
import { renderPageSummary } from "../components/page-summary.mjs";
import { renderStatePanel } from "../components/state-panel.mjs";
import {
  errorDisplay,
  jobDisplayTitle,
  jobStateLabel,
} from "../presentation.mjs";

const ACTIVE_STATES = [
  "queued",
  "running",
  "verifying",
  "reconciling",
  "retry_wait",
  "input_required",
  "cancelling",
];
const CANCEL_HIDDEN_STATES = ["succeeded", "failed", "cancelled", "cancelling"];
const STATE_TONES = Object.freeze({
  queued: "neutral",
  running: "info",
  verifying: "info",
  succeeded: "ok",
  input_required: "warn",
  reconciling: "info",
  retry_wait: "warn",
  failed: "danger",
  cancelling: "warn",
  cancelled: "neutral",
});

function stateTone(state) {
  return STATE_TONES[state] ?? "neutral";
}

/** Progress copy and bar state from Host progress counters; unknown totals stay indeterminate. */
function jobProgressView(job, copy) {
  const progress = job?.progress ?? {};
  const completedNodes = Number(progress.completed_nodes);
  const totalNodes = Number(progress.total_nodes);
  const hasFiniteTotal =
    Number.isFinite(completedNodes) &&
    Number.isFinite(totalNodes) &&
    totalNodes > 0;
  const indeterminate = Boolean(progress.indeterminate) || !hasFiniteTotal;
  const progressText = indeterminate
    ? copy("jobs.progressIndeterminate")
    : copy("jobs.progress", {
        completed: progress.completed_nodes ?? 0,
        total: progress.total_nodes ?? 0,
      });
  return { progress, completedNodes, totalNodes, indeterminate, progressText };
}

/** Localized one-line failure summary; the raw reason stays in technical details. */
function failureSummary(job, copy) {
  if (job?.state !== "failed") return null;
  const message = job.terminal_reason
    ? errorDisplay(job.terminal_reason, copy).message
    : copy("jobs.failedNoReason");
  return copy("jobs.failedSummary", { message });
}

/**
 * Project jobs view. Jobs, results and cancellation outcomes are Host facts
 * injected by the workbench; cancel/read actions remain workbench callbacks.
 */
export function renderJobsPage({
  document,
  copy,
  statusMessage,
  markFocusable,
  locale,
  pageProject,
  filter,
  jobs,
  jobsState,
  hasProject,
  detailId,
  detailState,
  details,
  mediaUrl,
  cancelState,
  cancelOutcome,
  onFilterChange,
  onClearFilters,
  onCancelJob,
  onToggleDetail,
  onRetry = null,
}) {
  const nodes = [];
  nodes.push(
    renderPageHeader({
      document,
      copy,
      titleKey: "jobs.title",
      subtitleKey: "jobs.subtitle",
      project: pageProject,
    }),
  );
  const toolbar = element(document, "div");
  toolbar.className = "page-toolbar";
  const filters = element(document, "div");
  filters.className = "page-toolbar-group";
  filters.append(
    createFilterBar(document, {
      label: copy("jobs.filtersLabel"),
      options: ["all", "active", "succeeded", "failed", "cancelled"].map(
        (key) => ({
          label: copy(`jobs.filter.${key}`),
          pressed: filter === key,
          onSelect: () => onFilterChange(key),
        }),
      ),
    }),
  );
  if (filter !== "all") {
    const clearJobFilters = element(
      document,
      "button",
      copy("jobs.clearFilters"),
    );
    clearJobFilters.type = "button";
    clearJobFilters.className = "quiet";
    clearJobFilters.addEventListener("click", () => onClearFilters());
    filters.append(clearJobFilters);
  }
  toolbar.append(filters);
  nodes.push(toolbar);
  const visibleJobs = jobs.filter((job) => {
    if (filter === "all") return true;
    if (filter === "active") return ACTIVE_STATES.includes(job.state);
    return job.state === filter;
  });
  if (hasProject && jobsState === "ready") {
    const summary = renderPageSummary(document, copy, [
      {
        key: "jobs.summary.active",
        count: jobs.filter((job) => ACTIVE_STATES.includes(job.state)).length,
      },
      {
        key: "jobs.summary.succeeded",
        count: jobs.filter((job) => job.state === "succeeded").length,
      },
      {
        key: "jobs.summary.failedCancelled",
        count: jobs.filter(
          (job) => job.state === "failed" || job.state === "cancelled",
        ).length,
      },
    ]);
    summary.className = "page-summary jobs-stats";
    nodes.push(summary);
  }
  if (!hasProject) {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "info",
        titleKey: "jobs.chooseProject",
        hintKey: "state.chooseProjectHint",
      }),
    );
  } else if (jobsState === "loading" || jobsState === "idle") {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "loading",
        titleKey: "status.loading",
        hintKey: "jobs.loadingHint",
        busy: true,
      }),
    );
  } else if (jobsState === "failed") {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        markFocusable,
        tone: "error",
        titleKey: "jobs.loadFailed",
        hintKey: "jobs.loadFailedHint",
        actionLabelKey: "status.retry",
        onAction: onRetry,
        actionFocusKey: "jobs.retry",
      }),
    );
  } else if (visibleJobs.length === 0) {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "empty",
        titleKey: "jobs.empty",
        hintKey: "jobs.emptyHint",
      }),
    );
  } else {
    const projectName = pageProject?.name ?? null;
    const table = element(document, "div");
    table.className = "delivery-table";
    for (const job of visibleJobs) {
      const row = element(document, "article");
      row.className = "delivery-row job-row";
      row.setAttribute("data-state", job.state ?? "unknown");

      const head = element(document, "div");
      head.className = "job-row-head";
      const jobHeading = element(
        document,
        "h3",
        jobDisplayTitle(job, projectName, copy),
      );
      jobHeading.className = "job-title";
      jobHeading.setAttribute("aria-level", "2");
      const stateBadge = element(
        document,
        "span",
        jobStateLabel(job.state, copy),
      );
      stateBadge.className = `badge badge-${stateTone(job.state)} job-state-badge`;
      head.append(jobHeading, stateBadge);
      row.append(head);

      const {
        progress,
        completedNodes,
        totalNodes,
        indeterminate,
        progressText,
      } = jobProgressView(job, copy);
      const progressWrap = element(document, "div");
      progressWrap.className = "job-progress";
      progressWrap.append(element(document, "p", progressText));
      const progressBar = element(document, "progress");
      progressBar.className = "job-progress-bar";
      progressBar.setAttribute("aria-label", copy("jobs.progressBarLabel"));
      progressBar.setAttribute("aria-valuetext", progressText);
      progressBar.setAttribute("data-state", job.state);
      if (indeterminate) {
        progressBar.setAttribute("data-progress", "indeterminate");
      } else {
        const value = Math.max(0, Math.min(totalNodes, completedNodes));
        progressBar.max = totalNodes;
        progressBar.value = value;
        progressBar.setAttribute("max", totalNodes);
        progressBar.setAttribute("value", value);
        progressBar.setAttribute("data-progress", "determinate");
      }
      progressWrap.append(progressBar);
      if (progress.phase) {
        const phaseText = element(
          document,
          "p",
          copy("jobs.phase", { phase: progress.phase }),
        );
        phaseText.className = "job-phase";
        progressWrap.append(phaseText);
      }
      row.append(progressWrap);

      if (ACTIVE_STATES.includes(job.state)) {
        const liveParts = [jobStateLabel(job.state, copy), progressText];
        if (progress.phase)
          liveParts.push(copy("jobs.phase", { phase: progress.phase }));
        const live = element(document, "p", liveParts.join(" · "));
        live.className = "sr-only job-progress-live";
        live.setAttribute("role", "status");
        live.setAttribute("aria-live", "polite");
        live.setAttribute("aria-atomic", "true");
        row.append(live);
      }

      const failure = failureSummary(job, copy);
      if (failure) {
        const failureNode = element(document, "p", failure);
        failureNode.className = "job-failure-summary";
        row.append(failureNode);
      }

      const actions = element(document, "div");
      actions.className = "job-row-actions";
      if (!CANCEL_HIDDEN_STATES.includes(job.state)) {
        const cancelButton = element(document, "button", copy("jobs.cancel"));
        cancelButton.type = "button";
        cancelButton.className = "secondary";
        cancelButton.addEventListener("click", () => onCancelJob(job));
        actions.append(cancelButton);
      }
      const detailButton = element(
        document,
        "button",
        copy(detailId === job.job_id ? "jobs.hideDetails" : "jobs.showDetails"),
      );
      detailButton.type = "button";
      detailButton.className = "secondary";
      markFocusable(detailButton, `jobs.detail.${job.job_id}`);
      detailButton.addEventListener("click", () => onToggleDetail(job));
      actions.append(detailButton);
      row.append(actions);

      const tech = element(document, "details");
      tech.className = "checks-tech job-tech";
      tech.append(element(document, "summary", copy("jobs.techDetails")));
      tech.append(
        element(
          document,
          "p",
          copy("jobs.techJob", { job: job.job_id ?? "—" }),
        ),
      );
      tech.append(
        element(document, "p", copy("jobs.plan", { plan: job.plan_id ?? "—" })),
      );
      if (job.terminal_reason) {
        tech.append(
          element(
            document,
            "p",
            copy("jobs.rawReason", { reason: job.terminal_reason }),
          ),
        );
      }
      row.append(tech);

      if (detailId === job.job_id) {
        const detail = element(document, "div");
        detail.className = "delivery-detail";
        if (detailState === "loading") {
          detail.append(statusMessage(document, copy("status.loading")));
        } else if (detailState === "failed") {
          detail.append(statusMessage(document, copy("jobs.resultFailed")));
        } else if (details) {
          const resultJob = details.job ?? {};
          const meta = element(
            document,
            "p",
            copy("jobs.jobMeta", {
              hash: String(resultJob.plan_hash ?? "").slice(0, 12),
              cancel: copy(resultJob.cancel_requested ? "jobs.yes" : "jobs.no"),
              value: resultJob.updated_at_ms
                ? new Date(resultJob.updated_at_ms).toLocaleString(locale)
                : "—",
            }),
          );
          meta.className = "job-result-meta";
          detail.append(meta);
          detail.append(
            element(
              document,
              "p",
              copy("jobs.resultArtifacts", {
                count: (details.artifacts ?? []).length,
              }),
            ),
          );
          for (const view of details.artifacts ?? []) {
            const artifact = view.artifact ?? view;
            detail.append(
              element(
                document,
                "p",
                copy("jobs.resultArtifact", {
                  id: artifact.artifact_id ?? artifact.artifactId ?? "",
                  kind: artifact.kind ?? "",
                  type: artifact.media_type ?? "",
                  bytes: artifact.byte_len ?? 0,
                  hash: String(artifact.content_hash ?? "").slice(0, 12),
                }),
              ),
            );
            appendMediaPreview(detail, {
              document,
              copy,
              mediaType: artifact.media_type,
              contentHash: artifact.content_hash,
              mediaUrl,
            });
          }
          if (details.import_report) {
            detail.append(
              element(document, "p", copy("jobs.resultImportReport")),
            );
          }
        }
        row.append(detail);
      }
      table.append(row);
    }
    nodes.push(table);
    if (cancelState === "cancelling") {
      nodes.push(statusMessage(document, copy("jobs.cancelling")));
    } else if (cancelState === "failed") {
      nodes.push(statusMessage(document, copy("jobs.cancelFailed")));
    } else if (cancelState === "done") {
      const key =
        cancelOutcome &&
        ["requested", "already_cancelled", "already_terminal"].includes(
          cancelOutcome,
        )
          ? `jobs.cancelOutcome.${cancelOutcome}`
          : "jobs.cancelFailed";
      nodes.push(statusMessage(document, copy(key)));
    }
  }
  return nodes;
}
