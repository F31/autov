import { element } from "../dom.mjs";
import { createFilterBar } from "../components/filter-bar.mjs";
import { appendMediaPreview } from "../components/media-preview.mjs";
import { renderPageSummary } from "../components/page-summary.mjs";
import { renderStatePanel } from "../components/state-panel.mjs";

const ACTIVE_STATES = ["queued", "running", "verifying", "reconciling", "retry_wait", "input_required", "cancelling"];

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
  onRetry = null
}) {
  const nodes = [];
  nodes.push(element(document, "h1", copy("jobs.title")));
  nodes.push(element(document, "p", copy("jobs.subtitle")));
  if (pageProject) nodes.push(element(document, "p", copy("projects.currentName", { name: pageProject.name })));
  nodes.push(createFilterBar(document, {
    label: copy("jobs.filtersLabel"),
    options: ["all", "active", "succeeded", "failed", "cancelled"].map((key) => ({
      label: copy(`jobs.filter.${key}`),
      pressed: filter === key,
      onSelect: () => onFilterChange(key)
    }))
  }));
  if (filter !== "all") {
    const clearJobFilters = element(document, "button", copy("jobs.clearFilters"));
    clearJobFilters.type = "button";
    clearJobFilters.addEventListener("click", () => onClearFilters());
    nodes.push(clearJobFilters);
  }
  const visibleJobs = jobs.filter((job) => {
    if (filter === "all") return true;
    if (filter === "active") return ACTIVE_STATES.includes(job.state);
    return job.state === filter;
  });
  if (hasProject && jobsState === "ready") {
    nodes.push(renderPageSummary(document, copy, [
      { key: "jobs.filter.all", count: jobs.length },
      { key: "jobs.filter.active", count: jobs.filter((job) => ACTIVE_STATES.includes(job.state)).length },
      { key: "jobs.filter.succeeded", count: jobs.filter((job) => job.state === "succeeded").length },
      { key: "jobs.filter.failed", count: jobs.filter((job) => job.state === "failed").length }
    ]));
  }
  if (!hasProject) {
    nodes.push(renderStatePanel({
      document,
      copy,
      tone: "info",
      titleKey: "jobs.chooseProject",
      hintKey: "state.chooseProjectHint"
    }));
  } else if (jobsState === "loading" || jobsState === "idle") {
    nodes.push(renderStatePanel({
      document,
      copy,
      tone: "loading",
      titleKey: "status.loading",
      hintKey: "jobs.loadingHint",
      busy: true
    }));
  } else if (jobsState === "failed") {
    nodes.push(renderStatePanel({
      document,
      copy,
      markFocusable,
      tone: "error",
      titleKey: "jobs.loadFailed",
      hintKey: "jobs.loadFailedHint",
      actionLabelKey: "status.retry",
      onAction: onRetry,
      actionFocusKey: "jobs.retry"
    }));
  } else if (visibleJobs.length === 0) {
    nodes.push(renderStatePanel({
      document,
      copy,
      tone: "empty",
      titleKey: "jobs.empty",
      hintKey: "jobs.emptyHint"
    }));
  } else {
    const table = element(document, "div");
    table.className = "delivery-table";
    for (const job of visibleJobs) {
      const row = element(document, "article");
      row.className = "delivery-row job-row";
      const jobHeading = element(document, "h3", job.job_id);
      jobHeading.setAttribute("aria-level", "2");
      row.append(jobHeading);
      row.append(element(document, "p", copy("jobs.plan", { plan: job.plan_id })));
      const stateLabel = element(document, "span", copy(`jobs.state.${job.state}`));
      stateLabel.className = `job-state status-${job.state}`;
      row.append(stateLabel);
      row.append(element(document, "p", copy(`jobs.kind.${job.kind ?? "operation"}`)));
      const progress = job.progress ?? {};
      const completedNodes = Number(progress.completed_nodes);
      const totalNodes = Number(progress.total_nodes);
      const hasFiniteTotal = Number.isFinite(completedNodes) && Number.isFinite(totalNodes) && totalNodes > 0;
      const indeterminate = Boolean(progress.indeterminate) || !hasFiniteTotal;
      const progressText = indeterminate
        ? copy("jobs.progressIndeterminate")
        : copy("jobs.progress", {
          completed: progress.completed_nodes ?? 0,
          total: progress.total_nodes ?? 0
        });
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
      row.append(progressWrap);
      if (progress.phase) row.append(element(document, "p", copy("jobs.phase", { phase: progress.phase })));
      row.append(element(document, "p", job.terminal_reason ?? ""));
      if (!["succeeded", "failed", "cancelled", "cancelling"].includes(job.state)) {
        const cancelButton = element(document, "button", copy("jobs.cancel"));
        cancelButton.type = "button";
        cancelButton.addEventListener("click", () => onCancelJob(job));
        row.append(cancelButton);
      }
      const detailButton = element(document, "button", copy(detailId === job.job_id
        ? "jobs.hideDetails"
        : "jobs.showDetails"));
      detailButton.type = "button";
      markFocusable(detailButton, `jobs.detail.${job.job_id}`);
      detailButton.addEventListener("click", () => onToggleDetail(job));
      row.append(detailButton);
      if (detailId === job.job_id) {
        const detail = element(document, "div");
        detail.className = "delivery-detail";
        if (detailState === "loading") {
          detail.append(statusMessage(document, copy("status.loading")));
        } else if (detailState === "failed") {
          detail.append(statusMessage(document, copy("jobs.resultFailed")));
        } else if (details) {
          const resultJob = details.job ?? {};
          detail.append(element(document, "p", copy("jobs.jobMeta", {
            hash: String(resultJob.plan_hash ?? "").slice(0, 12),
            cancel: copy(resultJob.cancel_requested ? "jobs.yes" : "jobs.no"),
            value: resultJob.updated_at_ms
              ? new Date(resultJob.updated_at_ms).toLocaleString(locale)
              : "—"
          })));
          detail.append(element(document, "p", copy("jobs.resultArtifacts", {
            count: (details.artifacts ?? []).length
          })));
          for (const view of details.artifacts ?? []) {
            const artifact = view.artifact ?? view;
            detail.append(element(document, "p", copy("jobs.resultArtifact", {
              id: artifact.artifact_id ?? artifact.artifactId ?? "",
              kind: artifact.kind ?? "",
              type: artifact.media_type ?? "",
              bytes: artifact.byte_len ?? 0,
              hash: String(artifact.content_hash ?? "").slice(0, 12)
            })));
            appendMediaPreview(detail, {
              document, copy, mediaType: artifact.media_type, contentHash: artifact.content_hash, mediaUrl
            });
          }
          if (details.import_report) {
            detail.append(element(document, "p", copy("jobs.resultImportReport")));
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
      const key = cancelOutcome && ["requested", "already_cancelled", "already_terminal"].includes(cancelOutcome)
        ? `jobs.cancelOutcome.${cancelOutcome}`
        : "jobs.cancelFailed";
      nodes.push(statusMessage(document, copy(key)));
    }
  }
  return nodes;
}
