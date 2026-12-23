import { element } from "../dom.mjs";
import { createFilterBar } from "../components/filter-bar.mjs";
import { renderPageSummary } from "../components/page-summary.mjs";
import { renderStatePanel } from "../components/state-panel.mjs";

/**
 * Delivery view. Host reports, acceptance state and filters are injected;
 * review writes and scope loading remain callbacks owned by the workbench.
 */
export function renderDeliveryPage({
  document,
  copy,
  statusMessage,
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
  onRetry = null
}) {
  const nodes = [];
  nodes.push(element(document, "h1", copy("delivery.title")));
  nodes.push(element(document, "p", copy("delivery.subtitle")));
  if (pageProject) nodes.push(element(document, "p", copy("projects.currentName", { name: pageProject.name })));
  const scopeButton = element(document, "button", scope === "all"
    ? copy("delivery.scopeProject")
    : copy("delivery.scopeAll"));
  scopeButton.type = "button";
  scopeButton.addEventListener("click", () => onToggleScope());
  nodes.push(scopeButton);
  nodes.push(createFilterBar(document, {
    label: copy("delivery.filterLabel"),
    options: ["all", "accepted", "ready_for_review", "blocked"].map((key) => ({
      label: copy(`delivery.filter.${key}`),
      pressed: filter === key,
      onSelect: () => onFilterChange(key)
    }))
  }));
  if (scope !== "project" || filter !== "all") {
    const clearDeliveryFilters = element(document, "button", copy("delivery.clearFilters"));
    clearDeliveryFilters.type = "button";
    clearDeliveryFilters.addEventListener("click", () => onClearFilters());
    nodes.push(clearDeliveryFilters);
  }
  const matchesDeliveryStatus = (report) =>
    filter === "all" || report.delivery_status === filter;
  const visibleAllDeliveries = allDeliveries.filter(({ report }) => matchesDeliveryStatus(report));
  const visibleDeliveries = (Array.isArray(deliveries) ? deliveries : []).filter(matchesDeliveryStatus);
  const summaryDeliveries = scope === "all" ? allDeliveries.map(({ report }) => report) : deliveries;
  if ((scope === "all" && allDeliveriesState === "ready")
    || (scope !== "all" && hasProject && deliveriesState === "ready")) {
    nodes.push(renderPageSummary(document, copy, [
      { key: "delivery.filter.all", count: summaryDeliveries.length },
      { key: "delivery.filter.accepted", count: summaryDeliveries.filter((report) => report.delivery_status === "accepted").length },
      { key: "delivery.filter.ready_for_review", count: summaryDeliveries.filter((report) => report.delivery_status === "ready_for_review").length },
      { key: "delivery.filter.blocked", count: summaryDeliveries.filter((report) => report.delivery_status === "blocked").length }
    ]));
  }
  if (scope === "all") {
    if (allDeliveriesState === "loading" || allDeliveriesState === "idle") {
      nodes.push(renderStatePanel({
        document,
        copy,
        tone: "loading",
        titleKey: "menu.deliveriesLoading",
        hintKey: "delivery.loadingHint",
        busy: true
      }));
    } else if (allDeliveriesState === "failed") {
      nodes.push(renderStatePanel({
        document,
        copy,
        tone: "error",
        titleKey: "delivery.loadFailed",
        hintKey: "delivery.loadFailedHint",
        actionLabelKey: "status.retry",
        onAction: onRetry
      }));
    } else if (visibleAllDeliveries.length === 0) {
      nodes.push(renderStatePanel({
        document,
        copy,
        tone: "empty",
        titleKey: "menu.noDeliveries",
        hintKey: "delivery.emptyHint"
      }));
    } else {
      const table = element(document, "div");
      table.className = "delivery-table";
      for (const { project, report } of visibleAllDeliveries) {
        const row = element(document, "article");
        row.className = "delivery-row";
        const deliveryHeading = element(document, "h3", report.acceptance_id);
        deliveryHeading.setAttribute("aria-level", "2");
        row.append(deliveryHeading);
        row.append(element(document, "p", copy("delivery.projectItem", { name: project.name })));
        const statusLabel = element(document, "span", copy(`menu.deliveryStatus.${report.delivery_status}`));
        statusLabel.className = `delivery-status status-${report.delivery_status}`;
        row.append(statusLabel);
        row.append(element(document, "p", copy("delivery.revision", { revision: report.revision_id ?? "" })));
        appendDeliveryDetail(row, report);
        table.append(row);
      }
      nodes.push(table);
    }
  } else if (!hasProject) {
    nodes.push(renderStatePanel({
      document,
      copy,
      tone: "info",
      titleKey: "delivery.chooseProject",
      hintKey: "state.chooseProjectHint"
    }));
  } else if (deliveriesState === "loading" || deliveriesState === "idle") {
    nodes.push(renderStatePanel({
      document,
      copy,
      tone: "loading",
      titleKey: "menu.deliveriesLoading",
      hintKey: "delivery.loadingHint",
      busy: true
    }));
  } else if (deliveriesState === "failed") {
    nodes.push(renderStatePanel({
      document,
      copy,
      tone: "error",
      titleKey: "delivery.loadFailed",
      hintKey: "delivery.loadFailedHint",
      actionLabelKey: "status.retry",
      onAction: onRetry
    }));
  } else if (visibleDeliveries.length === 0) {
    nodes.push(renderStatePanel({
      document,
      copy,
      tone: "empty",
      titleKey: "menu.noDeliveries",
      hintKey: "delivery.emptyHint"
    }));
  } else {
    const table = element(document, "div");
    table.className = "delivery-table";
    for (const report of visibleDeliveries) {
      const row = element(document, "article");
      row.className = "delivery-row";
      const deliveryHeading = element(document, "h3", report.acceptance_id);
      deliveryHeading.setAttribute("aria-level", "2");
      row.append(deliveryHeading);
      row.append(element(document, "p", report.revision_id ?? ""));
      const statusLabel = element(document, "span", copy(`menu.deliveryStatus.${report.delivery_status}`));
      statusLabel.className = `delivery-status status-${report.delivery_status}`;
      row.append(statusLabel);
      row.append(element(document, "p", copy("delivery.revision", { revision: report.revision_id ?? "" })));
      appendDeliveryDetail(row, report);
      table.append(row);
    }
    nodes.push(table);
  }
  return nodes;
}
