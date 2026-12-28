import { element } from "../dom.mjs";
import { createFilterBar } from "../components/filter-bar.mjs";
import { renderPageHeader } from "../components/page-header.mjs";
import { renderPageSummary } from "../components/page-summary.mjs";
import { renderStatePanel } from "../components/state-panel.mjs";

const DELIVERY_TONES = Object.freeze({
  accepted: "ok",
  ready_for_review: "warn",
  blocked: "danger",
});

/**
 * Delivery view. Host reports, acceptance state and filters are injected;
 * review writes and scope loading remain callbacks owned by the workbench.
 */
export function renderDeliveryPage({
  document,
  copy,
  statusMessage: _statusMessage,
  pageProject,
  scope,
  filter,
  allDeliveries,
  allDeliveriesState,
  deliveries,
  deliveriesState,
  hasProject,
  appendDeliveryDetail,
  onToggleScope,
  onFilterChange,
  onClearFilters,
  onRetry = null,
}) {
  const nodes = [];
  const scopeButton = element(
    document,
    "button",
    scope === "all" ? copy("delivery.scopeProject") : copy("delivery.scopeAll"),
  );
  scopeButton.type = "button";
  scopeButton.className = "secondary delivery-scope";
  scopeButton.addEventListener("click", () => onToggleScope());
  nodes.push(
    renderPageHeader({
      document,
      copy,
      titleKey: "delivery.title",
      subtitleKey: "delivery.subtitle",
      project: pageProject,
      actions: [scopeButton],
    }),
  );

  const toolbar = element(document, "div");
  toolbar.className = "page-toolbar";
  const filters = element(document, "div");
  filters.className = "page-toolbar-group";
  filters.append(
    createFilterBar(document, {
      label: copy("delivery.filterLabel"),
      options: ["all", "accepted", "ready_for_review", "blocked"].map(
        (key) => ({
          label: copy(`delivery.filter.${key}`),
          pressed: filter === key,
          onSelect: () => onFilterChange(key),
        }),
      ),
    }),
  );
  if (scope !== "project" || filter !== "all") {
    const clearDeliveryFilters = element(
      document,
      "button",
      copy("delivery.clearFilters"),
    );
    clearDeliveryFilters.type = "button";
    clearDeliveryFilters.className = "quiet";
    clearDeliveryFilters.addEventListener("click", () => onClearFilters());
    filters.append(clearDeliveryFilters);
  }
  toolbar.append(filters);
  nodes.push(toolbar);

  const matchesDeliveryStatus = (report) =>
    filter === "all" || report.delivery_status === filter;
  const visibleAllDeliveries = allDeliveries.filter(({ report }) =>
    matchesDeliveryStatus(report),
  );
  const visibleDeliveries = (
    Array.isArray(deliveries) ? deliveries : []
  ).filter(matchesDeliveryStatus);
  const summaryDeliveries =
    scope === "all" ? allDeliveries.map(({ report }) => report) : deliveries;
  if (
    (scope === "all" && allDeliveriesState === "ready") ||
    (scope !== "all" && hasProject && deliveriesState === "ready")
  ) {
    nodes.push(
      renderPageSummary(document, copy, [
        { key: "delivery.filter.all", count: summaryDeliveries.length },
        {
          key: "delivery.filter.accepted",
          count: summaryDeliveries.filter(
            (report) => report.delivery_status === "accepted",
          ).length,
        },
        {
          key: "delivery.filter.ready_for_review",
          count: summaryDeliveries.filter(
            (report) => report.delivery_status === "ready_for_review",
          ).length,
        },
        {
          key: "delivery.filter.blocked",
          count: summaryDeliveries.filter(
            (report) => report.delivery_status === "blocked",
          ).length,
        },
      ]),
    );
  }

  const renderRow = (report, projectName = null) => {
    const row = element(document, "article");
    row.className = "delivery-row";
    const heading = element(
      document,
      "h3",
      report.goal?.title || copy("delivery.untitled"),
    );
    heading.className = "delivery-title";
    heading.setAttribute("aria-level", "2");
    row.append(heading);
    if (projectName) {
      const project = element(
        document,
        "p",
        copy("delivery.projectItem", { name: projectName }),
      );
      project.className = "delivery-project";
      row.append(project);
    }
    const meta = element(
      document,
      "p",
      copy("delivery.revision", {
        revision: report.revision_id ?? "—",
      }),
    );
    meta.className = "delivery-meta";
    row.append(meta);
    const statusLabel = element(
      document,
      "span",
      copy(`menu.deliveryStatus.${report.delivery_status}`),
    );
    statusLabel.className = `badge badge-${DELIVERY_TONES[report.delivery_status] ?? "neutral"} delivery-status status-${report.delivery_status}`;
    row.append(statusLabel);
    const tech = element(document, "details");
    tech.className = "checks-tech delivery-tech";
    tech.append(element(document, "summary", copy("delivery.techDetails")));
    tech.append(
      element(
        document,
        "p",
        copy("delivery.acceptanceId", { id: report.acceptance_id ?? "—" }),
      ),
    );
    row.append(tech);
    appendDeliveryDetail(row, report);
    return row;
  };

  if (scope === "all") {
    if (allDeliveriesState === "loading" || allDeliveriesState === "idle") {
      nodes.push(
        renderStatePanel({
          document,
          copy,
          tone: "loading",
          titleKey: "menu.deliveriesLoading",
          hintKey: "delivery.loadingHint",
          busy: true,
        }),
      );
    } else if (allDeliveriesState === "failed") {
      nodes.push(
        renderStatePanel({
          document,
          copy,
          tone: "error",
          titleKey: "delivery.loadFailed",
          hintKey: "delivery.loadFailedHint",
          actionLabelKey: "status.retry",
          onAction: onRetry,
        }),
      );
    } else if (visibleAllDeliveries.length === 0) {
      nodes.push(
        renderStatePanel({
          document,
          copy,
          tone: "empty",
          titleKey: "menu.noDeliveries",
          hintKey: "delivery.emptyHint",
        }),
      );
    } else {
      const table = element(document, "div");
      table.className = "delivery-table";
      for (const { project, report } of visibleAllDeliveries) {
        table.append(renderRow(report, project.name));
      }
      nodes.push(table);
    }
  } else if (!hasProject) {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "info",
        titleKey: "delivery.chooseProject",
        hintKey: "state.chooseProjectHint",
      }),
    );
  } else if (deliveriesState === "loading" || deliveriesState === "idle") {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "loading",
        titleKey: "menu.deliveriesLoading",
        hintKey: "delivery.loadingHint",
        busy: true,
      }),
    );
  } else if (deliveriesState === "failed") {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "error",
        titleKey: "delivery.loadFailed",
        hintKey: "delivery.loadFailedHint",
        actionLabelKey: "status.retry",
        onAction: onRetry,
      }),
    );
  } else if (visibleDeliveries.length === 0) {
    nodes.push(
      renderStatePanel({
        document,
        copy,
        tone: "empty",
        titleKey: "menu.noDeliveries",
        hintKey: "delivery.emptyHint",
      }),
    );
  } else {
    const table = element(document, "div");
    table.className = "delivery-table";
    for (const report of visibleDeliveries) {
      table.append(renderRow(report));
    }
    nodes.push(table);
  }
  return nodes;
}
