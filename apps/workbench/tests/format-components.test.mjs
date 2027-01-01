import test from "node:test";
import assert from "node:assert/strict";
import {
  durationSeconds,
  formatFps,
  transformSummary,
} from "../src/format.mjs";
import { createFilterBar } from "../src/components/filter-bar.mjs";
import { renderHomePage } from "../src/pages/home-page.mjs";
import { renderNewProjectForm } from "../src/components/new-project-form.mjs";
import { renderProjectsPage } from "../src/pages/projects-page.mjs";
import { renderDeliveryPage } from "../src/pages/delivery-page.mjs";
import { renderJobsPage } from "../src/pages/jobs-page.mjs";
import { renderMaterialsPage } from "../src/pages/materials-page.mjs";
import { renderProjectMenu } from "../src/components/project-menu.mjs";
import { renderScriptWorkspace } from "../src/components/script-workspace.mjs";
import { renderBriefWorkspace } from "../src/components/brief-workspace.mjs";
import { renderTimeline } from "../src/components/timeline.mjs";
import { renderStageCanvas } from "../src/components/stage-canvas.mjs";
import { renderTransport } from "../src/components/transport.mjs";
import { renderBriefInspector } from "../src/components/brief-inspector.mjs";
import { renderTimelineInspector } from "../src/components/timeline-inspector.mjs";
import { appendAnimationInspector } from "../src/components/animation-inspector.mjs";
import { appendSceneDurationInspector } from "../src/components/scene-duration-inspector.mjs";
import { appendTextInspector } from "../src/components/text-inspector.mjs";
import { appendShotInspector } from "../src/components/shot-inspector.mjs";
import { appendCandidatePanel } from "../src/components/candidate-panel.mjs";
import { renderConfirmDialog } from "../src/components/modal.mjs";
import { appendChecksInspector } from "../src/components/checks-inspector.mjs";
import {
  appendExportPanel,
  countUnsupportedRenderTracks,
} from "../src/components/export-panel.mjs";
import { appendDeliveryDetail } from "../src/components/delivery-detail.mjs";
import { renderAssistantDrawer } from "../src/components/assistant-drawer.mjs";
import { appendWorkbenchLeftPane } from "../src/components/workbench-left-pane.mjs";
import { renderWorkbenchProjectBar } from "../src/components/workbench-project-bar.mjs";
import { renderStatePanel } from "../src/components/state-panel.mjs";
import {
  assetVisualKind,
  renderAssetCard,
} from "../src/components/asset-card.mjs";
import { renderAppShell } from "../src/components/app-shell.mjs";
import { renderSettingsPage } from "../src/pages/settings-page.mjs";
import { syncInspectorDefaults } from "../src/inspector-defaults.mjs";
import { buildPreviewChanges } from "../src/preview-summary.mjs";

function flattenNodes(root) {
  const result = [];
  const visit = (node) => {
    result.push(node);
    for (const child of node.children ?? []) visit(child);
  };
  visit(root);
  return result;
}

class Button {
  constructor(tag) {
    this.tagName = tag;
    this.attributes = new Map();
    this.children = [];
    this.listeners = [];
    this.textContent = "";
  }
  setAttribute(name, value) {
    this.attributes.set(name, String(value));
  }
  getAttribute(name) {
    return this.attributes.get(name) ?? null;
  }
  append(...children) {
    this.children.push(...children);
  }
  addEventListener(type, listener) {
    this.listeners.push({ type, listener });
  }
  click() {
    for (const listener of this.listeners)
      if (listener.type === "click") listener.listener({ target: this });
  }
}

test("format helpers handle rational durations and transforms", () => {
  assert.equal(
    durationSeconds({ ticks: 5, timebase_num: 1, timebase_den: 1 }),
    5,
  );
  assert.equal(
    durationSeconds({ ticks: 1, timebase_num: 1, timebase_den: 2 }),
    0.5,
  );
  assert.equal(durationSeconds(null), 0);
  assert.equal(
    transformSummary({ x: 1, y: 2, scale_x: 1, scale_y: 1, rotation_deg: 0 }),
    "x 1 · y 2 · scale 1×1 · rotation 0°",
  );
});

test("reusable filter bar delegates state and pressed state to callers", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let selected = null;
  const bar = createFilterBar(document, {
    label: "Filters",
    options: [
      {
        label: "All",
        pressed: true,
        onSelect: () => {
          selected = "all";
        },
      },
      {
        label: "Running",
        pressed: false,
        onSelect: () => {
          selected = "running";
        },
      },
    ],
  });
  assert.equal(bar.getAttribute("aria-label"), "Filters");
  assert.equal(bar.getAttribute("role"), "group");
  assert.equal(bar.children.length, 2);
  assert.equal(bar.children[0].getAttribute("aria-pressed"), "true");
  assert.equal(bar.children[1].getAttribute("aria-pressed"), "false");
  bar.children[1].click();
  assert.equal(selected, "running");
});

test("new project form forwards controlled name and create intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let name = null;
  let created = false;
  const section = renderNewProjectForm({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    name: "My project",
    state: "creating",
    onNameChange: (value) => {
      name = value;
    },
    onCreate: () => {
      created = true;
    },
  });
  const input = section.children.find((child) => child.tagName === "input");
  const create = section.children.find((child) => child.tagName === "button");
  assert.equal(input.value, "My project");
  assert.equal(create.disabled, true);
  input.value = "Renamed";
  for (const listener of input.listeners)
    if (listener.type === "input") listener.listener();
  assert.equal(name, "Renamed");
  for (const listener of create.listeners)
    if (listener.type === "click") listener.listener();
  assert.equal(created, true);
  assert.equal(section.children[0].textContent, "projects.new");
});

test("new project form can describe goal-first creation on the home page", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const section = renderNewProjectForm({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    name: "",
    state: "idle",
    titleKey: "home.createGoal",
    hintKey: "home.createGoalHint",
    labelKey: "home.createGoalLabel",
    placeholderKey: "home.createGoalPlaceholder",
    actionKey: "home.createGoalAction",
    onNameChange: () => {},
    onCreate: () => {},
  });
  assert.equal(section.children[0].textContent, "home.createGoal");
  assert.equal(section.children[1].className, "new-project-hint");
  assert.equal(section.children[1].textContent, "home.createGoalHint");
  const input = section.children.find((child) => child.tagName === "input");
  const create = section.children.find((child) => child.tagName === "button");
  assert.equal(input.placeholder, "home.createGoalPlaceholder");
  assert.equal(input.getAttribute("aria-label"), "home.createGoalLabel");
  assert.equal(create.textContent, "home.createGoalAction");
});

test("home view renders dynamic recent projects ordered by Host update time", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let opened = null;
  let materialsOpened = false;
  const nodes = renderHomePage({
    document,
    copy: (key, values = {}) =>
      `${key}:${values.number ?? values.title ?? values.value ?? ""}`,
    locale: "en",
    projects: [
      {
        projectId: "p-old",
        name: "Older",
        revisionNumber: 1,
        updatedAtMs: 100,
      },
      {
        projectId: "p-new",
        name: "Newer",
        revisionNumber: 2,
        updatedAtMs: 200,
      },
    ],
    lastProjectId: "p-new",
    newProjectForm: null,
    onOpenProject: (project) => {
      opened = project.projectId;
    },
    onOpenProjects: () => {},
    onOpenMaterials: () => {
      materialsOpened = true;
    },
  });
  const grid = nodes.find((node) => node.className === "project-grid");
  assert.equal(grid.children[0].textContent, "Newer");
  assert.equal(
    nodes.some((node) => node.className === "home-hero"),
    true,
  );
  assert.equal(grid.children[0].getAttribute("data-card-initial"), "N");
  assert.equal(grid.children[1].textContent, "Older");
  assert.equal(
    grid.children[0].children.some((node) =>
      node.textContent.startsWith("home.lastEdited"),
    ),
    true,
  );
  assert.equal(
    grid.children[1].children.some((node) =>
      node.textContent.startsWith("home.lastEdited"),
    ),
    false,
  );
  grid.children[0].click();
  assert.equal(opened, "p-new");
  const start = nodes.find((node) => node.className === "home-entry-grid");
  assert.ok(start);
  assert.equal(
    start.getAttribute("aria-label").startsWith("home.startLabel"),
    true,
  );
  const materialsCard = start.children.find((node) =>
    node.className.includes("home-materials-card"),
  );
  const openMaterials = materialsCard.children.find((node) =>
    node.textContent.startsWith("home.openMaterials"),
  );
  assert.ok(openMaterials);
  openMaterials.click();
  assert.equal(materialsOpened, true);
  const projectsCard = start.children.find((node) =>
    node.className.includes("home-projects-card"),
  );
  assert.ok(projectsCard);
  assert.ok(
    projectsCard.children.some((node) =>
      node.textContent.startsWith("home.openProjects"),
    ),
  );
});

test("projects view filters dynamic project state and forwards open intent", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let opened = null;
  const nodes = renderProjectsPage({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    locale: "en",
    projects: [
      {
        projectId: "p-active",
        name: "Active project",
        state: "active",
        draftSummary: { draft_count: 0 },
      },
      {
        projectId: "p-archived",
        name: "Archived project",
        state: "archived",
        draftSummary: { draft_count: 0 },
      },
    ],
    newProjectForm: null,
    query: "",
    stateFilter: "active",
    draftsOnly: false,
    actionState: "idle",
    renameId: null,
    renameValue: "",
    onQueryChange: () => {},
    onClearQuery: () => {},
    onStateFilter: () => {},
    onToggleDrafts: () => {},
    onClearFilters: () => {},
    onRenameStart: () => {},
    onRenameValue: () => {},
    onRenameSave: () => {},
    onRenameCancel: () => {},
    onCopy: () => {},
    onStateChange: () => {},
    onOpen: (project) => {
      opened = project.projectId;
    },
  });
  assert.ok(nodes.some((node) => node.textContent === "projects.resultCount"));
  const grid = nodes.find((node) => node.className === "project-grid");
  assert.equal(grid.children.length, 1);
  assert.equal(grid.children[0].getAttribute("data-card-initial"), "A");
  const open = grid.children[0].children.find(
    (node) => node.textContent === "projects.continue",
  );
  open.click();
  assert.equal(opened, "p-active");
});

test("projects view exposes the missing recycle action and keeps recycled restorable", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const changes = [];
  const nodes = renderProjectsPage({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    locale: "en",
    projects: [
      {
        projectId: "p-active",
        name: "Active project",
        state: "active",
        draftSummary: { draft_count: 0 },
      },
      {
        projectId: "p-archived",
        name: "Archived project",
        state: "archived",
        draftSummary: { draft_count: 0 },
      },
      {
        projectId: "p-recycled",
        name: "Recycled project",
        state: "recycled",
        draftSummary: { draft_count: 0 },
      },
    ],
    newProjectForm: null,
    query: "",
    stateFilter: "all",
    viewMode: "grid",
    draftsOnly: false,
    actionState: "idle",
    renameId: null,
    renameValue: "",
    onQueryChange: () => {},
    onClearQuery: () => {},
    onStateFilter: () => {},
    onToggleDrafts: () => {},
    onClearFilters: () => {},
    onRenameStart: () => {},
    onRenameValue: () => {},
    onRenameSave: () => {},
    onRenameCancel: () => {},
    onCopy: () => {},
    onViewModeChange: () => {},
    onStateChange: (project, state) => changes.push([project.projectId, state]),
    onOpen: () => {},
  });
  const grid = nodes.find((node) => node.className === "project-grid");
  const card = (id) =>
    grid.children.find((node) =>
      node.children.some(
        (child) =>
          child.tagName === "h3" &&
          child.textContent ===
            (id === "p-active"
              ? "Active project"
              : id === "p-archived"
                ? "Archived project"
                : "Recycled project"),
      ),
    );
  const buttons = (id) =>
    flattenNodes(card(id))
      .filter((node) => node.tagName === "button")
      .map((node) => node.textContent);
  assert.deepEqual(
    buttons("p-active").filter((text) => text.startsWith("projects.")),
    [
      "projects.continue",
      "projects.rename",
      "projects.copy",
      "projects.archive",
      "projects.recycle",
    ],
  );
  assert.deepEqual(
    buttons("p-archived").filter((text) => text.startsWith("projects.")),
    [
      "projects.continue",
      "projects.rename",
      "projects.copy",
      "projects.restore",
      "projects.recycle",
    ],
  );
  assert.deepEqual(
    buttons("p-recycled").filter((text) => text.startsWith("projects.")),
    [
      "projects.continue",
      "projects.rename",
      "projects.copy",
      "projects.restore",
    ],
  );
  assert.ok(
    flattenNodes(card("p-active")).some(
      (node) =>
        node.tagName === "details" && node.className.includes("project-more"),
    ),
  );
  assert.ok(
    flattenNodes(card("p-active")).some(
      (node) =>
        node.className?.includes?.("badge-ok") &&
        node.textContent === "projects.state.active",
    ),
  );
  flattenNodes(card("p-active"))
    .find((node) => node.textContent === "projects.recycle")
    .click();
  flattenNodes(card("p-recycled"))
    .find((node) => node.textContent === "projects.restore")
    .click();
  assert.deepEqual(changes, [
    ["p-active", "recycled"],
    ["p-recycled", "active"],
  ]);
});

test("projects view toggles between card grid and compact list without changing facts", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let nextMode = null;
  const common = {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    locale: "en",
    projects: [
      {
        projectId: "p1",
        name: "One",
        state: "active",
        draftSummary: { draft_count: 0 },
      },
    ],
    newProjectForm: null,
    query: "",
    stateFilter: "all",
    draftsOnly: false,
    actionState: "idle",
    renameId: null,
    renameValue: "",
    onQueryChange: () => {},
    onClearQuery: () => {},
    onStateFilter: () => {},
    onToggleDrafts: () => {},
    onViewModeChange: (mode) => {
      nextMode = mode;
    },
    onClearFilters: () => {},
    onRenameStart: () => {},
    onRenameValue: () => {},
    onRenameSave: () => {},
    onRenameCancel: () => {},
    onCopy: () => {},
    onStateChange: () => {},
    onOpen: () => {},
  };
  const gridNodes = renderProjectsPage({ ...common, viewMode: "grid" });
  const toggle = gridNodes
    .flatMap((node) => flattenNodes(node))
    .find((node) => node.className === "project-view-toggle");
  assert.equal(toggle.getAttribute("role"), "group");
  assert.equal(toggle.getAttribute("aria-label"), "projects.viewModeLabel");
  assert.equal(toggle.children.length, 2);
  assert.equal(toggle.children[0].getAttribute("aria-pressed"), "true");
  assert.equal(toggle.children[1].getAttribute("aria-pressed"), "false");
  toggle.children[1].click();
  assert.equal(nextMode, "list");

  const listNodes = renderProjectsPage({ ...common, viewMode: "list" });
  const list = listNodes.find((node) => node.className === "project-list");
  assert.ok(list);
  assert.equal(
    listNodes.some((node) => node.className === "project-grid"),
    false,
  );
  assert.equal(list.children.length, 1);
  assert.ok(list.children[0].className.includes("project-card-list"));
  assert.equal(
    list.children[0].children.some(
      (node) => node.tagName === "h3" && node.textContent === "One",
    ),
    true,
  );
  const listToggle = listNodes
    .flatMap((node) => flattenNodes(node))
    .find((node) => node.className === "project-view-toggle");
  assert.equal(listToggle.children[1].getAttribute("aria-pressed"), "true");
});

test("delivery view filters real reports and delegates detail rendering", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const detailed = [];
  const nodes = renderDeliveryPage({
    document,
    copy: (key) => key,
    statusMessage: (_document, text) => text,
    pageProject: { name: "Dynamic project" },
    scope: "project",
    filter: "accepted",
    allDeliveries: [],
    allDeliveriesState: "ready",
    deliveries: [
      {
        acceptance_id: "acc-1",
        revision_id: "r1",
        delivery_status: "accepted",
      },
      { acceptance_id: "acc-2", revision_id: "r2", delivery_status: "blocked" },
    ],
    deliveriesState: "ready",
    hasProject: true,
    appendDeliveryDetail: (_row, report) => detailed.push(report.acceptance_id),
    onToggleScope: () => {},
    onFilterChange: () => {},
    onClearFilters: () => {},
  });
  const table = nodes.find((node) => node.className === "delivery-table");
  assert.equal(table.children.length, 1);
  assert.deepEqual(detailed, ["acc-1"]);
  assert.equal(
    table.children[0].children
      .find((node) => node.tagName === "h3")
      .getAttribute("aria-level"),
    "2",
  );
  assert.deepEqual(
    nodes
      .find((node) => node.className === "page-summary")
      .children.map((stat) => stat.children[0].textContent),
    ["2", "1", "0", "1"],
  );
  assert.ok(
    nodes
      .flatMap((node) => flattenNodes(node))
      .some((node) => node.textContent === "delivery.clearFilters"),
  );
});

test("jobs view filters dynamic active states and forwards cancel intent", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const cancelled = [];
  const nodes = renderJobsPage({
    document,
    copy: (key) => key,
    statusMessage: (_document, text) => text,
    markFocusable: () => {},
    locale: "en",
    pageProject: null,
    filter: "active",
    jobs: [
      {
        job_id: "job-1",
        state: "running",
        plan_id: "plan-1",
        kind: "operation",
        progress: { completed_nodes: 1, total_nodes: 2 },
      },
      {
        job_id: "job-2",
        state: "succeeded",
        plan_id: "plan-2",
        kind: "operation",
        progress: { completed_nodes: 2, total_nodes: 2 },
      },
    ],
    jobsState: "ready",
    hasProject: true,
    detailId: null,
    detailState: "idle",
    details: null,
    cancelState: "idle",
    cancelOutcome: null,
    onFilterChange: () => {},
    onClearFilters: () => {},
    onCancelJob: (job) => cancelled.push(job.job_id),
    onToggleDetail: () => {},
  });
  const table = nodes.find((node) => node.className === "delivery-table");
  assert.equal(table.children.length, 1);
  const row = table.children[0];
  assert.ok(row.className.includes("job-row"));
  const rowNodes = flattenNodes(row);
  const jobHeading = rowNodes.find((node) => node.tagName === "h3");
  assert.equal(jobHeading.getAttribute("aria-level"), "2");
  assert.equal(jobHeading.textContent, "jobs.kind.operation");
  assert.ok(
    rowNodes.some(
      (node) =>
        node.className?.includes?.("job-state-badge") &&
        node.textContent === "jobs.state.running",
    ),
  );
  const jobProgress = row.children.find(
    (node) => node.className === "job-progress",
  );
  const jobProgressBar = jobProgress.children.find(
    (node) => node.tagName === "progress",
  );
  assert.equal(jobProgress.children[0].textContent, "jobs.progress");
  assert.equal(jobProgressBar.max, 2);
  assert.equal(jobProgressBar.value, 1);
  assert.equal(jobProgressBar.getAttribute("data-progress"), "determinate");
  assert.equal(
    jobProgressBar.getAttribute("aria-label"),
    "jobs.progressBarLabel",
  );
  assert.equal(jobProgressBar.getAttribute("aria-valuetext"), "jobs.progress");
  assert.ok(rowNodes.some((node) => node.textContent === "jobs.techDetails"));
  assert.ok(rowNodes.some((node) => node.textContent === "jobs.techJob"));
  const live = rowNodes.find((node) =>
    String(node.className ?? "").includes("job-progress-live"),
  );
  assert.ok(live);
  assert.equal(live.getAttribute("role"), "status");
  assert.equal(live.getAttribute("aria-live"), "polite");
  assert.equal(live.getAttribute("aria-atomic"), "true");
  assert.equal(live.textContent, "jobs.state.running · jobs.progress");
  const cancel = rowNodes.find((node) => node.textContent === "jobs.cancel");
  const summary = nodes.find((node) =>
    node.className?.includes?.("jobs-stats"),
  );
  assert.ok(summary.className.includes("page-summary"));
  assert.deepEqual(
    summary.children.map((stat) => stat.children[0].textContent),
    ["1", "1", "0"],
  );
  assert.deepEqual(
    summary.children.map((stat) => stat.children[1].textContent),
    [
      "jobs.summary.active",
      "jobs.summary.succeeded",
      "jobs.summary.failedCancelled",
    ],
  );
  cancel.click();
  assert.deepEqual(cancelled, ["job-1"]);
  assert.ok(
    nodes
      .flatMap((node) => flattenNodes(node))
      .some((node) => node.textContent === "jobs.clearFilters"),
  );
});

test("jobs view keeps indeterminate progress bars value-less", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const nodes = renderJobsPage({
    document,
    copy: (key) => key,
    statusMessage: (_document, text) => text,
    markFocusable: () => {},
    locale: "en",
    pageProject: null,
    filter: "all",
    jobs: [
      {
        job_id: "job-a",
        state: "running",
        plan_id: "plan-a",
        kind: "production",
        progress: { completed_nodes: 1, total_nodes: 3, indeterminate: false },
      },
      {
        job_id: "job-b",
        state: "queued",
        plan_id: "plan-b",
        kind: "production",
        progress: { completed_nodes: 0, total_nodes: 0, indeterminate: true },
      },
    ],
    jobsState: "ready",
    hasProject: true,
    detailId: null,
    detailState: "idle",
    details: null,
    cancelState: "idle",
    cancelOutcome: null,
    onFilterChange: () => {},
    onClearFilters: () => {},
    onCancelJob: () => {},
    onToggleDetail: () => {},
  });
  const rows = nodes.find(
    (node) => node.className === "delivery-table",
  ).children;
  const firstBar = rows[0].children
    .find((node) => node.className === "job-progress")
    .children.find((node) => node.tagName === "progress");
  assert.equal(firstBar.max, 3);
  assert.equal(firstBar.value, 1);
  assert.equal(firstBar.getAttribute("data-progress"), "determinate");
  const secondProgress = rows[1].children.find(
    (node) => node.className === "job-progress",
  );
  const secondBar = secondProgress.children.find(
    (node) => node.tagName === "progress",
  );
  assert.equal(
    secondProgress.children[0].textContent,
    "jobs.progressIndeterminate",
  );
  assert.equal(secondBar.value, undefined);
  assert.equal(secondBar.getAttribute("value"), null);
  assert.equal(secondBar.getAttribute("data-progress"), "indeterminate");
  assert.equal(
    secondBar.getAttribute("aria-valuetext"),
    "jobs.progressIndeterminate",
  );
  const liveNodes = rows.map((row) =>
    flattenNodes(row).find((node) =>
      String(node.className ?? "").includes("job-progress-live"),
    ),
  );
  assert.equal(liveNodes[0].textContent, "jobs.state.running · jobs.progress");
  assert.equal(
    liveNodes[1].textContent,
    "jobs.state.queued · jobs.progressIndeterminate",
  );
});

test("jobs view humanizes titles, localizes failure summaries and keeps raw ids in technical details", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const copy = (key, params = {}) => {
    if (key === "presentation.jobTitle")
      return `${params.project} · ${params.kind}`;
    if (key === "jobs.kind.production") return "生产任务";
    if (key === "jobs.state.failed") return "失败";
    if (key === "jobs.failedSummary") return `失败原因：${params.message}`;
    if (key === "errors.rendererTrackUnsupported")
      return "当前渲染器尚不支持叠加、字幕或未静音的音轨";
    if (key === "jobs.phase") return `阶段：${params.phase}`;
    if (key === "jobs.techJob") return `任务 ID：${params.job}`;
    if (key === "jobs.plan") return `计划 ${params.plan}`;
    if (key === "jobs.rawReason") return `原始信息：${params.reason}`;
    return key;
  };
  const rawReason =
    "the M0 2D scene renderer does not draw overlay/caption/audio tracks";
  const nodes = renderJobsPage({
    document,
    copy,
    statusMessage: (_document, text) => text,
    markFocusable: () => {},
    locale: "zh-CN",
    pageProject: { name: "HBM 与 GPU 协同原理" },
    filter: "all",
    jobs: [
      {
        job_id: "job-failed-123",
        plan_id: "plan-render-456",
        state: "failed",
        kind: "production",
        progress: { completed_nodes: 0, total_nodes: 2, phase: "render" },
        terminal_reason: rawReason,
      },
      {
        job_id: "job-cancel-789",
        plan_id: "plan-cancel-000",
        state: "cancelled",
        kind: "production",
        progress: { completed_nodes: 0, total_nodes: 0, indeterminate: true },
        terminal_reason: null,
      },
    ],
    jobsState: "ready",
    hasProject: true,
    detailId: null,
    detailState: "idle",
    details: null,
    cancelState: "idle",
    cancelOutcome: null,
    onFilterChange: () => {},
    onClearFilters: () => {},
    onCancelJob: () => {},
    onToggleDetail: () => {},
  });
  const rows = nodes.find(
    (node) => node.className === "delivery-table",
  ).children;
  const failedRowNodes = flattenNodes(rows[0]);
  assert.ok(
    failedRowNodes.some(
      (node) =>
        node.tagName === "h3" &&
        node.textContent === "HBM 与 GPU 协同原理 · 生产任务",
    ),
  );
  assert.ok(
    failedRowNodes.some(
      (node) =>
        node.className?.includes?.("job-state-badge") &&
        node.textContent === "失败",
    ),
  );
  assert.ok(
    failedRowNodes.some(
      (node) =>
        node.className === "job-failure-summary" &&
        node.textContent ===
          "失败原因：当前渲染器尚不支持叠加、字幕或未静音的音轨",
    ),
  );
  assert.ok(failedRowNodes.some((node) => node.textContent === "阶段：render"));
  const tech = failedRowNodes.find(
    (node) => node.tagName === "details" && node.className.includes("job-tech"),
  );
  assert.ok(tech);
  const techNodes = flattenNodes(tech);
  assert.ok(
    techNodes.some((node) => node.textContent === "任务 ID：job-failed-123"),
  );
  assert.ok(
    techNodes.some((node) => node.textContent === "计划 plan-render-456"),
  );
  assert.ok(
    techNodes.some((node) => node.textContent === `原始信息：${rawReason}`),
  );
  const cancelRowNodes = flattenNodes(rows[1]);
  assert.equal(
    cancelRowNodes.some((node) => node.className === "job-failure-summary"),
    false,
  );
  assert.equal(
    cancelRowNodes.some((node) => node.textContent === "jobs.cancel"),
    false,
  );
  assert.equal(
    failedRowNodes.some((node) =>
      String(node.className ?? "").includes("job-progress-live"),
    ),
    false,
  );
  assert.equal(
    cancelRowNodes.some((node) =>
      String(node.className ?? "").includes("job-progress-live"),
    ),
    false,
  );
  const summary = nodes.find((node) =>
    node.className?.includes?.("jobs-stats"),
  );
  assert.deepEqual(
    summary.children.map((stat) => stat.children[0].textContent),
    ["0", "0", "2"],
  );
});

test("materials view renders dynamic assets and detects attached purpose", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let toggled = null;
  const nodes = renderMaterialsPage({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    pageProject: { name: "Dynamic project" },
    projects: [],
    hasProject: true,
    query: "",
    availabilityFilter: "all",
    scopeFilter: "all",
    assetLibrary: [
      {
        asset: {
          asset_id: "asset-1",
          content_hash: "hash-1",
          original_name: "clip.png",
          media_type: "image/png",
          byte_len: 128,
        },
        access_scope: { kind: "workspace" },
        available: true,
      },
    ],
    assetsState: "ready",
    projectAssets: [
      {
        reference: {
          asset_id: "asset-1",
          content_hash: "hash-1",
          purpose: "editing",
        },
        available: true,
      },
    ],
    purposes: {},
    detailId: null,
    detailState: "idle",
    detail: null,
    actionState: "idle",
    onQueryChange: () => {},
    onClearSearch: () => {},
    onAvailabilityFilter: () => {},
    onScopeFilter: () => {},
    onClearFilters: () => {},
    onPurposeChange: () => {},
    onToggleReference: (asset, attached, purpose) => {
      toggled = { id: asset.asset_id, attached, purpose };
    },
    onToggleDetail: () => {},
  });
  assert.ok(nodes.some((node) => node.textContent === "materials.resultCount"));
  const card = nodes.find((node) => node.className === "asset-grid")
    .children[0];
  assert.equal(
    card.children.find((node) =>
      String(node.className).includes("asset-visual"),
    ).children[0].textContent,
    "materials.kind.image",
  );
  const action = card.children.find(
    (node) =>
      node.tagName === "button" && node.textContent === "materials.detach",
  );
  assert.ok(action);
  action.click();
  assert.deepEqual(toggled, {
    id: "asset-1",
    attached: true,
    purpose: "editing",
  });
});

test("project menu renders injected versions/deliveries and forwards lifecycle intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const menu = renderProjectMenu({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    revisionText: "rev 7",
    drafts: [],
    namedVersions: [{ label: "v1", revision_id: "r6" }],
    versionLabel: "",
    versionActionState: "idle",
    deliveriesState: "ready",
    deliveries: [{ acceptance_id: "acc-1", delivery_status: "accepted" }],
    backupState: "idle",
    backupJson: "",
    onRestoreVersion: (version) => calls.push(`restore:${version.revision_id}`),
    onVersionLabelChange: () => {},
    onSaveVersion: () => calls.push("save"),
    onCreateBackup: () => calls.push("backup"),
    onBackupJsonChange: () => {},
    onRestoreBackup: () => calls.push("restore-backup"),
    onClose: () => calls.push("close"),
  });
  const buttons = [];
  const visit = (node) => {
    if (node.tagName === "button") buttons.push(node);
    for (const child of node.children ?? []) visit(child);
  };
  visit(menu);
  const menuNodes = flattenNodes(menu);
  assert.equal(
    menuNodes.find((node) => node.tagName === "h3").getAttribute("aria-level"),
    "2",
  );
  assert.equal(
    menuNodes
      .filter((node) => node.tagName === "h4")
      .every((node) => node.getAttribute("aria-level") === "3"),
    true,
  );
  assert.ok(menuNodes.some((node) => node.className === "menu-section"));
  const restore = buttons.find(
    (node) => node.textContent === "menu.restoreCopy",
  );
  const close = buttons.find((node) => node.textContent === "menu.close");
  restore.click();
  close.click();
  assert.deepEqual(calls, ["restore:r6", "close"]);
  assert.ok(
    menuNodes.some((node) => node.textContent === "menu.noVersions") === false,
  );
  const deliveryRow = menuNodes.find(
    (node) => node.className === "menu-delivery-row",
  );
  assert.ok(deliveryRow);
  assert.ok(
    flattenNodes(deliveryRow).some(
      (node) =>
        node.className?.includes?.("badge-ok") &&
        node.textContent === "menu.deliveryStatus.accepted",
    ),
  );
  // The backup JSON editor is folded inside details rather than always expanded.
  const backupDetails = menuNodes.find(
    (node) => node.className === "menu-backup-details",
  );
  assert.ok(backupDetails);
  assert.equal(backupDetails.tagName, "details");
  assert.ok(
    flattenNodes(backupDetails).some(
      (node) => node.getAttribute("aria-label") === "menu.backupLabel",
    ),
  );
});

test("script workspace renders shot cards, add card and delegates selection", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let selectedScene = null;
  let added = 0;
  const storyboard = renderScriptWorkspace({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    scenes: [
      {
        id: "scene-1",
        layers: [{ id: "layer-1" }, { id: "layer-2" }],
        duration: {
          kind: "fixed",
          duration: { ticks: 5, timebase_num: 1, timebase_den: 2 },
        },
      },
    ],
    selectedScene: null,
    canvasSpec: { width: 1920, height: 1080 },
    onSelectScene: (id) => {
      selectedScene = id;
    },
    onAddScene: () => {
      added += 1;
    },
  });
  const head = storyboard.children[0];
  const grid = storyboard.children[1];
  assert.equal(grid.className, "script-grid scene-grid");
  const headNodes = flattenNodes(head);
  assert.equal(
    headNodes.some((node) => node.textContent === "scriptWorkspace.title"),
    true,
  );
  assert.equal(
    headNodes.some(
      (node) =>
        node.className === "stat-pill" &&
        node.textContent === "scriptWorkspace.statShots",
    ),
    true,
  );
  assert.ok(
    headNodes.some(
      (node) => node.className === "stat-pill" && node.textContent === "16:9",
    ),
  );
  const card = grid.children[0];
  assert.equal(card.getAttribute("data-scene-id"), "scene-1");
  assert.equal(card.getAttribute("aria-pressed"), "false");
  const cardNodes = flattenNodes(card);
  assert.equal(
    cardNodes.some((node) => node.className === "scene-shot-thumb"),
    true,
  );
  assert.equal(
    cardNodes.some(
      (node) => node.className === "shot-index" && node.textContent === "01",
    ),
    true,
  );
  assert.equal(
    cardNodes.some(
      (node) =>
        node.className === "shot-approx" &&
        node.textContent === "scriptWorkspace.approx",
    ),
    true,
  );
  assert.equal(
    cardNodes.some(
      (node) =>
        node.className === "scene-shot-title" &&
        node.textContent === "presentation.shotTitle",
    ),
    true,
  );
  assert.equal(
    cardNodes.some(
      (node) =>
        node.className === "scene-shot-meta" &&
        node.textContent === "presentation.sceneSummary",
    ),
    true,
  );
  assert.equal(
    cardNodes.some(
      (node) =>
        node.className === "scene-shot-narration" &&
        node.textContent === "storyboard.noNarration",
    ),
    true,
  );
  assert.equal(
    cardNodes.some((node) =>
      String(node.textContent ?? "").includes("scene-1"),
    ),
    false,
  );
  card.click();
  assert.equal(selectedScene, "scene-1");
  const addCard = grid.children[grid.children.length - 1];
  assert.equal(addCard.className, "scene-add-card");
  addCard.click();
  assert.equal(added, 1);
  let selectedFromTimeline = null;
  let selectedClip = null;
  const timeline = renderTimeline({
    document,
    copy: (key) => key,
    resolvedTimeline: {
      revision_id: "r7",
      total_duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
      primary_scene_track: {
        id: "primary",
        muted: false,
        locked: false,
        placements: [
          {
            scene_id: "scene-1",
            start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
            end: { ticks: 2, timebase_num: 1, timebase_den: 1 },
            duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
            placement_index: 0,
          },
        ],
        gaps: [],
      },
      tracks: [
        {
          id: "audio-1",
          kind: "audio",
          z_order: 0,
          muted: false,
          locked: false,
          clips: [
            {
              item_id: "clip-1",
              source: { kind: "scene", scene_id: "scene-1" },
              start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
              end: { ticks: 2, timebase_num: 1, timebase_den: 1 },
              duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
            },
          ],
        },
      ],
    },
    selection: { kind: "scene", sceneId: "scene-1" },
    onSelectScene: (id) => {
      selectedFromTimeline = id;
    },
    onSelectClip: (trackId, clipId) => {
      selectedClip = [trackId, clipId];
    },
  });
  const timelineNodes = flattenNodes(timeline);
  const rows = timelineNodes.find(
    (node) => node.className === "timeline-rows",
  ).children;
  const visualClips = rows[0].children[1].children.filter((node) =>
    String(node.className ?? "").includes("track-clip"),
  );
  assert.equal(visualClips.length, 1);
  assert.equal(timeline.className, "timeline");
  assert.equal(rows[0].getAttribute("data-track-kind"), "scene");
  assert.equal(rows[0].getAttribute("data-selected"), "true");
  assert.equal(rows[1].getAttribute("data-track-kind"), "audio");
  assert.equal(
    rows[1].children[1].children[0].getAttribute("data-track-kind"),
    "audio",
  );
  assert.ok(timelineNodes.some((node) => node.className === "timeline-ruler"));
  assert.equal(
    timelineNodes.filter((node) =>
      String(node.className ?? "").includes("timeline-tick"),
    ).length,
    5,
  );
  assert.equal(
    timelineNodes
      .filter((node) => String(node.className ?? "").includes("timeline-tick"))
      .at(-1).textContent,
    "2.0s",
  );
  assert.equal(timeline.playbackRefs.playheads.length, 4);
  assert.equal(visualClips[0].getAttribute("aria-pressed"), "true");
  visualClips[0].click();
  assert.equal(selectedFromTimeline, "scene-1");
  rows[1].children[1].children[0].click();
  assert.deepEqual(selectedClip, ["audio-1", "clip-1"]);
  assert.ok(rows.some((row) => row.className === "timeline-row unbound"));
});

test("script workspace shows human shot titles, narration and issue badges without raw ids", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const storyboard = renderScriptWorkspace({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    scenes: [
      {
        id: "scene-1",
        layers: [
          { id: "layer-text", content: { kind: "text", text: "这是真实口播" } },
          {
            id: "layer-image",
            content: { kind: "image", asset: { asset_id: "a1" } },
          },
          { id: "layer-rect", content: { kind: "rect" } },
        ],
        animations: [{ id: "anim-1" }],
        duration: {
          kind: "fixed",
          duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
        },
      },
      {
        id: "scene-2",
        layers: [],
        duration: {
          kind: "fixed",
          duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
        },
      },
    ],
    selectedScene: { id: "scene-1" },
    checks: {
      issues: [
        {
          severity: "warning",
          target: {
            kind: "layer",
            target: { scene_id: "scene-1", layer_id: "layer-text" },
          },
        },
      ],
      draft_issues: [
        {
          severity: "error",
          target: { kind: "scene", target: { scene_id: "scene-1" } },
        },
      ],
    },
    onSelectScene: () => {},
    onAddScene: () => {},
  });
  const grid = storyboard.children[1];
  const firstCard = grid.children[0];
  const firstNodes = flattenNodes(firstCard);
  assert.equal(firstCard.getAttribute("aria-pressed"), "true");
  assert.equal(
    firstNodes.some(
      (node) =>
        node.className === "scene-shot-narration" &&
        node.textContent === "这是真实口播",
    ),
    true,
  );
  assert.equal(
    firstNodes.some(
      (node) =>
        node.className === "scene-issue-badge badge badge-warn" &&
        node.textContent === "storyboard.issueBadge",
    ),
    true,
  );
  assert.equal(
    firstNodes.some((node) =>
      String(node.textContent ?? "").includes("scene-1"),
    ),
    false,
  );
  const secondCard = grid.children[1];
  const secondNodes = flattenNodes(secondCard);
  assert.equal(
    secondNodes.some(
      (node) => node.className === "shot-index" && node.textContent === "02",
    ),
    true,
  );
  assert.equal(
    secondNodes.some(
      (node) =>
        node.className === "scene-shot-narration" &&
        node.textContent === "storyboard.noNarration",
    ),
    true,
  );
  assert.equal(
    flattenNodes(storyboard).some((node) =>
      String(node.textContent ?? "").includes("scene-"),
    ),
    false,
  );
  assert.equal(
    flattenNodes(storyboard).some(
      (node) => node.className === "scene-add-card",
    ),
    true,
  );
});

test("shot inspector edits narration, duration, order and opens animation with real callbacks", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("div");
  const calls = [];
  const scene = {
    id: "scene-1",
    layers: [
      { id: "layer-text", content: { kind: "text", text: "这是真实口播" } },
      { id: "layer-2", content: { kind: "rect" } },
    ],
    duration: {
      kind: "fixed",
      duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
    },
    animations: [{ id: "anim-1" }],
  };
  appendShotInspector(parent, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    scenes: [
      scene,
      {
        id: "scene-2",
        layers: [],
        duration: {
          kind: "fixed",
          duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
        },
      },
    ],
    selectedScene: scene,
    placementMode: "sequential",
    canvasSpec: { width: 1920, height: 1080 },
    textLayers: [scene.layers[0]],
    activeTextLayer: scene.layers[0],
    candidateText: "这是真实口播",
    replacement: "",
    candidateDuration: "5",
    selectedFixedDuration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
    candidatePreview: null,
    candidatePreviewKind: null,
    onTextInput: (value) => calls.push(["text", value]),
    onReplacementInput: (value) => calls.push(["replacement", value]),
    onReplaceSelection: (input) => calls.push(["replace", input]),
    onPreviewText: () => calls.push(["previewText"]),
    onSelectTextLayer: (sceneId, layerId) =>
      calls.push(["selectLayer", sceneId, layerId]),
    onDurationInput: (value) => calls.push(["duration", value]),
    onPreviewDuration: (target) => calls.push(["previewDuration", target.id]),
    onMoveScene: (sceneId, direction) =>
      calls.push(["move", sceneId, direction]),
    onOpenAnimation: (sceneId) => calls.push(["animation", sceneId]),
  });
  const nodes = flattenNodes(parent);
  const textInput = nodes.find(
    (node) =>
      node.tagName === "textarea" &&
      node.getAttribute("aria-label") === "inspector.textLabel",
  );
  assert.equal(textInput.value, "这是真实口播");
  textInput.value = "新口播";
  for (const listener of textInput.listeners)
    if (listener.type === "input") listener.listener();
  assert.deepEqual(calls.at(-1), ["text", "新口播"]);
  const row = nodes.find((node) => node.className === "script-row");
  assert.equal(row.textContent, "这是真实口播");
  assert.equal(row.getAttribute("aria-pressed"), "true");
  assert.equal(row.getAttribute("aria-label"), "storyboard.scriptRow");
  row.click();
  assert.deepEqual(calls.at(-1), ["selectLayer", "scene-1", "layer-text"]);
  const replaceButton = nodes.find(
    (node) => node.textContent === "inspector.replaceSelection",
  );
  replaceButton.click();
  assert.deepEqual(calls.at(-1), ["replace", textInput]);
  const preview = nodes.find(
    (node) => node.textContent === "inspector.previewText",
  );
  assert.equal(preview.className, "primary shot-preview-action");
  preview.click();
  assert.deepEqual(calls.at(-1), ["previewText"]);
  const duration = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "inspector.durationLabel",
  );
  assert.equal(duration.value, "5");
  duration.value = "6";
  for (const listener of duration.listeners)
    if (listener.type === "input") listener.listener();
  assert.deepEqual(calls.at(-1), ["duration", "6"]);
  const durationPreview = nodes.find(
    (node) => node.textContent === "inspector.previewDuration",
  );
  durationPreview.click();
  assert.deepEqual(calls.at(-1), ["previewDuration", "scene-1"]);
  const orderActions = nodes.filter((node) =>
    String(node.className ?? "").includes("scene-order-action"),
  );
  assert.equal(orderActions.length, 2);
  assert.equal(orderActions[0].disabled, true);
  assert.equal(
    orderActions[0].getAttribute("aria-label"),
    "storyboard.moveEarlier",
  );
  assert.equal(orderActions[1].disabled, false);
  orderActions[1].click();
  assert.deepEqual(calls.at(-1), ["move", "scene-1", "later"]);
  const visual = nodes.find((node) =>
    String(node.className ?? "").includes("scene-animation-action"),
  );
  assert.equal(visual.getAttribute("aria-label"), "storyboard.openAnimation");
  visual.click();
  assert.deepEqual(calls.at(-1), ["animation", "scene-1"]);
  assert.equal(
    nodes.some((node) => String(node.textContent ?? "").includes("scene-1")),
    false,
  );
});

test("stage canvas renders real layer properties and forwards layer selection", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let selectedLayer = null;
  const [toolbar, stage] = renderStageCanvas({
    document,
    copy: (key, values = {}) => `${key}:${values.id ?? ""}`,
    view: "storyboard",
    revisionText: "rev 7",
    canvasSpec: { width: 1920, height: 1080 },
    selection: { kind: "object", objectId: "layer-1" },
    selectedScene: {
      id: "scene-1",
      layers: [
        {
          id: "layer-1",
          opacity: 0.5,
          transform: { x: 9, y: 2, scale_x: 1, scale_y: 1, rotation_deg: 0 },
          content: {
            kind: "text",
            text: "Real text",
            font_size: 42,
            color: { r: 255, g: 255, b: 255, a: 255 },
          },
        },
        {
          id: "layer-2",
          opacity: 1,
          transform: {},
          content: {
            kind: "rect",
            width: 480,
            height: 270,
            corner_radius: 12,
            color: { r: 90, g: 120, b: 180, a: 255 },
          },
        },
        {
          id: "layer-image",
          opacity: 1,
          transform: {},
          content: {
            kind: "image",
            asset: { asset_id: "asset-img", content_hash: "c".repeat(64) },
            width: 640,
            height: 360,
          },
        },
      ],
    },
    selectionLabel: { key: "selection.object", id: "layer-1" },
    mediaUrl: (hash) => `http://autov-media.localhost/${hash}`,
    onSelectLayer: (id) => {
      selectedLayer = id;
    },
  });
  assert.equal(toolbar.children[0].textContent, "stage.preview:");
  const viewport = stage.children[0];
  assert.equal(viewport.className, "stage-viewport");
  const canvas = viewport.children[0];
  assert.equal(canvas.className, "canvas");
  assert.equal(
    canvas.getAttribute("style"),
    "aspect-ratio:1920/1080;--u:calc(100cqw / 1920);",
  );
  const previewLayers = canvas.children[canvas.children.length - 1];
  const textLayer = previewLayers.children[0];
  assert.equal(textLayer.textContent, "Real text");
  assert.equal(textLayer.getAttribute("aria-pressed"), "true");
  assert.ok(textLayer.getAttribute("style").includes("opacity:0.5"));
  assert.ok(
    textLayer.getAttribute("style").includes("left:calc(9 * var(--u))"),
  );
  assert.ok(textLayer.getAttribute("style").includes("top:calc(2 * var(--u))"));
  assert.ok(
    textLayer.getAttribute("style").includes("font-size:calc(42 * var(--u))"),
  );
  assert.ok(
    textLayer
      .getAttribute("style")
      .includes("transform:rotate(0deg) scale(1, 1)"),
  );
  previewLayers.children[1].click();
  assert.equal(selectedLayer, "layer-2");
  const imageLayer = previewLayers.children[2];
  assert.equal(imageLayer.children[0].tagName, "img");
  assert.equal(
    imageLayer.children[0].getAttribute("src"),
    `http://autov-media.localhost/${"c".repeat(64)}`,
  );
  assert.equal(
    imageLayer.children[0].getAttribute("alt"),
    "stage.imageLayerAlt:asset-img",
  );
});

test("transport component updates timecode on scrub and forwards playback intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let toggled = false;
  let scrubbed = null;
  const view = renderTransport({
    document,
    copy: (key, values = {}) =>
      `${key}:${values.current ?? ""}/${values.total ?? ""}/${values.width ?? ""}`,
    markFocusable: () => {},
    totalMs: 5000,
    playheadMs: 1000,
    canvasSpec: { width: 1920, height: 1080 },
    isPlaying: false,
    currentSceneIndex: 0,
    sceneCount: 2,
    onTogglePlayback: () => {
      toggled = true;
    },
    onPreviousScene: () => {},
    onNextScene: () => {},
    onScrub: (ms) => {
      scrubbed = ms;
    },
  });
  assert.equal(view.playbackRefs.scrub.max, "5");
  assert.equal(view.playbackRefs.scrub.value, "1");
  view.playbackRefs.scrub.value = "3.5";
  for (const listener of view.playbackRefs.scrub.listeners) {
    if (listener.type === "input") listener.listener();
  }
  assert.equal(scrubbed, 3500);
  assert.equal(view.playbackRefs.timecode.textContent, "00:03.5 / 00:05.0");
  const play = view.transport.children.find(
    (node) => node.tagName === "button" && node.textContent === "▶",
  );
  assert.ok(play);
  play.click();
  assert.equal(toggled, true);
});

test("brief and timeline inspectors render injected Host goal and composition facts", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const brief = renderBriefInspector({
    document,
    copy: (key) => key,
    goal: {
      title: "Goal",
      target_fps: { num: 30, den: 1 },
      target_width: 1920,
      target_height: 1080,
    },
  });
  const briefNodes = brief.flatMap((node) => flattenNodes(node));
  assert.ok(
    briefNodes.some((node) => node.textContent === "briefInspector.hint"),
  );
  assert.ok(
    briefNodes.some((node) => node.textContent === "briefInspector.groupGoal"),
  );
  assert.ok(
    briefNodes.some(
      (node) => node.textContent === "briefInspector.groupPicture",
    ),
  );
  assert.ok(briefNodes.some((node) => node.textContent === "Goal"));
  assert.ok(briefNodes.some((node) => node.textContent === "1920 × 1080"));
  assert.ok(
    briefNodes.some((node) => node.textContent === "briefInspector.fpsValue"),
  );
  assert.ok(
    briefNodes.some(
      (node) => node.textContent === "briefInspector.missingBadge",
    ),
  );
  const emptyBrief = renderBriefInspector({
    document,
    copy: (key) => key,
    goal: null,
  });
  const emptyNodes = emptyBrief.flatMap((node) => flattenNodes(node));
  assert.ok(
    emptyNodes.some(
      (node) => node.textContent === "briefInspector.noGoalTitle",
    ),
  );
  const timeline = renderTimelineInspector({
    document,
    copy: (key) => key,
    selection: { kind: "clip", trackId: "track-1", clipId: "clip-1" },
    composition: {
      primary_scene_track: {
        id: "primary",
        placement: { mode: "sequential", ordered_refs: ["scene-1"] },
      },
      tracks: [
        {
          id: "track-1",
          kind: "audio",
          items: [
            {
              id: "clip-1",
              source: { kind: "asset", asset: { asset_id: "asset-audio" } },
              start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
              duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
            },
          ],
          muted: false,
          locked: true,
        },
      ],
    },
  });
  assert.ok(
    timeline.some((node) => node.textContent === "inspector.primaryTrack"),
  );
  assert.ok(
    timeline.some((node) => node.textContent === "inspector.trackItem"),
  );
  assert.ok(
    timeline.some((node) => node.textContent === "inspector.trackItemDetail"),
  );
  assert.ok(
    timeline.some((node) => node.textContent === "inspector.selectedClip"),
  );
});

test("animation inspector forwards controlled opacity edits and remove intent", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("aside");
  let opacityValue = null;
  let removed = null;
  let animationPreview = null;
  let removedAnimation = null;
  appendAnimationInspector(parent, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    selectedScene: {
      id: "scene-1",
      animations: [
        {
          id: "anim-1",
          target_id: "layer-1",
          property: "opacity",
          keyframes: [
            { time: { ticks: 0, timebase_num: 1, timebase_den: 1 }, value: 0 },
            { time: { ticks: 1, timebase_num: 1, timebase_den: 1 }, value: 1 },
          ],
        },
      ],
    },
    selectedLayer: {
      id: "layer-1",
      opacity: 0.5,
      transform: { x: 1, y: 2, scale_x: 1, scale_y: 1, rotation_deg: 0 },
      content: { kind: "text" },
    },
    candidateOpacity: "0.5",
    candidateTransform: {
      x: "1",
      y: "2",
      scaleX: "1",
      scaleY: "1",
      rotation: "0",
    },
    candidatePreview: { changed_objects: [] },
    candidatePreviewKind: "layer-animation",
    candidateAnimationProperty: "opacity",
    candidateAnimationSeconds: "2",
    candidateAnimationValue: "0.25",
    onOpacityInput: (value) => {
      opacityValue = value;
    },
    onPreviewOpacity: () => {},
    onTransformInput: () => {},
    onPreviewTransform: () => {},
    onPreviewAnimation: (sceneId, layer) => {
      animationPreview = `${sceneId}:${layer.id}`;
    },
    onPreviewRemoveAnimation: (sceneId, animationId) => {
      removedAnimation = `${sceneId}:${animationId}`;
    },
    onRemoveLayer: (sceneId, layerId) => {
      removed = `${sceneId}:${layerId}`;
    },
  });
  const animationNodes = flattenNodes(parent);
  const opacityInput = animationNodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "inspector.opacityLabel",
  );
  opacityInput.value = "0.75";
  for (const listener of opacityInput.listeners)
    if (listener.type === "input") listener.listener();
  assert.equal(opacityValue, "0.75");
  const remove = animationNodes.find(
    (node) =>
      node.tagName === "button" && node.textContent === "inspector.removeLayer",
  );
  remove.click();
  assert.equal(removed, "scene-1:layer-1");
  for (const key of [
    "inspector.animationsTitle",
    "inspector.animationItem",
    "inspector.keyframeItem",
  ]) {
    assert.equal(
      animationNodes.some((node) => node.textContent === key),
      true,
      key,
    );
  }
  assert.equal(
    animationNodes.some(
      (node) => node.textContent === "inspector.animationDiff",
    ),
    true,
  );
  animationNodes
    .find(
      (node) =>
        node.tagName === "button" &&
        node.textContent === "inspector.previewAnimation",
    )
    .click();
  assert.equal(animationPreview, "scene-1:layer-1");
  animationNodes
    .find(
      (node) =>
        node.tagName === "button" &&
        node.textContent === "inspector.removeAnimation",
    )
    .click();
  assert.equal(removedAnimation, "scene-1:anim-1");
});

test("scene duration and text inspectors forward controlled edits and previews", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const durationParent = new Button("aside");
  let durationValue = null;
  let durationPreview = false;
  appendSceneDurationInspector(durationParent, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    selectedScene: { id: "scene-1" },
    selectedFixedDuration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
    candidateDuration: "5",
    candidatePreview: { changed_objects: [] },
    candidatePreviewKind: "scene-duration",
    onDurationInput: (value) => {
      durationValue = value;
    },
    onPreviewDuration: () => {
      durationPreview = true;
    },
  });
  const durationInput = durationParent.children.find(
    (node) => node.tagName === "input",
  );
  durationInput.value = "7.5";
  for (const listener of durationInput.listeners)
    if (listener.type === "input") listener.listener();
  assert.equal(durationValue, "7.5");
  const previewDuration = durationParent.children.find(
    (node) => node.textContent === "inspector.previewDuration",
  );
  previewDuration.click();
  assert.equal(durationPreview, true);
  const textParent = new Button("aside");
  let textValue = null;
  let previewText = false;
  appendTextInspector(textParent, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    selectedTextLayer: {
      id: "layer-1",
      content: { kind: "text", text: "Original" },
    },
    candidateText: "Candidate",
    replacement: "Replacement",
    candidatePreview: { changed_objects: [] },
    candidatePreviewKind: "text",
    onTextInput: (value) => {
      textValue = value;
    },
    onReplacementInput: () => {},
    onReplaceSelection: () => {},
    onPreviewText: () => {
      previewText = true;
    },
  });
  const textInput = textParent.children.find(
    (node) => node.tagName === "textarea",
  );
  textInput.value = "Edited";
  for (const listener of textInput.listeners)
    if (listener.type === "input") listener.listener();
  assert.equal(textValue, "Edited");
  const preview = textParent.children.find(
    (node) => node.textContent === "inspector.previewText",
  );
  preview.click();
  assert.equal(previewText, true);
  assert.ok(
    textParent.children.some((node) => node.className === "diff-panel"),
  );
});

test("preview summary derives before and after values from the current composition", () => {
  const composition = {
    scenes: [
      {
        id: "scene-1",
        duration: {
          kind: "fixed",
          duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
        },
        layers: [
          {
            id: "layer-1",
            opacity: 0.5,
            transform: { x: 0, y: 0, scale_x: 1, scale_y: 1, rotation_deg: 0 },
            content: { kind: "text", text: "旧文本" },
          },
        ],
        animations: [],
      },
    ],
    tracks: [
      {
        id: "audio-track",
        kind: "audio",
        muted: true,
        locked: false,
        items: [
          {
            id: "clip-1",
            start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
            duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
            source_range: {
              start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
              end: { ticks: 2, timebase_num: 1, timebase_den: 1 },
            },
          },
        ],
      },
    ],
    primary_scene_track: {
      placement: { mode: "sequential", ordered_refs: ["scene-1"] },
    },
  };
  const changes = buildPreviewChanges(
    [
      {
        command: "set_layer_text",
        scene_id: "scene-1",
        layer_id: "layer-1",
        text: "新文本",
      },
      {
        command: "set_scene_duration",
        scene_id: "scene-1",
        duration: { ticks: 8, timebase_num: 1, timebase_den: 1 },
      },
      {
        command: "set_layer_transform",
        scene_id: "scene-1",
        layer_id: "layer-1",
        transform: { x: 10, y: 20, scale_x: 2, scale_y: 1, rotation_deg: 45 },
      },
      {
        command: "set_track_flags",
        track_id: "audio-track",
        muted: false,
        locked: true,
      },
      { command: "mystery_command", marker: "x" },
    ],
    composition,
  );
  assert.equal(changes.length, 5);
  assert.equal(changes[0].labelKey, "candidates.command.set_layer_text");
  assert.equal(changes[0].target, "scene-1 / layer-1");
  assert.equal(changes[0].before, "旧文本");
  assert.equal(changes[0].after, "新文本");
  assert.equal(changes[1].before, "5.00s");
  assert.equal(changes[1].after, "8.00s");
  assert.ok(changes[2].before.includes("x 0"));
  assert.ok(changes[2].after.includes("x 10"));
  assert.equal(changes[3].before, "muted true · locked false");
  assert.equal(changes[3].after, "muted false · locked true");
  assert.equal(changes[4].before, "—");
  assert.ok(changes[4].after.includes("mystery_command"));
});

test("candidate panel renders a unified preview card and later action", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("aside");
  const calls = [];
  appendCandidatePanel(parent, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    commandsJson: "[]",
    preview: {
      base_revision_id: "r7",
      targets: [{ kind: "scene", scene_id: "scene-1" }],
      changed_objects: [{ kind: "layer", id: "layer-1" }],
      affected_scene_ids: ["scene-1"],
      warnings: ["warn"],
      missing_requirements: ["need-x"],
    },
    previewCommands: [
      {
        command: "set_layer_text",
        scene_id: "scene-1",
        layer_id: "layer-1",
        text: "新的",
      },
    ],
    composition: {
      scenes: [
        {
          id: "scene-1",
          layers: [{ id: "layer-1", content: { kind: "text", text: "旧" } }],
        },
      ],
    },
    state: "idle",
    onCommandsChange: () => {},
    onPreview: () => {},
    onAdopt: () => calls.push("adopt"),
    onCancel: () => calls.push("cancel"),
    onLater: () => calls.push("later"),
  });
  const nodes = flattenNodes(parent);
  assert.ok(nodes.some((node) => node.className === "candidate-preview-card"));
  assert.ok(
    nodes.some((node) => node.textContent === "candidates.previewTitle"),
  );
  assert.ok(
    nodes.some((node) => node.textContent === "candidates.baseRevision"),
  );
  assert.ok(nodes.some((node) => node.textContent === "candidates.target"));
  assert.ok(nodes.some((node) => node.textContent === "旧"));
  assert.ok(nodes.some((node) => node.textContent === "新的"));
  assert.ok(nodes.some((node) => node.textContent === "warn"));
  assert.ok(nodes.some((node) => node.textContent === "need-x"));
  const actions = nodes.filter((node) => node.tagName === "button");
  actions.find((node) => node.textContent === "candidates.later").click();
  assert.deepEqual(calls, ["later"]);
});

test("state panels expose loading, error and action semantics", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let retried = 0;
  let focusKey = null;
  const error = renderStatePanel({
    document,
    copy: (key) => key,
    markFocusable: (_node, key) => {
      focusKey = key;
    },
    tone: "error",
    titleKey: "materials.loadFailed",
    hintKey: "materials.loadFailedHint",
    actionLabelKey: "status.retry",
    actionFocusKey: "materials.retry",
    onAction: () => {
      retried += 1;
    },
  });
  assert.equal(error.className, "state-panel state-panel-error");
  assert.equal(error.getAttribute("role"), "alert");
  assert.equal(error.getAttribute("data-state-panel"), "error");
  assert.ok(
    flattenNodes(error).some(
      (node) => node.textContent === "materials.loadFailed",
    ),
  );
  assert.ok(
    flattenNodes(error).some(
      (node) => node.textContent === "materials.loadFailedHint",
    ),
  );
  const retry = flattenNodes(error).find((node) => node.tagName === "button");
  assert.equal(retry.textContent, "status.retry");
  assert.equal(focusKey, "materials.retry");
  retry.click();
  assert.equal(retried, 1);

  const loading = renderStatePanel({
    document,
    copy: (key) => key,
    tone: "loading",
    titleKey: "status.loading",
    hintKey: "materials.loadingHint",
    busy: true,
  });
  assert.equal(loading.getAttribute("role"), "status");
  assert.equal(loading.getAttribute("aria-busy"), "true");
  assert.equal(
    flattenNodes(loading).some((node) => node.tagName === "button"),
    false,
  );
});

test("public page failures render retry panels with their injected retry callbacks", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let materialRetries = 0;
  let jobRetries = 0;
  let deliveryRetries = 0;
  const common = {
    document,
    copy: (key) => key,
    statusMessage: (_document, text) => text,
    markFocusable: () => {},
  };
  const materialNodes = renderMaterialsPage({
    ...common,
    pageProject: { name: "P" },
    projects: [],
    hasProject: true,
    query: "",
    availabilityFilter: "all",
    scopeFilter: "all",
    assetLibrary: [],
    assetsState: "failed",
    projectAssets: [],
    purposes: {},
    detailId: null,
    detailState: "idle",
    detail: null,
    mediaUrl: () => null,
    actionState: "idle",
    onQueryChange: () => {},
    onClearSearch: () => {},
    onAvailabilityFilter: () => {},
    onScopeFilter: () => {},
    onClearFilters: () => {},
    onPurposeChange: () => {},
    onToggleReference: () => {},
    onToggleDetail: () => {},
    onRetry: () => {
      materialRetries += 1;
    },
  });
  const materialPanel = materialNodes.find(
    (node) => node.className === "state-panel state-panel-error",
  );
  assert.ok(materialPanel);
  assert.ok(
    flattenNodes(materialPanel).some(
      (node) => node.textContent === "materials.loadFailed",
    ),
  );
  flattenNodes(materialPanel)
    .find((node) => node.tagName === "button")
    .click();
  assert.equal(materialRetries, 1);

  const jobNodes = renderJobsPage({
    ...common,
    locale: "en",
    pageProject: null,
    filter: "all",
    jobs: [],
    jobsState: "failed",
    hasProject: true,
    detailId: null,
    detailState: "idle",
    details: null,
    mediaUrl: () => null,
    cancelState: "idle",
    cancelOutcome: null,
    onFilterChange: () => {},
    onClearFilters: () => {},
    onCancelJob: () => {},
    onToggleDetail: () => {},
    onRetry: () => {
      jobRetries += 1;
    },
  });
  const jobPanel = jobNodes.find(
    (node) => node.className === "state-panel state-panel-error",
  );
  assert.ok(jobPanel);
  assert.ok(
    flattenNodes(jobPanel).some(
      (node) => node.textContent === "jobs.loadFailed",
    ),
  );
  flattenNodes(jobPanel)
    .find((node) => node.tagName === "button")
    .click();
  assert.equal(jobRetries, 1);

  const deliveryNodes = renderDeliveryPage({
    ...common,
    pageProject: { name: "P" },
    scope: "project",
    filter: "all",
    allDeliveries: [],
    allDeliveriesState: "ready",
    deliveries: [],
    deliveriesState: "failed",
    hasProject: true,
    appendDeliveryDetail: () => {},
    onToggleScope: () => {},
    onFilterChange: () => {},
    onClearFilters: () => {},
    onRetry: () => {
      deliveryRetries += 1;
    },
  });
  const deliveryPanel = deliveryNodes.find(
    (node) => node.className === "state-panel state-panel-error",
  );
  assert.ok(deliveryPanel);
  assert.equal(deliveryPanel.getAttribute("role"), "alert");
  assert.ok(
    flattenNodes(deliveryPanel).some(
      (node) => node.textContent === "delivery.loadFailed",
    ),
  );
  flattenNodes(deliveryPanel)
    .find((node) => node.tagName === "button")
    .click();
  assert.equal(deliveryRetries, 1);
});

test("candidate panel renders preview lifecycle and forwards command intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("aside");
  const calls = [];
  appendCandidatePanel(parent, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    commandsJson: "[]",
    preview: {
      changed_objects: [{}, {}],
      affected_scene_ids: ["scene-1"],
      warnings: ["warn"],
    },
    state: "idle",
    onCommandsChange: (value) => calls.push(`edit:${value}`),
    onPreview: () => calls.push("preview"),
    onAdopt: () => calls.push("adopt"),
    onCancel: () => calls.push("cancel"),
  });
  const candidateNodes = flattenNodes(parent);
  assert.equal(
    parent.children.some((node) => node.tagName === "details"),
    true,
  );
  assert.ok(
    candidateNodes.some((node) => node.textContent === "candidates.impact"),
  );
  const input = candidateNodes.find((node) => node.tagName === "textarea");
  input.value = "[]";
  for (const listener of input.listeners)
    if (listener.type === "input") listener.listener();
  assert.deepEqual(calls, ["edit:[]"]);
  const buttons = candidateNodes.filter((node) => node.tagName === "button");
  buttons.find((node) => node.textContent === "candidates.preview").click();
  buttons.find((node) => node.textContent === "candidates.adopt").click();
  buttons.find((node) => node.textContent === "candidates.cancel").click();
  assert.deepEqual(calls.slice(1), ["preview", "adopt", "cancel"]);
});

test("confirmation modal is labelled and forwards cancel and confirm intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const backdrop = renderConfirmDialog({
    document,
    markFocusable: (node, key) => node.setAttribute("data-focus-key", key),
    title: "Remove this scene?",
    message: "Review this change first.",
    confirmLabel: "Continue",
    cancelLabel: "Cancel",
    onConfirm: () => calls.push("confirm"),
    onCancel: () => calls.push("cancel"),
  });
  assert.equal(backdrop.className, "modal-backdrop");
  assert.equal(backdrop.getAttribute("data-modal"), "confirm");
  const dialog = backdrop.children[0];
  assert.equal(dialog.getAttribute("role"), "dialog");
  assert.equal(dialog.getAttribute("aria-modal"), "true");
  assert.equal(dialog.getAttribute("aria-labelledby"), dialog.children[0].id);
  assert.equal(dialog.getAttribute("aria-describedby"), dialog.children[1].id);
  assert.equal(dialog.children[0].textContent, "Remove this scene?");
  const buttons = flattenNodes(dialog).filter(
    (node) => node.tagName === "button",
  );
  const cancel = buttons.find((node) => node.textContent === "Cancel");
  const confirm = buttons.find((node) => node.textContent === "Continue");
  assert.equal(cancel.getAttribute("data-focus-key"), "modal.cancel");
  assert.equal(confirm.getAttribute("data-focus-key"), "modal.confirm");
  cancel.click();
  confirm.click();
  backdrop.click();
  assert.deepEqual(calls, ["cancel", "confirm", "cancel"]);
});

test("checks inspector groups issues into severity cards and forwards locate/revalidate intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("aside");
  const calls = [];
  appendChecksInspector(parent, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    checks: {
      stale: false,
      passed: false,
      rule_set_version: "v096-check-v1",
      input_digest: "abcdef1234567890",
      complete: false,
      scopes: [
        { scope: "composition", coverage: "executed", issue_count: 1 },
        {
          scope: "analysis",
          coverage: "not_applicable",
          reason: "no analysis records in this workspace",
          issue_count: 0,
        },
      ],
      draft_counts: { total: 0 },
      counts: { error: 0, warning: 1, info: 0, blocking: 0, total: 1 },
      issues: [
        {
          issue_id: "issue-1",
          severity: "warning",
          rule_id: "rule-1",
          target: {
            kind: "layer",
            target: { scene_id: "scene-1", layer_id: "layer-1" },
          },
          message: "Message",
          evidence_refs: ["hash-1"],
        },
      ],
      draft_issues: [],
    },
    checkDetail: null,
    composition: {
      scenes: [
        {
          id: "scene-1",
          layers: [
            { id: "layer-1", content: { kind: "text", text: "主标题" } },
          ],
        },
      ],
    },
    onRefresh: () => calls.push("refresh"),
    onLocate: (issue) => calls.push(`locate:${issue.issue_id}`),
    onRevalidate: (issue) => calls.push(`revalidate:${issue.issue_id}`),
  });
  const nodes = flattenNodes(parent);
  const refresh = nodes.find(
    (node) =>
      node.tagName === "button" && node.textContent === "checks.refresh",
  );
  assert.ok(refresh);
  refresh.click();
  assert.equal(
    nodes.filter((node) => node.className?.includes?.("checks-count")).length,
    4,
  );
  const group = nodes.find((node) => node.className === "checks-group");
  assert.ok(group);
  assert.equal(group.getAttribute("data-severity"), "warning");
  const issueCard = nodes.find((node) => node.className === "issue-card");
  assert.ok(issueCard);
  assert.equal(issueCard.getAttribute("data-severity"), "warning");
  const cardNodes = flattenNodes(issueCard);
  assert.ok(
    cardNodes.some(
      (node) =>
        node.className === "issue-rule" && node.textContent === "rule-1",
    ),
  );
  assert.ok(cardNodes.some((node) => node.className === "issue-target"));
  assert.ok(
    cardNodes.some(
      (node) =>
        node.className === "issue-message" && node.textContent === "Message",
    ),
  );
  assert.ok(
    cardNodes.some((node) => node.textContent === "checks.evidenceCount"),
  );
  const tech = nodes.find(
    (node) => node.className === "checks-tech checks-snapshot-tech",
  );
  assert.ok(tech);
  const techNodes = flattenNodes(tech);
  assert.ok(techNodes.some((node) => node.textContent === "checks.meta"));
  assert.ok(
    techNodes.some((node) => node.textContent === "checks.coverageItem"),
  );
  assert.equal(parent.children.includes("checks.incompleteStatus"), true);
  assert.equal(parent.children.includes("checks.blocked"), false);
  const locate = cardNodes.find(
    (node) => node.tagName === "button" && node.textContent === "checks.locate",
  );
  locate.click();
  const revalidate = cardNodes.find(
    (node) =>
      node.tagName === "button" && node.textContent === "checks.recheck",
  );
  revalidate.click();
  assert.deepEqual(calls, ["refresh", "locate:issue-1", "revalidate:issue-1"]);
});

test("checks inspector humanizes targets, localizes rule names and reports clean or blocking states", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const copy = (key, params = {}) => {
    if (key === "checks.rule.source-missing") return "缺少来源证据";
    if (key === "checks.targetSceneLayer")
      return `${params.scene} · ${params.layer}`;
    if (key === "checks.targetLabel") return `目标：${params.target}`;
    if (key === "checks.suggestion") return `建议：${params.text}`;
    if (key === "checks.severity.warning") return "警告";
    return key;
  };
  const parent = new Button("aside");
  appendChecksInspector(parent, {
    document,
    copy,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    checks: {
      stale: false,
      passed: false,
      complete: true,
      counts: { error: 0, warning: 1, info: 0, blocking: 0, total: 1 },
      issues: [
        {
          issue_id: "issue-2",
          severity: "warning",
          rule_id: "source-missing",
          target: {
            kind: "layer",
            target: { scene_id: "scene-1", layer_id: "layer-1" },
          },
          message: "缺少来源",
          suggestion: "补充素材证据",
        },
      ],
      draft_issues: [],
    },
    checkDetail: null,
    composition: {
      scenes: [
        {
          id: "scene-1",
          layers: [
            {
              id: "layer-1",
              content: { kind: "text", text: "GPU 与 HBM 如何协同？" },
            },
          ],
        },
      ],
    },
    onRefresh: () => {},
    onLocate: () => {},
    onRevalidate: () => {},
  });
  const nodes = flattenNodes(parent);
  assert.ok(
    nodes.some(
      (node) =>
        node.className === "issue-rule" && node.textContent === "缺少来源证据",
    ),
  );
  assert.ok(
    nodes.some(
      (node) =>
        node.className === "issue-rule-id" &&
        node.textContent === "source-missing",
    ),
  );
  assert.ok(
    nodes.some(
      (node) =>
        node.className === "issue-target" &&
        node.textContent === "目标：GPU 与 HBM 如何协同？ · GPU 与 HBM 如何…",
    ),
  );
  assert.ok(
    nodes.some(
      (node) =>
        node.className === "issue-suggestion" &&
        node.textContent === "建议：补充素材证据",
    ),
  );

  const blocking = new Button("aside");
  appendChecksInspector(blocking, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    checks: {
      stale: false,
      passed: false,
      complete: true,
      counts: { error: 1, warning: 0, info: 0, blocking: 1, total: 1 },
      issues: [],
      draft_issues: [],
    },
    checkDetail: null,
    onRefresh: () => {},
    onLocate: () => {},
    onRevalidate: () => {},
  });
  assert.equal(blocking.children.includes("checks.blocked"), true);
  const blockingNodes = flattenNodes(blocking);
  assert.ok(
    blockingNodes.some(
      (node) =>
        node.className?.includes?.("checks-count") &&
        node.textContent === "checks.summary.error",
    ),
  );
  assert.ok(
    blockingNodes.some(
      (node) =>
        node.className?.includes?.("checks-count") &&
        node.textContent === "checks.summary.blocking",
    ),
  );

  const clean = new Button("aside");
  appendChecksInspector(clean, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    checks: {
      stale: false,
      passed: true,
      complete: false,
      counts: { error: 0, warning: 0, info: 0, blocking: 0, total: 0 },
      scopes: [{ scope: "analysis", coverage: "not_executed", issue_count: 0 }],
      issues: [],
      draft_issues: [],
    },
    checkDetail: null,
    onRefresh: () => {},
    onLocate: () => {},
    onRevalidate: () => {},
  });
  const cleanNodes = flattenNodes(clean);
  assert.ok(cleanNodes.some((node) => node.className === "checks-empty"));
  assert.ok(
    cleanNodes.some(
      (node) => node.textContent === "checks.emptyHintIncomplete",
    ),
  );
  assert.equal(clean.children.includes("checks.passed"), true);
});

test("delivery detail renders real outputs, losses, warnings, evidence and review record", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const row = new Button("div");
  const report = {
    acceptance_id: "acc-1",
    job_id: "job-1",
    plan_id: "plan-1",
    plan_hash: "abcdef1234567890",
    technical_status: "passed",
    policy_status: "satisfied",
    review_status: "accepted",
    required_outputs: [
      {
        node_id: "n1",
        artifact_kind: "video",
        media_type: "video/mp4",
        satisfied: true,
        artifacts: [{ id: "a1" }, { id: "a2" }],
      },
      {
        node_id: "n2",
        artifact_kind: "subtitle",
        media_type: "text/vtt",
        satisfied: false,
        artifacts: [],
      },
    ],
    losses: ["lost animation"],
    warnings: ["fallback font"],
    evidence_refs: ["0123456789abcdef"],
    review: {
      decision: "accept",
      actor: "alice",
      note: "looks good",
      reviewed_at_ms: 1700000000000,
    },
    updated_at_ms: 1700000000001,
  };
  appendDeliveryDetail(row, report, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    locale: "en",
    openId: "acc-1",
    notes: {},
    reviewState: "idle",
    reviewAcceptanceId: null,
    onToggle: () => {},
    onNoteChange: () => {},
    onReview: () => {},
  });
  const detail = row.children.find(
    (node) => node.className === "delivery-detail",
  );
  assert.ok(detail);
  for (const key of [
    "delivery.outputItem",
    "delivery.lossItem",
    "delivery.warningItem",
    "delivery.evidenceItem",
    "delivery.reviewRecord",
    "delivery.reviewRecordNote",
  ]) {
    assert.ok(
      detail.children.some((node) => node.textContent === key),
      key,
    );
  }
  assert.equal(
    detail.children.filter((node) => node.textContent === "delivery.outputItem")
      .length,
    2,
  );
});

test("export panel and assistant drawer forward Host/manual boundary intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("aside");
  const calls = [];
  appendExportPanel(parent, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    prepared: {
      draft_count: 2,
      head_revision_id: "r7",
      head_revision_number: 7,
      scene_count: 3,
      duration_ms: 12500,
      empty: false,
    },
    bound: null,
    onPrepare: () => calls.push("prepare"),
    onReviewDrafts: () => calls.push("review-drafts"),
    onContinue: () => calls.push("continue"),
  });
  parent.children
    .find((node) => node.textContent === "export.reviewDrafts")
    .click();
  parent.children
    .find((node) => node.textContent === "export.continueAdopted")
    .click();
  assert.deepEqual(calls, ["review-drafts", "continue"]);
  assert.ok(
    parent.children.some((node) => node.textContent === "export.summary"),
  );
  assert.ok(parent.children.includes("export.draftWarning"));
  const boundPanel = new Button("aside");
  appendExportPanel(boundPanel, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    prepared: null,
    bound: { revision_number: 7, ignored_draft_ids: ["d1", "d2"] },
    onPrepare: () => {},
    onReviewDrafts: () => {},
    onContinue: () => {},
  });
  assert.ok(boundPanel.children.includes("export.bound"));
  assert.ok(
    boundPanel.children.some((node) => node.textContent === "export.boundMeta"),
  );
  const drawer = renderAssistantDrawer({
    document,
    copy: (key) => key,
    selectionLabel: { key: "selection.object", id: "layer-1" },
    onManual: () => calls.push("manual"),
    onClose: () => calls.push("close"),
  });
  const drawerNodes = flattenNodes(drawer);
  assert.ok(
    drawerNodes.some((node) => node.textContent === "assistant.unavailable"),
  );
  drawerNodes.find((node) => node.textContent === "assistant.manual").click();
  drawerNodes.find((node) => node.textContent === "assistant.close").click();
  assert.deepEqual(calls.slice(2), ["manual", "close"]);
});

test("left workbench pane forwards draft and scene/layer creation intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("aside");
  const calls = [];
  appendWorkbenchLeftPane(parent, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    project: { draftSummary: { draft_count: 1 } },
    drafts: [{ draft_id: "draft-1", draft_seq: 1 }],
    draftText: "",
    saveState: "idle",
    draftStale: false,
    recoveredNotice: false,
    scenes: [
      {
        id: "scene-1",
        layers: [],
        duration: {
          kind: "fixed",
          duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
        },
      },
    ],
    selection: { kind: "scene", sceneId: "scene-1" },
    newLayerText: "Hello",
    attachedImage: {
      reference: { asset_id: "asset-1", content_hash: "hash-1" },
    },
    onDraftInput: (value) => calls.push(`draft:${value}`),
    onSaveDraft: () => calls.push("save"),
    onDiscardRecovery: () => {},
    onSelectScene: (id) => calls.push(`scene:${id}`),
    onNewLayerText: (value) => calls.push(`text:${value}`),
    onAddScene: () => calls.push("add-scene"),
    onAddTextLayer: (id) => calls.push(`add-text:${id}`),
    onAddRectLayer: (id) => calls.push(`add-rect:${id}`),
    onRemoveScene: (id) => calls.push(`remove-scene:${id}`),
    onAddImageLayer: (id, ref) => calls.push(`add-image:${id}:${ref.asset_id}`),
  });
  const draftInput = flattenNodes(parent).find(
    (node) => node.tagName === "textarea",
  );
  draftInput.value = "Draft";
  for (const listener of draftInput.listeners)
    if (listener.type === "input") listener.listener();
  assert.deepEqual(calls, ["draft:Draft"]);
  flattenNodes(parent)
    .find((node) => node.textContent === "sceneList.addTextLayer")
    .click();
  flattenNodes(parent)
    .find((node) => node.textContent === "sceneList.addImageLayer")
    .click();
  assert.deepEqual(calls.slice(1), [
    "add-text:scene-1",
    "add-image:scene-1:asset-1",
  ]);
});

test("left workbench brief pane formats rational goal fps as a number", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("aside");
  appendWorkbenchLeftPane(parent, {
    document,
    copy: (key, params) =>
      key === "leftPane.briefFormat"
        ? `${params.width} × ${params.height} · ${params.fps} fps`
        : key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    project: {
      draftSummary: { draft_count: 0 },
      goal: {
        title: "Desktop CDP Evidence",
        target_width: 1920,
        target_height: 1080,
        target_fps: { num: 30, den: 1 },
        target_duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
      },
    },
    drafts: [],
    draftText: "",
    saveState: "idle",
    draftStale: false,
    recoveredNotice: false,
    scenes: [],
    selection: { kind: "none" },
    newLayerText: "",
    attachedImage: null,
    view: "brief",
    onDraftInput: () => {},
    onSaveDraft: () => {},
    onDiscardRecovery: () => {},
    onSelectScene: () => {},
    onNewLayerText: () => {},
    onAddScene: () => {},
    onAddTextLayer: () => {},
    onAddRectLayer: () => {},
    onRemoveScene: () => {},
    onAddImageLayer: () => {},
  });
  const texts = flattenNodes(parent).map((node) => node.textContent);
  assert.ok(texts.includes("1920 × 1080 · 30 fps"));
  assert.ok(!texts.some((text) => text.includes("[object Object]")));
});

test("workbench project bar renders project/revision state and forwards navigation intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const { projectbar, revisionText } = renderWorkbenchProjectBar({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    projects: [
      { projectId: "p1", name: "One" },
      { projectId: "p2", name: "Two" },
    ],
    currentProjectId: "p1",
    statusReady: true,
    projectMenuOpen: false,
    revisionNumber: 7,
    saveState: "saving",
    draftText: "",
    view: "storyboard",
    views: ["storyboard", "animation"],
    checks: { stale: true, counts: { total: 2 } },
    onOpenProjects: () => calls.push("projects"),
    onToggleMenu: () => calls.push("menu"),
    onChangeView: (view) => calls.push(`view:${view}`),
    onChecks: () => calls.push("checks"),
    onToggleAssistant: () => calls.push("assistant"),
    aiAvailable: true,
  });
  assert.equal(revisionText, "editor.revision");
  assert.equal(
    projectbar.children.some((node) => node.tagName === "select"),
    false,
  );
  const crumb = projectbar.children.find(
    (node) => node.className === "projectcrumb",
  );
  assert.ok(crumb);
  assert.ok(crumb.children.some((node) => node.textContent === "One ▾"));
  const meta = crumb.children.find(
    (node) => node.className === "projectcrumb-meta",
  );
  assert.equal(
    meta.children.some((node) =>
      String(node.className).split(" ").includes("revision-badge"),
    ),
    true,
  );
  assert.equal(
    meta.children.some((node) =>
      String(node.className).split(" ").includes("save-badge"),
    ),
    true,
  );
  const back = projectbar.children.find(
    (node) =>
      node.tagName === "button" &&
      node.getAttribute("aria-label") === "editor.backToProjects",
  );
  assert.equal(back.children[0].getAttribute("aria-hidden"), "true");
  back.click();
  const nav = projectbar.children.find(
    (node) => node.className === "view-tabs",
  );
  const animation = nav.children.find(
    (node) => node.textContent === "nav.animation",
  );
  animation.click();
  const actions = projectbar.children.find(
    (node) => node.className === "projectbar-actions",
  );
  for (const [label, icon] of [
    ["checks.topButtonStale", "checks"],
    ["candidates.open", "candidates"],
    ["export.label", "export"],
    ["assistant.open", "assistant"],
  ]) {
    const action = actions.children.find((node) => node.textContent === label);
    assert.equal(action.getAttribute("data-icon"), icon);
    assert.equal(action.getAttribute("aria-label"), label);
  }
  actions.children
    .find((node) => node.textContent === "checks.topButtonStale")
    .click();
  actions.children
    .find((node) => node.textContent === "assistant.open")
    .click();
  assert.deepEqual(calls, [
    "projects",
    "view:animation",
    "checks",
    "assistant",
  ]);
  const withoutAssistant = renderWorkbenchProjectBar({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    projects: [{ projectId: "p1", name: "One" }],
    currentProjectId: "p1",
    statusReady: true,
    projectMenuOpen: false,
    revisionNumber: 7,
    saveState: "saving",
    draftText: "",
    view: "storyboard",
    views: ["storyboard"],
    checks: { stale: true, counts: { total: 2 } },
    onToggleAssistant: () => calls.push("assistant"),
  }).projectbar;
  const unavailableActions = withoutAssistant.children.find(
    (node) => node.className === "projectbar-actions",
  );
  assert.equal(
    unavailableActions.children.some(
      (node) => node.textContent === "assistant.open",
    ),
    false,
  );
  for (const label of [
    "checks.topButtonStale",
    "candidates.open",
    "export.label",
  ]) {
    assert.equal(
      unavailableActions.children.some((node) => node.textContent === label),
      true,
    );
  }
});

test("app shell renders locale and rail state and forwards navigation intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const { header, rail } = renderAppShell({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    supportedLocales: ["zh-CN", "en"],
    locale: "zh-CN",
    activePage: "home",
    onLocaleChange: (locale) => calls.push(`locale:${locale}`),
    onNavigate: (key) => calls.push(`page:${key}`),
  });
  const headerNodes = flattenNodes(header);
  const controls = header.children.find(
    (node) => node.className === "header-controls",
  );
  assert.ok(controls);
  const language = headerNodes.find((node) => node.tagName === "select");
  const mark = header.children.find((node) => node.className === "mark");
  assert.ok(language);
  assert.equal(mark.textContent, "映");
  assert.equal(mark.getAttribute("aria-hidden"), "true");
  language.value = "en";
  for (const listener of language.listeners)
    if (listener.type === "change") listener.listener();
  assert.equal(
    rail.children
      .find((node) => node.textContent === "rail.home")
      .getAttribute("aria-current"),
    "page",
  );
  assert.deepEqual(
    rail.children.map((node) => node.getAttribute("data-icon")),
    [
      "home",
      "projects",
      "workbench",
      "materials",
      "jobs",
      "delivery",
      "settings",
    ],
  );
  rail.children.find((node) => node.textContent === "rail.projects").click();
  assert.deepEqual(calls, ["locale:en", "page:projects"]);
});

test("inspector defaults sync on selection change without resetting edited candidate", () => {
  const selectedLayer = {
    id: "layer-2",
    opacity: 0.4,
    transform: { x: 9, y: 2, scale_x: 1, scale_y: 1, rotation_deg: 0 },
    content: { kind: "text", text: "New text" },
  };
  const input = {
    selectedLayer,
    selectedScene: { id: "scene-2" },
    selectedFixedDuration: { ticks: 7, timebase_num: 1, timebase_den: 1 },
    selectedTextLayer: selectedLayer,
    candidateOpacityLayerId: "layer-1",
    candidateOpacity: "1",
    candidateTransformLayerId: "layer-1",
    candidateTransform: {
      x: "0",
      y: "0",
      scaleX: "1",
      scaleY: "1",
      rotation: "0",
    },
    candidateDurationSceneId: "scene-1",
    candidateDuration: "5",
    candidateTextTargetKey: "scene-1:layer-1",
    candidateText: "Old text",
  };
  const synced = syncInspectorDefaults(input);
  assert.equal(synced.candidateOpacity, "0.4");
  assert.equal(synced.candidateOpacityLayerId, "layer-2");
  assert.equal(synced.candidateTransform.x, "9");
  assert.equal(synced.candidateTransformLayerId, "layer-2");
  assert.equal(synced.candidateDuration, "7");
  assert.equal(synced.candidateDurationSceneId, "scene-2");
  assert.equal(synced.candidateText, "New text");
  assert.equal(synced.candidateTextTargetKey, "scene-2:layer-2");
  const edited = syncInspectorDefaults({
    ...input,
    candidateOpacityLayerId: "layer-2",
    candidateOpacity: "0.75",
    candidateTransformLayerId: "layer-2",
    candidateTransform: synced.candidateTransform,
    candidateDurationSceneId: "scene-2",
    candidateDuration: "9",
    candidateTextTargetKey: "scene-2:layer-2",
    candidateText: "Edited",
  });
  assert.equal(edited.candidateOpacity, "0.75");
  assert.equal(edited.candidateDuration, "9");
  assert.equal(edited.candidateText, "Edited");
});

test("settings page shows either disabled or ready local AI message, never both", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const common = {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    supportedLocales: ["zh-CN"],
    locale: "zh-CN",
    workspaceId: "default",
    actorId: "alice",
    storageAvailable: true,
    onLocaleChange: () => {},
  };
  const disabled = renderSettingsPage({
    ...common,
    localAi: {
      enabled: false,
      baseUrl: "",
      model: "",
      configured: false,
      state: "idle",
    },
  });
  const settingsGrid = disabled.find(
    (node) => node.className === "settings-grid",
  );
  assert.ok(settingsGrid);
  assert.equal(settingsGrid.children.length, 5);
  const disabledNodes = flattenNodes(settingsGrid);
  assert.equal(
    disabledNodes.some(
      (node) => node.textContent === "settings.aiNotConnected",
    ),
    true,
  );
  assert.equal(
    disabledNodes.some((node) => node.textContent === "settings.aiReady"),
    false,
  );
  assert.equal(
    disabledNodes.some((node) => node.className === "setting-switch"),
    true,
  );
  assert.equal(
    disabledNodes.some((node) => node.className === "primary"),
    true,
  );
  assert.equal(
    disabledNodes.some(
      (node) => node.textContent === "settings.workspaceSettingsTitle",
    ),
    true,
  );
  const ready = renderSettingsPage({
    ...common,
    localAi: {
      enabled: true,
      baseUrl: "http://127.0.0.1:11434/v1",
      model: "m",
      configured: true,
      state: "saved",
    },
  });
  const readyNodes = flattenNodes(
    ready.find((node) => node.className === "settings-grid"),
  );
  assert.equal(
    readyNodes.some((node) => node.textContent === "settings.aiNotConnected"),
    false,
  );
  assert.equal(
    readyNodes.some((node) => node.textContent === "settings.aiReady"),
    true,
  );
  assert.equal(
    readyNodes.some((node) => node.className === "primary"),
    true,
  );
});

test("left workbench pane offers draft refresh only for sequence conflicts", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const common = {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    project: { draftSummary: { draft_count: 1 } },
    drafts: [],
    draftText: "my copy",
    saveState: "failed",
    saveErrorKey: "drafts.errorConflict",
    draftStale: false,
    recoveredNotice: false,
    scenes: [],
    selection: { kind: "none" },
    newLayerText: "",
    attachedImage: null,
    onDraftInput: () => {},
    onSaveDraft: () => {},
    onRefreshDrafts: () => calls.push("refresh"),
    onDiscardRecovery: () => {},
    onSelectScene: () => {},
    onNewLayerText: () => {},
    onAddScene: () => {},
    onAddTextLayer: () => {},
    onAddRectLayer: () => {},
    onRemoveScene: () => {},
    onAddImageLayer: () => {},
  };
  const conflictPane = new Button("aside");
  appendWorkbenchLeftPane(conflictPane, common);
  assert.equal(
    flattenNodes(conflictPane)
      .find((node) => node.textContent === "sceneList.title")
      .getAttribute("aria-level"),
    "2",
  );
  const refresh = flattenNodes(conflictPane).find(
    (node) =>
      node.tagName === "button" && node.textContent === "drafts.refresh",
  );
  assert.ok(refresh);
  refresh.click();
  assert.deepEqual(calls, ["refresh"]);
  const storagePane = new Button("aside");
  appendWorkbenchLeftPane(storagePane, {
    ...common,
    saveErrorKey: "drafts.errorStorage",
  });
  assert.equal(
    flattenNodes(storagePane).some(
      (node) => node.textContent === "drafts.refresh",
    ),
    false,
  );
});

test("brief workspace renders editable goal fields and forwards input, save and storyboard intents", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const draft = {
    title: "Real goal",
    description: "Real description",
    fps: "30",
    width: "1920",
    height: "1080",
    targetDuration: "60",
    audience: "Learners",
    style: "Technical",
    narrationEnabled: true,
    subtitleEnabled: false,
  };
  const nodes = flattenNodes(
    renderBriefWorkspace({
      document,
      copy: (key) => key,
      markFocusable: () => {},
      goal: { title: "Real goal" },
      draft,
      saveState: "idle",
      onFieldInput: (field, value) => calls.push(`${field}:${value}`),
      onSaveGoal: () => calls.push("save"),
      onOpenStoryboard: () => calls.push("storyboard"),
    }),
  );
  const inputs = nodes.filter(
    (node) => node.tagName === "input" || node.tagName === "textarea",
  );
  for (const key of [
    "briefWorkspace.titleLabel",
    "briefWorkspace.description",
    "briefWorkspace.fpsLabel",
    "briefWorkspace.width",
    "briefWorkspace.height",
    "briefWorkspace.durationLabel",
    "briefWorkspace.audience",
    "briefWorkspace.style",
    "briefWorkspace.narration",
    "briefWorkspace.subtitle",
  ]) {
    assert.ok(
      inputs.some((node) => node.getAttribute("aria-label") === key),
      key,
    );
  }
  assert.equal(
    inputs.find(
      (node) => node.getAttribute("aria-label") === "briefWorkspace.titleLabel",
    ).value,
    "Real goal",
  );
  assert.equal(
    inputs.find(
      (node) =>
        node.getAttribute("aria-label") === "briefWorkspace.description",
    ).value,
    "Real description",
  );
  assert.equal(
    inputs.find(
      (node) => node.getAttribute("aria-label") === "briefWorkspace.width",
    ).value,
    "1920",
  );
  assert.equal(
    inputs.find(
      (node) => node.getAttribute("aria-label") === "briefWorkspace.narration",
    ).checked,
    true,
  );
  const fps = inputs.find(
    (node) => node.getAttribute("aria-label") === "briefWorkspace.fpsLabel",
  );
  fps.value = "24";
  for (const listener of fps.listeners)
    if (listener.type === "input") listener.listener({ target: fps });
  const save = nodes.find(
    (node) =>
      node.tagName === "button" && node.textContent === "briefWorkspace.save",
  );
  save.click();
  const storyboard = nodes.find(
    (node) =>
      node.tagName === "button" &&
      node.textContent === "briefWorkspace.openStoryboard",
  );
  storyboard.click();
  assert.deepEqual(calls, ["fps:24", "save", "storyboard"]);
  assert.equal(
    nodes.some((node) => node.textContent === "briefWorkspace.noGoal"),
    false,
  );
});

test("brief workspace shows save states and keeps optional fields blank until edited", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const draft = {
    title: "Bare goal",
    description: "",
    fps: "",
    width: "",
    height: "",
    targetDuration: "",
    audience: "",
    style: "",
    narrationEnabled: null,
    subtitleEnabled: null,
  };
  const invalidNodes = flattenNodes(
    renderBriefWorkspace({
      document,
      copy: (key) => key,
      draft,
      saveState: "invalid",
      onFieldInput: () => {},
      onSaveGoal: () => {},
    }),
  );
  assert.ok(
    invalidNodes.some((node) => node.textContent === "briefWorkspace.invalid"),
  );
  const savedNodes = flattenNodes(
    renderBriefWorkspace({
      document,
      copy: (key) => key,
      draft,
      saveState: "saved",
      onFieldInput: () => {},
      onSaveGoal: () => {},
    }),
  );
  assert.ok(
    savedNodes.some((node) => node.textContent === "briefWorkspace.saved"),
  );
  const title = invalidNodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "briefWorkspace.titleLabel",
  );
  assert.equal(title.value, "Bare goal");
  assert.equal(
    invalidNodes.find(
      (node) => node.getAttribute("aria-label") === "briefWorkspace.audience",
    ).value,
    "",
  );
  assert.equal(
    invalidNodes.find(
      (node) => node.getAttribute("aria-label") === "briefWorkspace.narration",
    ).checked,
    false,
  );
});
test("timeline scales clips by real seconds and exposes movable playhead refs", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const timeline = renderTimeline({
    document,
    copy: (key) => key,
    resolvedTimeline: {
      revision_id: "r7",
      total_duration: { ticks: 10, timebase_num: 1, timebase_den: 1 },
      primary_scene_track: {
        id: "primary",
        muted: false,
        locked: false,
        placements: [
          {
            scene_id: "a",
            start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
            end: { ticks: 4, timebase_num: 1, timebase_den: 1 },
            duration: { ticks: 4, timebase_num: 1, timebase_den: 1 },
            placement_index: 0,
          },
          {
            scene_id: "b",
            start: { ticks: 4, timebase_num: 1, timebase_den: 1 },
            end: { ticks: 10, timebase_num: 1, timebase_den: 1 },
            duration: { ticks: 6, timebase_num: 1, timebase_den: 1 },
            placement_index: 1,
          },
        ],
        gaps: [],
      },
      tracks: [],
    },
    selection: { kind: "none" },
  });
  const nodes = flattenNodes(timeline);
  const rows = nodes.find(
    (node) => node.className === "timeline-rows",
  ).children;
  const clips = rows[0].children[1].children.filter((node) =>
    String(node.className ?? "").includes("track-clip"),
  );
  assert.equal(clips.length, 2);
  assert.equal(clips[0].getAttribute("style"), "left:0.000%;width:40.000%");
  assert.equal(clips[1].getAttribute("style"), "left:40.000%;width:60.000%");
  const ticks = nodes.filter((node) =>
    String(node.className ?? "").includes("timeline-tick"),
  );
  assert.equal(ticks[0].textContent, "0.0s");
  assert.equal(ticks.at(-1).textContent, "10.0s");
  assert.equal(timeline.playbackRefs.playheadSpanMs, 10000);
  timeline.setPlayhead(5000);
  for (const playhead of timeline.playbackRefs.playheads) {
    assert.ok(playhead.getAttribute("style").startsWith("left:50.000%"));
  }
});

test("assistant drawer exposes pinned state and a pin toggle without a model", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const drawer = renderAssistantDrawer({
    document,
    copy: (key) => key,
    markFocusable: (node, key) => node.setAttribute("data-focus-key", key),
    selectionLabel: { key: "selection.object", id: "layer-1" },
    pinned: true,
    onTogglePin: () => calls.push("pin"),
    onManual: () => {},
    onClose: () => {},
  });
  assert.equal(drawer.className, "assistant-drawer pinned");
  const pinnedNodes = flattenNodes(drawer);
  const pin = pinnedNodes.find(
    (node) => node.textContent === "assistant.unpin",
  );
  assert.ok(pin);
  assert.equal(pin.getAttribute("aria-pressed"), "true");
  assert.equal(pin.getAttribute("data-focus-key"), "assistant.pin");
  pin.click();
  assert.deepEqual(calls, ["pin"]);
  assert.ok(
    pinnedNodes.some((node) => node.textContent === "assistant.unavailable"),
  );
});

test("timeline inspector edits selected clip timing and shows the preview diff", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const nodes = renderTimelineInspector({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    selection: { kind: "clip", trackId: "audio-1", clipId: "clip-1" },
    composition: {
      primary_scene_track: {
        id: "primary",
        placement: { mode: "sequential", ordered_refs: [] },
      },
      tracks: [
        {
          id: "audio-1",
          kind: "audio",
          muted: false,
          locked: false,
          items: [
            {
              id: "clip-1",
              source: { kind: "scene", scene_id: "scene-1" },
              start: { ticks: 1, timebase_num: 1, timebase_den: 1 },
              duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
            },
          ],
        },
      ],
    },
    timing: { start: "1", duration: "2" },
    candidatePreview: { proposal_id: "prop-1" },
    candidatePreviewKind: "track-timing",
    onTimingStartInput: (value) => calls.push(`start:${value}`),
    onTimingDurationInput: (value) => calls.push(`duration:${value}`),
    onPreviewTiming: (trackId, item) =>
      calls.push(`preview:${trackId}:${item.id}`),
  });
  const allNodes = nodes.flatMap((node) => flattenNodes(node));
  const start = allNodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "inspector.clipStartLabel",
  );
  const duration = allNodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "inspector.clipDurationLabel",
  );
  assert.equal(start.value, "1");
  assert.equal(duration.value, "2");
  start.value = "1.5";
  for (const listener of start.listeners)
    if (listener.type === "input") listener.listener({ target: start });
  duration.value = "2.25";
  for (const listener of duration.listeners)
    if (listener.type === "input") listener.listener({ target: duration });
  allNodes
    .find(
      (node) =>
        node.tagName === "button" &&
        node.textContent === "inspector.previewClipTiming",
    )
    .click();
  assert.deepEqual(calls, [
    "start:1.5",
    "duration:2.25",
    "preview:audio-1:clip-1",
  ]);
  assert.ok(
    allNodes.some((node) => node.textContent === "inspector.clipTimingDiff"),
  );
});

test("timeline inspector edits clip source range and shows the trim diff", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const nodes = renderTimelineInspector({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    selection: { kind: "clip", trackId: "audio-1", clipId: "clip-1" },
    composition: {
      primary_scene_track: {
        id: "primary",
        placement: { mode: "sequential", ordered_refs: [] },
      },
      tracks: [
        {
          id: "audio-1",
          kind: "audio",
          muted: false,
          locked: false,
          items: [
            {
              id: "clip-1",
              source: { kind: "scene", scene_id: "scene-1" },
              start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
              duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
            },
          ],
        },
      ],
    },
    timing: { start: "0", duration: "2", sourceStart: "0.5", sourceEnd: "2" },
    candidatePreview: { proposal_id: "prop-1" },
    candidatePreviewKind: "track-source-range",
    onTimingSourceStartInput: (value) => calls.push(`sourceStart:${value}`),
    onTimingSourceEndInput: (value) => calls.push(`sourceEnd:${value}`),
    onPreviewSourceRange: (trackId, item) =>
      calls.push(`preview:${trackId}:${item.id}`),
  });
  const allNodes = nodes.flatMap((node) => flattenNodes(node));
  const sourceStart = allNodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "inspector.clipSourceStartLabel",
  );
  const sourceEnd = allNodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "inspector.clipSourceEndLabel",
  );
  assert.equal(sourceStart.value, "0.5");
  assert.equal(sourceEnd.value, "2");
  sourceStart.value = "0.25";
  for (const listener of sourceStart.listeners)
    if (listener.type === "input") listener.listener({ target: sourceStart });
  sourceEnd.value = "1.75";
  for (const listener of sourceEnd.listeners)
    if (listener.type === "input") listener.listener({ target: sourceEnd });
  allNodes
    .find(
      (node) =>
        node.tagName === "button" &&
        node.textContent === "inspector.previewClipSourceRange",
    )
    .click();
  assert.deepEqual(calls, [
    "sourceStart:0.25",
    "sourceEnd:1.75",
    "preview:audio-1:clip-1",
  ]);
  assert.ok(
    allNodes.some(
      (node) => node.textContent === "inspector.clipSourceRangeDiff",
    ),
  );
});

test("timeline inspector toggles clip track flags and shows the flags diff", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const nodes = renderTimelineInspector({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    selection: { kind: "clip", trackId: "audio-1", clipId: "clip-1" },
    composition: {
      primary_scene_track: {
        id: "primary",
        placement: { mode: "sequential", ordered_refs: [] },
      },
      tracks: [
        {
          id: "audio-1",
          kind: "audio",
          muted: false,
          locked: false,
          items: [
            {
              id: "clip-1",
              source: { kind: "scene", scene_id: "scene-1" },
              start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
              duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
            },
          ],
        },
      ],
    },
    timing: {
      start: "0",
      duration: "2",
      sourceStart: "",
      sourceEnd: "",
      trackMuted: true,
      trackLocked: true,
    },
    candidatePreview: { proposal_id: "prop-1" },
    candidatePreviewKind: "track-flags",
    onTimingTrackMutedInput: (value) => calls.push(`muted:${value}`),
    onTimingTrackLockedInput: (value) => calls.push(`locked:${value}`),
    onPreviewTrackFlags: (trackId) => calls.push(`preview:${trackId}`),
  });
  const allNodes = nodes.flatMap((node) => flattenNodes(node));
  const muted = allNodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "inspector.clipTrackMuted",
  );
  const locked = allNodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "inspector.clipTrackLocked",
  );
  assert.equal(muted.checked, true);
  assert.equal(locked.checked, true);
  muted.checked = false;
  for (const listener of muted.listeners)
    if (listener.type === "change") listener.listener({ target: muted });
  locked.checked = false;
  for (const listener of locked.listeners)
    if (listener.type === "change") listener.listener({ target: locked });
  allNodes
    .find(
      (node) =>
        node.tagName === "button" &&
        node.textContent === "inspector.previewClipTrackFlags",
    )
    .click();
  assert.deepEqual(calls, ["muted:false", "locked:false", "preview:audio-1"]);
  assert.ok(
    allNodes.some(
      (node) => node.textContent === "inspector.clipTrackFlagsDiff",
    ),
  );
});

test("timeline inspector offers add-track for missing kinds and remove-track for real tracks", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const nodes = renderTimelineInspector({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    selection: { kind: "none" },
    composition: {
      primary_scene_track: {
        id: "primary",
        placement: { mode: "sequential", ordered_refs: [] },
      },
      tracks: [
        {
          id: "audio-1",
          kind: "audio",
          muted: false,
          locked: false,
          items: [],
        },
      ],
    },
    onAddTrack: (kind) => calls.push(`add:${kind}`),
    onRemoveTrack: (trackId) => calls.push(`remove:${trackId}`),
  });
  const allNodes = nodes.flatMap((node) => flattenNodes(node));
  const addCaption = allNodes.find(
    (node) =>
      node.tagName === "button" &&
      node.textContent === "inspector.addTrack.caption",
  );
  assert.ok(addCaption);
  assert.equal(
    allNodes.some(
      (node) =>
        node.tagName === "button" &&
        node.textContent === "inspector.addTrack.audio",
    ),
    false,
  );
  addCaption.click();
  const remove = allNodes.find(
    (node) =>
      node.tagName === "button" && node.textContent === "inspector.removeTrack",
  );
  assert.ok(remove);
  remove.click();
  assert.deepEqual(calls, ["add:caption", "remove:audio-1"]);
});

test("timeline inspector offers real asset binding only for tracks that exist", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const asset = {
    asset_id: "asset-audio",
    content_hash: "hash-audio",
    original_name: "narration.wav",
    media_type: "audio/wav",
  };
  const nodes = renderTimelineInspector({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    selection: { kind: "none" },
    composition: {
      primary_scene_track: {
        id: "primary",
        placement: { mode: "sequential", ordered_refs: [] },
      },
      tracks: [
        {
          id: "audio-1",
          kind: "audio",
          muted: false,
          locked: false,
          items: [],
        },
        {
          id: "caption-1",
          kind: "caption",
          muted: false,
          locked: false,
          items: [],
        },
      ],
    },
    bindableAssets: { audio: [{ asset }], caption: [] },
    onBindAsset: (trackId, selected) =>
      calls.push(`bind:${trackId}:${selected.asset_id}`),
  });
  const allNodes = nodes.flatMap((node) => flattenNodes(node));
  const bind = allNodes.find(
    (node) =>
      node.tagName === "button" &&
      node.textContent === "inspector.bindAsset.use",
  );
  assert.ok(bind);
  bind.click();
  assert.deepEqual(calls, ["bind:audio-1:asset-audio"]);
  assert.ok(
    allNodes.some((node) => node.textContent === "inspector.bindAsset.empty"),
  );
});

test("timeline inspector forwards removing the selected clip with a preview intent", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const nodes = renderTimelineInspector({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    selection: { kind: "clip", trackId: "audio-1", clipId: "clip-1" },
    composition: {
      primary_scene_track: {
        id: "primary",
        placement: { mode: "sequential", ordered_refs: [] },
      },
      tracks: [
        {
          id: "audio-1",
          kind: "audio",
          muted: false,
          locked: false,
          items: [
            {
              id: "clip-1",
              source: { kind: "scene", scene_id: "scene-1" },
              start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
              duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
            },
          ],
        },
      ],
    },
    timing: {
      start: "0",
      duration: "2",
      sourceStart: "",
      sourceEnd: "",
      trackMuted: false,
      trackLocked: false,
    },
    onRemoveTrackItem: (trackId, itemId) =>
      calls.push(`remove-item:${trackId}:${itemId}`),
  });
  const allNodes = nodes.flatMap((node) => flattenNodes(node));
  const remove = allNodes.find(
    (node) =>
      node.tagName === "button" &&
      node.textContent === "inspector.removeTrackItem",
  );
  assert.ok(remove);
  remove.click();
  assert.deepEqual(calls, ["remove-item:audio-1:clip-1"]);
});

test("timeline pointer drag forms a draft clip start and renders it at the draft position", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const rt = (ticks) => ({ ticks, timebase_num: 1, timebase_den: 1 });
  const resolvedTimeline = {
    revision_id: "r7",
    total_duration: rt(5),
    primary_scene_track: {
      id: "primary",
      muted: false,
      locked: false,
      gaps: [],
      placements: [
        {
          scene_id: "scene-1",
          start: rt(0),
          end: rt(5),
          duration: rt(5),
          placement_index: 0,
        },
      ],
    },
    tracks: [
      {
        id: "audio-1",
        kind: "audio",
        z_order: 0,
        muted: false,
        locked: false,
        clips: [
          {
            item_id: "clip-1",
            source: { kind: "scene", scene_id: "scene-1" },
            start: rt(0),
            end: rt(2),
            duration: rt(2),
          },
        ],
      },
    ],
  };
  let move = null;
  const timeline = renderTimeline({
    document,
    copy: (key) => key,
    resolvedTimeline,
    totalMs: 5000,
    selection: { kind: "clip", trackId: "audio-1", clipId: "clip-1" },
    onMoveClip: (trackId, clipId, startSeconds) => {
      move = [trackId, clipId, startSeconds];
    },
  });
  const allNodes = flattenNodes(timeline);
  const rows = allNodes.find(
    (node) => node.className === "timeline-rows",
  ).children;
  const audioRow = rows.find(
    (row) => row.children[0].textContent === "timeline.trackKind.audio",
  );
  const clip = audioRow.children[1].children[0];
  clip.parent = { getBoundingClientRect: () => ({ width: 400 }) };
  const fire = (type, event = {}) => {
    for (const entry of clip.listeners)
      if (entry.type === type) entry.listener({ target: clip, ...event });
  };
  fire("pointerdown", { button: 0, pointerId: 1, clientX: 100 });
  fire("pointermove", { pointerId: 1, clientX: 220 });
  assert.equal(move, null);
  assert.equal(clip.getAttribute("style").includes("left:30.000%"), true);
  fire("pointerup", { pointerId: 1, clientX: 220 });
  assert.deepEqual(move, ["audio-1", "clip-1", 1.5]);

  const draftTimeline = renderTimeline({
    document,
    copy: (key) => key,
    resolvedTimeline,
    totalMs: 5000,
    selection: { kind: "clip", trackId: "audio-1", clipId: "clip-1" },
    draftClip: { trackId: "audio-1", clipId: "clip-1", startSeconds: 1.5 },
  });
  const draftRows = flattenNodes(draftTimeline).find(
    (node) => node.className === "timeline-rows",
  ).children;
  const draftClip = draftRows.find(
    (row) => row.children[0].textContent === "timeline.trackKind.audio",
  ).children[1].children[0];
  assert.equal(draftClip.getAttribute("style").includes("left:30.000%"), true);
});

test("timeline clip arrow keys nudge the draft start and expose a stable focus key", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const rt = (ticks) => ({ ticks, timebase_num: 1, timebase_den: 1 });
  const resolvedTimeline = {
    revision_id: "r7",
    total_duration: rt(5),
    primary_scene_track: {
      id: "primary",
      muted: false,
      locked: false,
      gaps: [],
      placements: [
        {
          scene_id: "scene-1",
          start: rt(0),
          end: rt(5),
          duration: rt(5),
          placement_index: 0,
        },
      ],
    },
    tracks: [
      {
        id: "audio-1",
        kind: "audio",
        z_order: 0,
        muted: false,
        locked: false,
        clips: [
          {
            item_id: "clip-1",
            source: { kind: "scene", scene_id: "scene-1" },
            start: rt(0),
            end: rt(2),
            duration: rt(2),
          },
        ],
      },
    ],
  };
  const moves = [];
  const timeline = renderTimeline({
    document,
    copy: (key) => key,
    markFocusable: (node, key) => node.setAttribute("data-focus-key", key),
    resolvedTimeline,
    totalMs: 5000,
    onMoveClip: (...args) => moves.push(args),
  });
  const rows = flattenNodes(timeline).find(
    (node) => node.className === "timeline-rows",
  ).children;
  const clip = rows.find(
    (row) => row.children[0].textContent === "timeline.trackKind.audio",
  ).children[1].children[0];
  assert.equal(
    clip.getAttribute("data-focus-key"),
    "timeline.clip.audio-1.clip-1",
  );
  assert.equal(clip.getAttribute("aria-keyshortcuts"), "ArrowLeft ArrowRight");
  const fire = (event) => {
    for (const entry of clip.listeners)
      if (entry.type === "keydown")
        entry.listener({ target: clip, preventDefault() {}, ...event });
  };
  fire({ key: "ArrowRight" });
  assert.deepEqual(moves.at(-1), ["audio-1", "clip-1", 0.1]);
  fire({ key: "ArrowRight", shiftKey: true });
  assert.deepEqual(moves.at(-1), ["audio-1", "clip-1", 0.5]);
  fire({ key: "ArrowLeft" });
  assert.equal(moves.length, 2);
  fire({ key: "Enter" });
  assert.equal(moves.length, 2);
});

test("workbench project bar exposes undo and redo affordances with disabled state and callbacks", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const { projectbar } = renderWorkbenchProjectBar({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    projects: [{ projectId: "p1", name: "One" }],
    currentProjectId: "p1",
    statusReady: true,
    projectMenuOpen: false,
    revisionNumber: 2,
    saveState: "saved",
    draftText: "",
    view: "timeline",
    views: ["timeline"],
    checks: { counts: { total: 0 } },
    leftPaneOpen: true,
    canUndo: true,
    canRedo: false,
    onUndo: () => calls.push("undo"),
    onRedo: () => calls.push("redo"),
    onOpenProjects: () => {},
    onToggleMenu: () => {},
    onChangeView: () => {},
    onChecks: () => {},
    onToggleLeftPane: () => {},
    onExport: () => {},
    onCandidate: () => {},
    onToggleAssistant: () => {},
  });
  const actions = projectbar.children.find(
    (node) => node.className === "projectbar-actions",
  );
  const undo = actions.children.find(
    (node) => node.getAttribute("aria-label") === "history.undo",
  );
  const redo = actions.children.find(
    (node) => node.getAttribute("aria-label") === "history.redo",
  );
  assert.ok(undo);
  assert.ok(redo);
  assert.equal(undo.disabled, false);
  assert.equal(redo.disabled, true);
  assert.equal(undo.children[0].getAttribute("aria-hidden"), "true");
  assert.equal(redo.children[0].getAttribute("aria-hidden"), "true");
  assert.equal(undo.title, "history.undo");
  assert.equal(redo.title, "history.redoUnavailable");
  undo.click();
  assert.deepEqual(calls, ["undo"]);
});

test("inspector defaults re-read the same selected objects when a new revision loads", () => {
  const selectedLayer = {
    id: "layer-2",
    opacity: 0.4,
    transform: { x: 9, y: 2, scale_x: 1, scale_y: 1, rotation_deg: 0 },
    content: { kind: "text", text: "New text" },
  };
  const input = {
    selectedLayer,
    selectedScene: { id: "scene-2" },
    selectedFixedDuration: { ticks: 7, timebase_num: 1, timebase_den: 1 },
    selectedTextLayer: selectedLayer,
    candidateOpacityLayerId: "layer-2",
    candidateOpacity: "0.75",
    candidateTransformLayerId: "layer-2",
    candidateTransform: {
      x: "1",
      y: "2",
      scaleX: "1.5",
      scaleY: "1.5",
      rotation: "30",
    },
    candidateDurationSceneId: "scene-2",
    candidateDuration: "9",
    candidateTextTargetKey: "scene-2:layer-2",
    candidateText: "Edited",
  };
  const same = syncInspectorDefaults(input);
  assert.equal(same.candidateOpacity, "0.75");
  assert.equal(same.candidateDuration, "9");
  assert.equal(same.candidateText, "Edited");
  const afterUndo = syncInspectorDefaults({ ...input, revisionChanged: true });
  assert.equal(afterUndo.candidateOpacity, "0.4");
  assert.equal(afterUndo.candidateTransform.x, "9");
  assert.equal(afterUndo.candidateDuration, "7");
  assert.equal(afterUndo.candidateText, "New text");
});

test("export panel warns that non-primary tracks are unsupported by the current 2D renderer", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("aside");
  let warning = null;
  appendExportPanel(parent, {
    document,
    copy: (key, values = {}) => `${key}:${values.count ?? ""}`,
    markFocusable: () => {},
    statusMessage: (_document, text) => {
      warning = text;
      return text;
    },
    prepared: null,
    bound: null,
    trackCount: 2,
    onPrepare: () => {},
    onReviewDrafts: () => {},
    onContinue: () => {},
  });
  assert.equal(warning, "export.trackRendererUnsupported:2");
  assert.ok(parent.children.includes(warning));
  const clean = new Button("aside");
  let cleanWarning = null;
  appendExportPanel(clean, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => {
      cleanWarning = text;
      return text;
    },
    prepared: null,
    bound: null,
    trackCount: 0,
    onPrepare: () => {},
    onReviewDrafts: () => {},
    onContinue: () => {},
  });
  assert.equal(cleanWarning, null);
});

test("unsupported render track count ignores muted audio and empty tracks", () => {
  assert.equal(
    countUnsupportedRenderTracks([
      { kind: "audio", muted: true, items: [{}] },
      { kind: "audio", muted: false, items: [{}] },
      { kind: "caption", muted: true, items: [{}] },
      { kind: "overlay", muted: false, items: [] },
    ]),
    2,
  );
});

test("left pane exposes structure and draft tabs, a real scene/layer tree and a collapse control", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("aside");
  const calls = [];
  appendWorkbenchLeftPane(parent, {
    document,
    copy: (key, params = {}) => `${key}:${params.id ?? params.count ?? ""}`,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    project: { draftSummary: { draft_count: 0 } },
    drafts: [],
    draftText: "",
    saveState: "idle",
    draftStale: false,
    recoveredNotice: false,
    scenes: [
      {
        id: "scene-1",
        layers: [{ id: "layer-1", content: { kind: "text", text: "Hello" } }],
        duration: {
          kind: "fixed",
          duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
        },
      },
      {
        id: "scene-2",
        layers: [],
        duration: {
          kind: "fixed",
          duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
        },
      },
    ],
    selection: { kind: "object", sceneId: "scene-1", objectId: "layer-1" },
    newLayerText: "",
    leftTab: "structure",
    onChangeLeftTab: (tab) => calls.push(`tab:${tab}`),
    onCollapseLeftPane: () => calls.push("collapse"),
    onSelectLayer: (sceneId, layerId) =>
      calls.push(`layer:${sceneId}:${layerId}`),
    onSelectScene: (id) => calls.push(`scene:${id}`),
    onDraftInput: () => {},
    onSaveDraft: () => {},
    onDiscardRecovery: () => {},
    onNewLayerText: () => {},
    onAddScene: () => {},
    onAddTextLayer: () => {},
    onAddRectLayer: () => {},
    onRemoveScene: () => {},
    onAddImageLayer: () => {},
  });
  const nodes = flattenNodes(parent);
  const structureTab = nodes.find(
    (node) => node.textContent === "leftPane.structure:",
  );
  const draftTab = nodes.find(
    (node) => node.textContent === "leftPane.drafts:",
  );
  assert.equal(structureTab.getAttribute("aria-selected"), "true");
  assert.equal(draftTab.getAttribute("aria-selected"), "false");
  const draftPanel = nodes.find((node) =>
    String(node.className).includes("draft-panel"),
  );
  assert.equal(draftPanel.getAttribute("aria-hidden"), "true");
  const layer = nodes.find((node) =>
    String(node.className).includes("layer-tree-row"),
  );
  assert.ok(layer);
  assert.equal(layer.getAttribute("aria-pressed"), "true");
  assert.equal(layer.getAttribute("aria-label"), "leftPane.layerRow:layer-1");
  layer.click();
  assert.equal(
    nodes
      .find((node) => node.getAttribute("data-icon") === "panel")
      .getAttribute("aria-expanded"),
    "true",
  );
  nodes.find((node) => node.getAttribute("data-icon") === "panel").click();
  draftTab.click();
  assert.deepEqual(calls, ["layer:scene-1:layer-1", "collapse", "tab:drafts"]);
});

test("left pane follows the active view with contextual primary content", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const copy = (key, params = {}) =>
    `${key}${params.count !== undefined ? `:${params.count}` : ""}${params.id ? `:${params.id}` : ""}`;
  const base = {
    document,
    copy,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    project: { draftSummary: { draft_count: 0 }, goal: null },
    drafts: [],
    draftText: "",
    saveState: "idle",
    draftStale: false,
    recoveredNotice: false,
    scenes: [],
    selection: { kind: "none" },
    newLayerText: "",
    attachedImage: null,
    tracks: [],
    assets: [],
    onDraftInput: () => {},
    onSaveDraft: () => {},
    onDiscardRecovery: () => {},
    onSelectScene: () => {},
    onNewLayerText: () => {},
    onAddScene: () => {},
    onAddTextLayer: () => {},
    onAddRectLayer: () => {},
    onRemoveScene: () => {},
    onAddImageLayer: () => {},
  };

  const briefParent = new Button("aside");
  appendWorkbenchLeftPane(briefParent, {
    ...base,
    view: "brief",
    project: {
      draftSummary: { draft_count: 0 },
      goal: {
        title: "Launch video",
        description: "A short promo",
        target_width: 1920,
        target_height: 1080,
        target_fps: 30,
        target_duration: { ticks: 1, timebase_num: 1, timebase_den: 1 },
      },
    },
    assets: [{ available: true, reference: { asset_id: "asset-a" } }],
  });
  const briefNodes = flattenNodes(briefParent);
  assert.ok(
    briefNodes.some((node) => node.textContent === "leftPane.tabBrief"),
  );
  assert.ok(
    briefNodes.some((node) => node.textContent === "leftPane.briefTitle"),
  );
  assert.ok(briefNodes.some((node) => node.textContent === "Launch video"));
  assert.ok(briefNodes.some((node) => node.textContent === "A short promo"));
  assert.ok(
    briefNodes.some(
      (node) => node.textContent === "leftPane.briefMaterialCount:1",
    ),
  );
  assert.ok(
    briefNodes.some(
      (node) => node.textContent === "leftPane.briefMaterialFallback",
    ),
  );
  assert.equal(
    briefNodes.some((node) => node.textContent.includes("asset-a")),
    false,
  );
  assert.equal(
    briefNodes.some((node) => node.textContent === "sceneList.add"),
    false,
  );

  const timelineParent = new Button("aside");
  appendWorkbenchLeftPane(timelineParent, {
    ...base,
    view: "timeline",
    scenes: [
      { id: "scene-1", layers: [] },
      { id: "scene-2", layers: [] },
    ],
    tracks: [
      { id: "audio-track", kind: "audio", items: [{}, {}, {}] },
      { id: "caption-track", kind: "caption", items: [] },
    ],
  });
  const timelineNodes = flattenNodes(timelineParent);
  assert.ok(
    timelineNodes.some((node) => node.textContent === "leftPane.timelineTitle"),
  );
  assert.ok(
    timelineNodes.some(
      (node) => node.textContent === "leftPane.timelinePrimary:2",
    ),
  );
  assert.equal(
    timelineNodes.filter((node) => node.className === "left-context-track")
      .length,
    2,
  );
  assert.equal(
    timelineNodes.some((node) => node.textContent === "sceneList.add"),
    false,
  );

  const storyboardParent = new Button("aside");
  appendWorkbenchLeftPane(storyboardParent, {
    ...base,
    view: "storyboard",
    scenes: [{ id: "scene-1", layers: [] }],
  });
  const storyboardNodes = flattenNodes(storyboardParent);
  assert.ok(
    storyboardNodes.some((node) => node.textContent === "leftPane.tabShots"),
  );
  assert.ok(
    storyboardNodes.some((node) => node.textContent === "leftPane.shotsTitle"),
  );

  const animationParent = new Button("aside");
  appendWorkbenchLeftPane(animationParent, {
    ...base,
    view: "animation",
    scenes: [
      { id: "scene-1", layers: [{ id: "layer-1", content: { kind: "text" } }] },
    ],
  });
  const animationNodes = flattenNodes(animationParent);
  assert.ok(
    animationNodes.some(
      (node) => node.textContent === "leftPane.animationSummary",
    ),
  );
  assert.ok(
    animationNodes.some((node) => node.textContent === "sceneList.add"),
  );
});

test("stage canvas reports loading, failed and unsupported-track preview states truthfully", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const base = (overrides = {}) =>
    renderStageCanvas({
      document,
      copy: (key, values = {}) => `${key}:${values.count ?? ""}`,
      view: "animation",
      revisionText: "rev 7",
      canvasSpec: { width: 1920, height: 1080 },
      selection: { kind: "none" },
      selectedScene: { id: "scene-1", layers: [] },
      selectionLabel: { key: "selection.none", id: "" },
      mediaUrl: null,
      onSelectLayer: () => {},
      ...overrides,
    });
  const [loadingToolbar, loadingStage] = base({ revisionState: "loading" });
  assert.ok(
    flattenNodes(loadingToolbar).some(
      (node) =>
        node.getAttribute("data-status") === "stage.previewStatus.loading",
    ),
  );
  assert.ok(
    loadingStage.children.some(
      (node) => node.className === "stage-overlay show",
    ),
  );
  assert.ok(
    flattenNodes(loadingStage)
      .map((node) => node.textContent)
      .join("\n")
      .includes("stage.overlay.loadingTitle"),
  );
  assert.equal(loadingStage.children[0].className, "stage-viewport");
  const [failedToolbar, failedStage] = base({ revisionState: "failed" });
  assert.ok(
    flattenNodes(failedToolbar).some(
      (node) =>
        node.getAttribute("data-status") === "stage.previewStatus.failed",
    ),
  );
  assert.ok(
    flattenNodes(failedStage)
      .map((node) => node.textContent)
      .join("\n")
      .includes("stage.overlay.failedTitle"),
  );
  const [limitedToolbar, limitedStage] = base({
    revisionState: "ready",
    unsupportedTrackCount: 2,
  });
  assert.ok(
    flattenNodes(limitedToolbar).some(
      (node) =>
        node.getAttribute("data-status") ===
        "stage.previewStatus.unsupportedTracks",
    ),
  );
  assert.ok(
    limitedStage.children.some((node) => node.className === "stage-warning"),
  );
  assert.equal(
    limitedStage.children.some(
      (node) => node.className === "stage-overlay show",
    ),
    false,
  );
  assert.equal(limitedStage.children[0].className, "stage-viewport");
  const [readyToolbar, readyStage] = base({ revisionState: "ready" });
  assert.ok(
    flattenNodes(readyToolbar).some(
      (node) =>
        node.getAttribute("data-status") === "stage.previewStatus.approx",
    ),
  );
  assert.equal(
    readyStage.children.some((node) => node.className === "stage-warning"),
    false,
  );
});

test("storyboard shot cards derive 16:9 previews from real scene layer values", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const board = renderScriptWorkspace({
    document,
    copy: (key, values = {}) => `${key}:${values.id ?? ""}`,
    markFocusable: () => {},
    scenes: [
      {
        id: "scene-1",
        duration: {
          kind: "fixed",
          duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
        },
        layers: [
          {
            id: "layer-text",
            opacity: 1,
            transform: { x: 0, y: 0 },
            content: {
              kind: "text",
              text: "真实口播",
              font_size: 32,
              color: { r: 255, g: 255, b: 255, a: 255 },
            },
          },
          {
            id: "layer-rect",
            opacity: 0.5,
            transform: { x: 0, y: 0 },
            content: {
              kind: "rect",
              width: 480,
              height: 270,
              color: { r: 90, g: 120, b: 180, a: 255 },
            },
          },
          {
            id: "layer-image",
            opacity: 1,
            transform: { x: 0, y: 0 },
            content: { kind: "image", asset: { asset_id: "a1" } },
          },
        ],
      },
      {
        id: "scene-2",
        duration: {
          kind: "fixed",
          duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
        },
        layers: [],
      },
    ],
    selectedScene: null,
    canvasSpec: { width: 1920, height: 1080 },
    checks: null,
    onSelectScene: () => {},
    onSelectTextLayer: () => {},
    onOpenAnimation: () => {},
    onMoveScene: () => {},
  });
  const nodes = flattenNodes(board);
  const thumb = nodes.find((node) => node.className === "scene-shot-thumb");
  assert.ok(thumb);
  assert.equal(thumb.getAttribute("aria-hidden"), "true");
  const layers = nodes.filter((node) =>
    String(node.className ?? "").startsWith("scene-shot-layer "),
  );
  assert.equal(layers.length, 3);
  assert.equal(layers[0].textContent, "真实口播");
  assert.match(layers[0].getAttribute("style"), /font-size:/);
  assert.match(layers[1].getAttribute("style"), /width:25%/);
  assert.match(layers[1].getAttribute("style"), /height:25%/);
  assert.match(layers[1].getAttribute("style"), /opacity:0.5/);
  assert.equal(layers[2].textContent, "stage.imageLayer:a1");
  assert.ok(nodes.some((node) => node.className === "shot-empty"));
});

test("timeline collapse control exposes expanded state and keeps track-kind semantics", () => {
  const document = { createElement: (tag) => new Button(tag) };
  let toggled = false;
  const timeline = renderTimeline({
    document,
    copy: (key) => key,
    resolvedTimeline: {
      revision_id: "r7",
      total_duration: { ticks: 1, timebase_num: 1, timebase_den: 1 },
      primary_scene_track: { id: "primary", placements: [], gaps: [] },
      tracks: [],
    },
    selection: { kind: "none" },
    collapsed: true,
    onToggleCollapse: () => {
      toggled = true;
    },
  });
  assert.equal(timeline.className, "timeline collapsed");
  const nodes = flattenNodes(timeline);
  const toggle = nodes.find((node) => node.className === "timeline-collapse");
  assert.ok(toggle);
  assert.equal(toggle.textContent, "timeline.expand");
  assert.equal(toggle.getAttribute("aria-expanded"), "false");
  toggle.click();
  assert.equal(toggled, true);
  assert.ok(
    nodes.some((node) => node.getAttribute("data-track-kind") === "audio"),
  );
  assert.ok(
    nodes.some((node) => node.getAttribute("data-track-kind") === "caption"),
  );
});

test("asset visual kind is derived from real media type", () => {
  assert.equal(assetVisualKind("image/png"), "image");
  assert.equal(assetVisualKind("audio/mpeg"), "audio");
  assert.equal(assetVisualKind("video/mp4"), "video");
  assert.equal(assetVisualKind("text/vtt"), "caption");
  assert.equal(assetVisualKind("application/json"), "data");
});

test("asset card uses a real thumbnail representation when mediaUrl can resolve it", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const thumbnailHash = "b".repeat(64);
  const common = {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    entry: {
      asset: {
        asset_id: "asset-1",
        content_hash: "a".repeat(64),
        original_name: "frame.png",
        media_type: "image/png",
        byte_len: 100,
      },
      available: true,
      access_scope: { kind: "workspace" },
    },
    ownerName: null,
    purpose: "editing",
    attached: false,
    detailOpen: false,
    detailState: "idle",
    detail: null,
    mediaUrl: (hash) => `media://${hash}`,
    onPurposeChange: () => {},
    onToggleReference: () => {},
    onToggleDetail: () => {},
  };
  const card = renderAssetCard({
    ...common,
    thumbnail: { content_hash: thumbnailHash, media_type: "image/png" },
  });
  const visual = card.children.find((node) =>
    String(node.className).includes("asset-visual"),
  );
  assert.equal(visual.className, "asset-visual image has-thumbnail");
  assert.equal(visual.getAttribute("aria-hidden"), null);
  const image = visual.children[0];
  assert.equal(image.tagName, "img");
  assert.equal(image.src, `media://${thumbnailHash}`);
  assert.equal(image.alt, "materials.thumbnailAlt");
  assert.equal(image.loading, "lazy");
  const fallback = renderAssetCard({ ...common, thumbnail: null });
  const fallbackVisual = fallback.children.find((node) =>
    String(node.className).includes("asset-visual"),
  );
  assert.equal(fallbackVisual.getAttribute("aria-hidden"), "true");
  assert.equal(fallbackVisual.children[0].textContent, "materials.kind.image");
});

test("app shell exposes theme and expert toggles with accessible state", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const calls = [];
  const { header } = renderAppShell({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    supportedLocales: ["zh-CN"],
    locale: "zh-CN",
    activePage: "home",
    theme: "light",
    expert: true,
    onToggleTheme: () => calls.push("theme"),
    onToggleExpert: () => calls.push("expert"),
    onLocaleChange: () => {},
    onNavigate: () => {},
  });
  const nodes = flattenNodes(header);
  const themeButton = nodes.find(
    (node) => node.getAttribute("aria-label") === "theme.toggle",
  );
  const expertButton = nodes.find(
    (node) => node.getAttribute("aria-label") === "expert.toggle",
  );
  assert.ok(themeButton);
  assert.equal(themeButton.textContent, "theme.light");
  assert.equal(expertButton.getAttribute("aria-pressed"), "true");
  assert.equal(expertButton.textContent, "mode.expert");
  themeButton.click();
  expertButton.click();
  assert.deepEqual(calls, ["theme", "expert"]);
});

test("stage canvas distinguishes real preview frames from the approximate editor preview", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const base = (overrides = {}) =>
    renderStageCanvas({
      document,
      copy: (key, values = {}) => `${key}:${values.count ?? ""}`,
      view: "animation",
      canvasSpec: { width: 1920, height: 1080 },
      selection: { kind: "none" },
      selectedScene: {
        id: "scene-1",
        layers: [
          {
            id: "layer-1",
            opacity: 1,
            transform: { x: 0, y: 0 },
            content: { kind: "text", text: "真实标题" },
          },
        ],
      },
      mediaUrl: null,
      onSelectLayer: () => {},
      ...overrides,
    });
  const [readyToolbar, readyStage] = base({
    revisionState: "ready",
    previewFrame: {
      state: "ready",
      url: "autov-media://localhost/abc",
      contentHash: "a".repeat(64),
    },
  });
  const readyStatus = flattenNodes(readyToolbar).find(
    (node) => node.getAttribute("data-status") === "stage.previewStatus.frame",
  );
  assert.ok(readyStatus);
  assert.equal(readyStatus.className, "preview-status badge badge-ok");
  assert.equal(readyStatus.getAttribute("data-preview-source"), "frame");
  const readyCanvas = readyStage.children[0].children[0];
  assert.equal(readyCanvas.className, "canvas");
  assert.equal(readyCanvas.getAttribute("data-frame-source"), "frame");
  const frameImage = readyCanvas.children.find(
    (node) => node.className === "stage-frame",
  );
  assert.ok(frameImage);
  assert.equal(frameImage.tagName, "img");
  assert.equal(frameImage.getAttribute("src"), "autov-media://localhost/abc");
  assert.equal(frameImage.getAttribute("alt"), "stage.frameAlt:");
  assert.equal(
    flattenNodes(readyStage).some(
      (node) => node.className === "preview-layer text",
    ),
    false,
  );

  const [playheadToolbar, playheadStage] = base({
    previewFrameAtPlayhead: true,
    revisionState: "ready",
    previewFrame: {
      state: "ready",
      url: "autov-media://localhost/abc",
      contentHash: "a".repeat(64),
    },
  });
  const playheadStatus = flattenNodes(playheadToolbar).find(
    (node) =>
      node.getAttribute("data-status") === "stage.previewStatus.framePlayhead",
  );
  assert.ok(playheadStatus);
  const playheadImage = flattenNodes(playheadStage).find(
    (node) => node.className === "stage-frame",
  );
  assert.equal(playheadImage.getAttribute("alt"), "stage.frameAltPlayhead:");
  const [playheadLoadingToolbar] = base({
    previewFrameAtPlayhead: true,
    revisionState: "ready",
    previewFrame: { state: "loading" },
  });
  assert.ok(
    flattenNodes(playheadLoadingToolbar).some(
      (node) =>
        node.getAttribute("data-status") ===
        "stage.previewStatus.frameLoadingPlayhead",
    ),
  );
  let frameLoads = 0;
  let frameErrors = 0;
  const [, eventStage] = base({
    revisionState: "ready",
    previewFrame: {
      state: "ready",
      url: "autov-media://localhost/abc",
      contentHash: "a".repeat(64),
    },
    onPreviewFrameLoad: () => {
      frameLoads += 1;
    },
    onPreviewFrameError: () => {
      frameErrors += 1;
    },
  });
  const eventImage = flattenNodes(eventStage).find(
    (node) => node.className === "stage-frame",
  );
  for (const listener of eventImage.listeners) {
    if (listener.type === "load" || listener.type === "error")
      listener.listener({ target: eventImage });
  }
  assert.equal(frameLoads, 1);
  assert.equal(frameErrors, 1);

  const [loadingToolbar, loadingStage] = base({
    revisionState: "ready",
    previewFrame: { state: "loading" },
  });
  const loadingStatus = flattenNodes(loadingToolbar).find(
    (node) =>
      node.getAttribute("data-status") === "stage.previewStatus.frameLoading",
  );
  assert.ok(loadingStatus);
  assert.equal(loadingStatus.getAttribute("data-preview-source"), "approx");
  assert.equal(
    flattenNodes(loadingStage).some(
      (node) => node.className === "preview-layer text",
    ),
    true,
  );
  assert.equal(
    flattenNodes(loadingStage).some((node) => node.className === "stage-frame"),
    false,
  );

  const [failedToolbar] = base({
    revisionState: "ready",
    previewFrame: { state: "failed", reason: "job" },
  });
  const failedStatus = flattenNodes(failedToolbar).find(
    (node) =>
      node.getAttribute("data-status") === "stage.previewStatus.frameFallback",
  );
  assert.ok(failedStatus);
  assert.equal(failedStatus.className, "preview-status badge badge-warn");
  let retried = 0;
  const [timeoutToolbar, timeoutStage] = base({
    revisionState: "ready",
    previewFrame: { state: "timeout", reason: "timeout" },
    onRetryPreviewFrame: () => {
      retried += 1;
    },
  });
  assert.ok(
    flattenNodes(timeoutToolbar).some(
      (node) =>
        node.getAttribute("data-status") ===
        "stage.previewStatus.frameFallback",
    ),
  );
  assert.equal(
    flattenNodes(timeoutStage).some(
      (node) => node.className === "preview-layer text",
    ),
    true,
  );
  const retryFrame = flattenNodes(timeoutToolbar).find(
    (node) => node.className === "preview-retry",
  );
  assert.ok(retryFrame);
  retryFrame.click();
  assert.equal(retried, 1);

  // A bridge without preview_frame support (or a session without fonts) stays
  // on the plain approximate preview instead of claiming a failed frame.
  for (const reason of ["unsupported", "fonts"]) {
    const [plainToolbar] = base({
      revisionState: "ready",
      previewFrame: { state: "failed", reason },
    });
    const plainStatus = flattenNodes(plainToolbar).find(
      (node) =>
        node.getAttribute("data-status") === "stage.previewStatus.approx",
    );
    assert.ok(plainStatus, reason);
    assert.equal(plainStatus.className, "preview-status badge badge-neutral");
  }
});

test("storyboard replaces only the selected shot thumbnail when its real frame is ready", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const scenes = [
    {
      id: "scene-1",
      duration: {
        kind: "fixed",
        duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
      },
      layers: [{ id: "l1", content: { kind: "text", text: "第一镜" } }],
    },
    {
      id: "scene-2",
      duration: {
        kind: "fixed",
        duration: { ticks: 3, timebase_num: 1, timebase_den: 1 },
      },
      layers: [{ id: "l2", content: { kind: "text", text: "第二镜" } }],
    },
  ];
  const board = renderScriptWorkspace({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    scenes,
    selectedScene: scenes[1],
    selectedFrame: { state: "ready", url: "autov-media://localhost/frame" },
    canvasSpec: { width: 1920, height: 1080 },
    onSelectScene: () => {},
  });
  const grid = board.children[1];
  const firstCard = flattenNodes(grid.children[0]);
  assert.equal(
    firstCard.some(
      (node) =>
        node.className === "shot-approx" &&
        node.textContent === "scriptWorkspace.approx",
    ),
    true,
  );
  assert.equal(
    firstCard.some((node) => node.className === "scene-shot-image"),
    false,
  );
  const secondCard = flattenNodes(grid.children[1]);
  const image = secondCard.find(
    (node) => node.className === "scene-shot-image",
  );
  assert.ok(image);
  assert.equal(image.tagName, "img");
  assert.equal(image.getAttribute("src"), "autov-media://localhost/frame");
  assert.equal(
    secondCard.some((node) => node.className === "scene-shot-layer"),
    false,
  );
  const marker = secondCard.find(
    (node) => node.className === "shot-approx is-frame",
  );
  assert.ok(marker);
  assert.equal(marker.textContent, "scriptWorkspace.frame");
  assert.equal(marker.getAttribute("data-frame-state"), "ready");

  const loadingBoard = renderScriptWorkspace({
    document,
    copy: (key) => key,
    markFocusable: () => {},
    scenes,
    selectedScene: scenes[0],
    selectedFrame: { state: "loading" },
    canvasSpec: { width: 1920, height: 1080 },
    onSelectScene: () => {},
  });
  const loadingNodes = flattenNodes(loadingBoard.children[1].children[0]);
  const loadingMarker = loadingNodes.find(
    (node) => node.className === "shot-approx",
  );
  assert.ok(loadingMarker);
  assert.equal(loadingMarker.textContent, "scriptWorkspace.frameLoading");
  assert.equal(loadingMarker.getAttribute("data-frame-state"), "loading");
  assert.equal(
    loadingNodes.some((node) =>
      String(node.className ?? "").startsWith("scene-shot-layer"),
    ),
    true,
  );
});

test("candidate panel humanizes targets, localizes failures and guides when empty", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const copy = (key, params = {}) => {
    if (key === "candidates.target") return `目标：${params.target}`;
    if (key === "candidates.changeTarget") return `目标：${params.target}`;
    if (key === "candidates.targetSceneLayer")
      return `${params.scene} · ${params.layer}`;
    if (key === "candidates.command.set_layer_text") return "修改文本";
    if (key === "candidates.command.unknown")
      return `其他修改（${params.command}）`;
    return key;
  };
  const parent = new Button("aside");
  appendCandidatePanel(parent, {
    document,
    copy,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    commandsJson: "[]",
    preview: {
      base_revision_id: "r7",
      targets: [{ kind: "scene", scene_id: "scene-1" }],
      changed_objects: [{}],
      affected_scene_ids: ["scene-1"],
      warnings: [],
    },
    previewCommands: [
      {
        command: "set_layer_text",
        scene_id: "scene-1",
        layer_id: "layer-1",
        text: "新标题",
      },
      { command: "mystery_action" },
    ],
    composition: {
      scenes: [
        {
          id: "scene-1",
          layers: [
            { id: "layer-1", content: { kind: "text", text: "旧标题" } },
          ],
        },
      ],
    },
    state: "failed",
    errorKey: "errors.exportHeadChanged",
    errorText: "revision head changed",
    onCommandsChange: () => {},
    onPreview: () => {},
    onAdopt: () => {},
    onCancel: () => {},
  });
  const nodes = flattenNodes(parent);
  assert.ok(
    nodes.some(
      (node) =>
        node.className === "candidate-target" &&
        node.textContent === "目标：旧标题",
    ),
  );
  const textRow = nodes.find(
    (node) =>
      node.className === "candidate-change" &&
      node.getAttribute("data-command") === "set_layer_text",
  );
  assert.ok(textRow);
  const textNodes = flattenNodes(textRow);
  assert.ok(
    textNodes.some(
      (node) => node.tagName === "strong" && node.textContent === "修改文本",
    ),
  );
  assert.ok(
    textNodes.some((node) => node.textContent === "目标：旧标题 · 旧标题"),
  );
  const unknownRow = nodes.find(
    (node) =>
      node.className === "candidate-change" &&
      node.getAttribute("data-command") === "mystery_action",
  );
  assert.ok(
    flattenNodes(unknownRow).some(
      (node) =>
        node.tagName === "strong" &&
        node.textContent === "其他修改（mystery_action）",
    ),
  );
  // Failure guidance is localized and the raw error stays in technical details.
  const status = nodes.find((node) => node.className === "candidate-status");
  assert.ok(status);
  const statusNodes = flattenNodes(status);
  assert.ok(
    statusNodes.some(
      (node) =>
        node.className?.includes?.("badge-danger") &&
        node.textContent === "candidates.failed",
    ),
  );
  assert.ok(
    statusNodes.some((node) => node.textContent === "errors.exportHeadChanged"),
  );
  assert.ok(
    statusNodes.some(
      (node) =>
        node.className === "checks-tech candidate-error-tech" &&
        flattenNodes(node).some(
          (child) => child.textContent === "revision head changed",
        ),
    ),
  );
  // Command JSON stays folded inside the advanced details.
  const advanced = nodes.find(
    (node) => node.className === "candidate-advanced",
  );
  assert.ok(advanced);
  assert.equal(advanced.tagName, "details");

  const emptyParent = new Button("aside");
  appendCandidatePanel(emptyParent, {
    document,
    copy,
    markFocusable: () => {},
    statusMessage: (_document, text) => text,
    commandsJson: "",
    preview: null,
    state: "idle",
    onCommandsChange: () => {},
    onPreview: () => {},
    onAdopt: () => {},
    onCancel: () => {},
  });
  const emptyNodes = flattenNodes(emptyParent);
  assert.ok(emptyNodes.some((node) => node.className === "candidate-empty"));
  assert.ok(
    emptyNodes.some((node) => node.textContent === "candidates.emptyTitle"),
  );
  assert.ok(
    emptyNodes.some((node) => node.textContent === "candidates.emptyHint"),
  );
  assert.ok(
    emptyNodes.some(
      (node) =>
        node.className === "candidate-advanced" && node.tagName === "details",
    ),
  );
});

test("animation inspector exposes controlled overlay role and clip editing entry", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const parent = new Button("aside");
  let roleInput = null;
  let clipInput = null;
  let rolePreview = null;
  let clipPreview = null;
  appendAnimationInspector(parent, {
    document,
    copy: (key) => key,
    markFocusable: () => {},
    selectedScene: { id: "scene-1", animations: [] },
    selectedLayer: {
      id: "layer-1",
      opacity: 1,
      transform: { x: 0, y: 0, scale_x: 1, scale_y: 1, rotation_deg: 0 },
      content: { kind: "rect" },
      overlay_role: "mask",
      clip_rect: { x: 0.1, y: 0.1, width: 0.5, height: 0.5 },
    },
    candidateOverlayRole: "mask",
    candidateOverlayClip: { x: "0.1", y: "0.1", width: "0.5", height: "0.5" },
    candidateOpacity: "1",
    candidateTransform: {
      x: "0",
      y: "0",
      scaleX: "1",
      scaleY: "1",
      rotation: "0",
    },
    candidatePreviewKind: "overlay-clip",
    onOpacityInput: () => {},
    onPreviewOpacity: () => {},
    onTransformInput: () => {},
    onPreviewTransform: () => {},
    onOverlayRoleInput: (value) => {
      roleInput = value;
    },
    onOverlayClipInput: (field, value) => {
      clipInput = `${field}:${value}`;
    },
    onPreviewOverlayRole: (sceneId, layerId) => {
      rolePreview = `${sceneId}:${layerId}`;
    },
    onPreviewOverlayClip: (sceneId, layerId) => {
      clipPreview = `${sceneId}:${layerId}`;
    },
    onRemoveLayer: () => {},
  });
  const nodes = flattenNodes(parent);
  const roleSelect = nodes.find(
    (node) =>
      node.tagName === "select" &&
      node.getAttribute("aria-label") === "inspector.overlayRoleLabel",
  );
  roleSelect.value = "highlight";
  for (const listener of roleSelect.listeners)
    if (listener.type === "change") listener.listener();
  assert.equal(roleInput, "highlight");
  const widthInput = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "inspector.overlayClipField.width",
  );
  widthInput.value = "0.8";
  for (const listener of widthInput.listeners)
    if (listener.type === "input") listener.listener();
  assert.equal(clipInput, "width:0.8");
  nodes
    .find((node) => node.textContent === "inspector.previewOverlayRole")
    .click();
  assert.equal(rolePreview, "scene-1:layer-1");
  nodes
    .find((node) => node.textContent === "inspector.previewOverlayClip")
    .click();
  assert.equal(clipPreview, "scene-1:layer-1");
});

test("stage canvas drags the selected overlay layer in canvas units and suppresses click-selection", () => {
  const document = { createElement: (tag) => new Button(tag) };
  const drags = [];
  let selected = null;
  const [, stage] = renderStageCanvas({
    document,
    copy: (key, values = {}) => `${key}:${values.id ?? ""}`,
    view: "animation",
    canvasSpec: { width: 200, height: 100 },
    selection: { kind: "object", sceneId: "scene-1", objectId: "layer-1" },
    selectedScene: {
      id: "scene-1",
      layers: [
        {
          id: "layer-1",
          opacity: 1,
          transform: { x: 0, y: 0, scale_x: 1, scale_y: 1, rotation_deg: 0 },
          content: {
            kind: "rect",
            width: 100,
            height: 50,
            color: { r: 255, g: 0, b: 0, a: 255 },
          },
        },
      ],
    },
    draftTransform: { x: "0", y: "0", scaleX: "1", scaleY: "1", rotation: "0" },
    onSelectLayer: (id) => {
      selected = id;
    },
    onDragLayer: (id, position) => {
      drags.push({ id, ...position });
    },
  });
  const nodes = flattenNodes(stage);
  const canvasNode = nodes.find((node) => node.className === "canvas");
  canvasNode.getBoundingClientRect = () => ({ width: 400, height: 200 });
  const layerNode = nodes.find((node) =>
    String(node.className).startsWith("preview-layer rect"),
  );
  layerNode.setPointerCapture = () => {};
  const fire = (type, event) => {
    for (const listener of layerNode.listeners)
      if (listener.type === type) listener.listener(event);
  };
  fire("pointerdown", { pointerId: 1, button: 0, clientX: 100, clientY: 50 });
  fire("pointermove", { pointerId: 1, clientX: 140, clientY: 70 });
  fire("pointerup", { pointerId: 1, clientX: 140, clientY: 70 });
  assert.deepEqual(drags, [{ id: "layer-1", x: 20, y: 10 }]);
  fire("click", {});
  assert.equal(selected, null);
});

test("formatFps renders rational video fps without object placeholders", () => {
  assert.equal(formatFps({ num: 30, den: 1 }), "30");
  assert.equal(formatFps({ num: 30000, den: 1001 }), "29.97");
  assert.equal(formatFps(24), "24");
  assert.equal(formatFps("25"), "25");
  assert.equal(formatFps(null), "");
  assert.equal(formatFps({ num: 0, den: 1 }), "");
});
