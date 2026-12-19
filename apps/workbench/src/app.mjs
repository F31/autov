import { SUPPORTED_LOCALES, t } from "./i18n.mjs";
import {
  VIEWS,
  createEditorContext,
  isCurrentResponse,
  select as selectContext,
  selectionLabelKey,
  setPlayhead as setPlayheadContext,
  switchProject as switchProjectContext,
  switchView as switchViewContext
} from "./editor-context.mjs";
import { createHostBridge, loadWorkbench } from "./host-adapter.mjs";
import { createTauriBridge } from "./tauri-bridge.mjs";
import { clearRecoveryCopy, readRecoveryCopy, writeRecoveryCopy } from "./recovery.mjs";
import { getFocusKey, markFocusable, restoreFocus } from "./focus.mjs";
import { isBusy, setBusy, statusMessage } from "./a11y.mjs";
import { errorMessageKey } from "./errors.mjs";
import { selectionForCheckTarget, targetIdentity } from "./locate.mjs";

let requestCounter = 0;
function requestNonce() {
  requestCounter += 1;
  return `${Date.now()}-${requestCounter}`;
}

function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/**
 * Dynamic workbench shell. Every project name, revision and empty state comes
 * from the Host bridge; no project data is embedded in the frontend.
 */
export function createWorkbench({ bridge, document, actorId, workspaceId: workspaceIdOption, storage: storageOption }) {
  const storage = storageOption ?? (typeof globalThis.localStorage !== "undefined" ? globalThis.localStorage : null);
  const runtimeWorkspaceId = workspaceIdOption ?? bridge?.workspaceId ?? null;
  let root = document.getElementById("app");
  let context = createEditorContext({ locale: "zh-CN" });
  let projects = [];
  let status = "loading";
  let checks = null;
  let checkDetail = null;
  let exportPrepared = null;
  let exportBound = null;
  let interactionError = null;
  let drafts = [];
  let draftText = "";
  let saveState = "idle";
  let recoveredNotice = false;
  let draftStale = false;
  let candidateCommandsJson = "";
  let candidatePreview = null;
  let candidateText = "";
  let candidateTextTargetKey = null;
  let candidatePreviewKind = null;
  let inspectorReplacement = "";
  let candidateDuration = "";
  let candidateDurationSceneId = null;
  let candidateOpacity = "";
  let candidateOpacityLayerId = null;
  let candidateTransform = { x: "", y: "", scaleX: "", scaleY: "", rotation: "" };
  let candidateTransformLayerId = null;
  let candidateState = "idle";
  let projectMenuOpen = false;
  let namedVersions = [];
  let versionLabel = "";
  let versionActionState = "idle";
  let backupJson = "";
  let backupState = "idle";
  let revision = null;
  let deliveries = null;
  let deliveriesState = "idle";
  let deliveryScope = "project";
  let deliveryStatusFilter = "all";
  let allDeliveries = [];
  let allDeliveriesState = "idle";
  let deliveryDetailsOpenId = null;
  let deliveryReviewNotes = {};
  let deliveryReviewState = "idle";
  let deliveryReviewAcceptanceId = null;
  let activePage = "workbench";
  let projectQuery = "";
  let projectStateFilter = "all";
  let projectDraftsOnly = false;
  let newProjectName = "";
  let newProjectState = "idle";
  let assistantOpen = false;
  let newLayerText = "";
  let isPlaying = false;
  let playbackTimer = null;
  let playbackRefs = null;
  let projectActionState = "idle";
  let renameProjectId = null;
  let renameProjectValue = "";
  let assetLibrary = [];
  let assetsState = "idle";
  let assetQuery = "";
  let assetAvailabilityFilter = "all";
  let assetScopeFilter = "all";
  let assetPurposes = {};
  let assetDetailId = null;
  let assetDetail = null;
  let assetDetailState = "idle";
  let jobs = [];
  let jobsState = "idle";
  let jobFilter = "all";
  let jobCancelState = "idle";
  let jobCancelOutcome = null;
  let jobDetailId = null;
  let jobDetails = null;
  let jobDetailState = "idle";
  let projectAssets = [];
  let assetActionState = "idle";

  const copy = (key, params) => t(context.locale, key, params ?? {});

  function appendDeliveryDetail(row, report, projectName = null) {
    const toggle = element(document, "button", copy(deliveryDetailsOpenId === report.acceptance_id
      ? "delivery.hideDetails"
      : "delivery.showDetails"));
    toggle.type = "button";
    markFocusable(toggle, `delivery.detail.${report.acceptance_id}`);
    toggle.addEventListener("click", () => {
      deliveryDetailsOpenId = deliveryDetailsOpenId === report.acceptance_id ? null : report.acceptance_id;
      render();
    });
    row.append(toggle);
    if (deliveryDetailsOpenId !== report.acceptance_id) return;
    const detail = element(document, "div");
    detail.className = "delivery-detail";
    if (projectName) detail.append(element(document, "p", copy("delivery.projectItem", { name: projectName })));
    detail.append(element(document, "p", copy("delivery.jobPlan", {
      job: report.job_id ?? "",
      plan: report.plan_id ?? "",
      hash: String(report.plan_hash ?? "").slice(0, 12)
    })));
    if (report.goal?.title) detail.append(element(document, "p", copy("delivery.goalTitle", { title: report.goal.title })));
    detail.append(element(document, "p", copy("delivery.technical", { status: report.technical_status ?? "" })));
    detail.append(element(document, "p", copy("delivery.policy", { status: report.policy_status ?? "" })));
    detail.append(element(document, "p", copy("delivery.review", { status: report.review_status ?? "" })));
    detail.append(element(document, "p", copy("delivery.outputs", { count: (report.required_outputs ?? []).length })));
    detail.append(element(document, "p", copy("delivery.losses", { count: (report.losses ?? []).length })));
    detail.append(element(document, "p", copy("delivery.warnings", { count: (report.warnings ?? []).length })));
    detail.append(element(document, "p", copy("delivery.evidenceRefs", { count: (report.evidence_refs ?? []).length })));
    if (report.updated_at_ms) {
      detail.append(element(document, "p", copy("delivery.updatedAt", {
        value: new Date(report.updated_at_ms).toLocaleString(context.locale)
      })));
    }
    const noteInput = element(document, "input");
    noteInput.type = "text";
    noteInput.className = "field";
    noteInput.setAttribute("aria-label", copy("delivery.reviewNote"));
    noteInput.value = deliveryReviewNotes[report.acceptance_id] ?? "";
    noteInput.addEventListener("input", () => {
      deliveryReviewNotes[report.acceptance_id] = noteInput.value;
    });
    detail.append(noteInput);
    const accept = element(document, "button", copy("delivery.accept"));
    accept.type = "button";
    accept.disabled = deliveryReviewState === "saving" && deliveryReviewAcceptanceId === report.acceptance_id;
    accept.addEventListener("click", () => void reviewDelivery(report, "accept"));
    const reject = element(document, "button", copy("delivery.reject"));
    reject.type = "button";
    reject.disabled = deliveryReviewState === "saving" && deliveryReviewAcceptanceId === report.acceptance_id;
    reject.addEventListener("click", () => void reviewDelivery(report, "reject"));
    detail.append(accept, reject);
    if (deliveryReviewAcceptanceId === report.acceptance_id) {
      const key = deliveryReviewState === "saving" ? "delivery.reviewSaving"
        : deliveryReviewState === "accepted" ? "delivery.reviewAccepted"
          : deliveryReviewState === "rejected" ? "delivery.reviewRejected"
            : deliveryReviewState === "failed" ? "delivery.reviewFailed"
              : null;
      if (key) detail.append(statusMessage(document, copy(key)));
    }
    row.append(detail);
  }

  function stopPlayback() {
    if (playbackTimer !== null) {
      clearInterval(playbackTimer);
      playbackTimer = null;
    }
    if (!isPlaying) return;
    isPlaying = false;
    render();
  }

  function togglePlayback() {
    if (isPlaying) {
      stopPlayback();
      return;
    }
    const refs = playbackRefs;
    if (!refs || refs.totalMs <= 0) return;
    if (context.playheadMs >= refs.totalMs) {
      context = { ...context, playheadMs: 0 };
    }
    isPlaying = true;
    render();
    if (playbackTimer !== null) clearInterval(playbackTimer);
    playbackTimer = setInterval(() => {
      const current = playbackRefs;
      if (!isPlaying || !current || current.totalMs <= 0) {
        stopPlayback();
        return;
      }
      const next = Math.min(current.totalMs, context.playheadMs + 250);
      context = { ...context, playheadMs: next };
      if (current.timecode) {
        current.timecode.textContent = copy("stage.timecode", {
          current: (next / 1000).toFixed(1),
          total: (current.totalMs / 1000).toFixed(1)
        });
      }
      if (current.scrub) current.scrub.value = String(next / 1000);
      if (next >= current.totalMs) stopPlayback();
    }, 250);
  }

  function render() {
    if (!root) return;
    const activeFocusKey = getFocusKey(document.activeElement);
    root.replaceChildren();
    document.title = copy("app.title");
    document.documentElement.lang = context.locale;
    root.className = "shell";

    const header = element(document, "header");
    header.className = "brand";
    const mark = element(document, "span", "映");
    mark.className = "mark";
    const brandCopy = element(document, "div");
    brandCopy.className = "brand-copy";
    brandCopy.append(element(document, "h1", copy("brand.name")), element(document, "p", copy("brand.product")));
    const badge = element(document, "span", copy("app.badge"));
    badge.className = "status-badge";
    const language = element(document, "select");
    language.className = "locale-select";
    markFocusable(language, "locale");
    language.setAttribute("aria-label", copy("language.label"));
    for (const locale of SUPPORTED_LOCALES) {
      const option = element(document, "option", locale);
      option.value = locale;
      option.selected = locale === context.locale;
      language.append(option);
    }
    language.addEventListener("change", () => setLocale(language.value));
    header.append(mark, brandCopy, badge, language);

    const rail = element(document, "nav");
    rail.className = "rail";
    rail.setAttribute("aria-label", copy("rail.label"));
    for (const key of ["home", "projects", "workbench", "materials", "jobs", "delivery", "settings"]) {
      const railButton = element(document, "button", copy(`rail.${key}`));
      railButton.className = "rail-item";
      railButton.type = "button";
      if (key === activePage) {
        railButton.setAttribute("aria-current", "page");
      } else if (["home", "projects", "workbench", "delivery", "materials", "jobs", "settings"].includes(key)) {
        railButton.addEventListener("click", () => {
          activePage = key;
          if (["delivery", "materials", "jobs"].includes(key) && context.projectId) {
            if (key === "delivery") void loadDeliveries();
            else if (key === "materials") void loadAssetLibrary();
            else void loadJobs();
          }
          else render();
        });
      } else {
        railButton.disabled = true;
        railButton.title = copy("rail.notImplemented");
      }
      rail.append(railButton);
    }

    if (["home", "projects", "delivery", "materials", "jobs", "settings"].includes(activePage)) {
      const page = element(document, "section");
      page.className = "page-content";
      const pageProject = projects.find((item) => item.projectId === context.projectId);
      if (status === "loading") {
        page.append(element(document, "p", copy("status.loading")));
      } else if (status === "hostMissing") {
        page.append(element(document, "p", copy("status.hostMissing")));
      } else if (status === "loadFailed") {
        page.append(element(document, "p", copy("status.loadFailed")));
        const retry = element(document, "button", copy("status.retry"));
        retry.type = "button";
        retry.addEventListener("click", () => void load());
        page.append(retry);
      } else if (activePage === "home") {
        page.append(element(document, "p", copy("home.kicker")), element(document, "h1", copy("home.title")));
        page.append(element(document, "p", copy("home.lead")));
        appendNewProjectForm(page);
        page.append(element(document, "h2", copy("home.recent")));
        if (projects.length === 0) {
          page.append(element(document, "p", copy("projects.empty")));
        } else {
          const grid = element(document, "div");
          grid.className = "project-grid";
          const recentProjects = [...projects].sort((left, right) =>
            (right.updatedAtMs ?? 0) - (left.updatedAtMs ?? 0)
          );
          for (const project of recentProjects.slice(0, 6)) {
            const card = element(document, "button", project.name);
            card.className = "project-card";
            card.type = "button";
            card.append(element(document, "span", project.revisionNumber === null
              ? copy("editor.noRevision")
              : copy("editor.revision", { number: project.revisionNumber })));
            if (project.goal?.title) card.append(element(document, "span", copy("projects.goal", { title: project.goal.title })));
            if (project.updatedAtMs) {
              card.append(element(document, "span", copy("projects.updatedAt", {
                value: new Date(project.updatedAtMs).toLocaleString(context.locale)
              })));
            }
            card.addEventListener("click", () => {
              activePage = "workbench";
              switchProject(project);
            });
            grid.append(card);
          }
          page.append(grid);
        }
        const openAll = element(document, "button", copy("home.openProjects"));
        openAll.type = "button";
        openAll.addEventListener("click", () => {
          activePage = "projects";
          render();
        });
        page.append(openAll);
      } else if (activePage === "projects") {
        page.append(element(document, "h1", copy("projects.title")));
        appendNewProjectForm(page);
        const search = element(document, "input");
        search.type = "search";
        search.className = "project-search";
        search.value = projectQuery;
        search.placeholder = copy("projects.searchPlaceholder");
        search.setAttribute("aria-label", copy("projects.searchLabel"));
        markFocusable(search, "projects.search");
        search.addEventListener("input", () => {
          projectQuery = search.value;
          render();
        });
        page.append(search);
        if (projectQuery) {
          const clearSearch = element(document, "button", copy("projects.clearSearch"));
          clearSearch.type = "button";
          clearSearch.addEventListener("click", () => {
            projectQuery = "";
            render();
          });
          page.append(clearSearch);
        }
        const filters = element(document, "div");
        filters.className = "project-filters";
        filters.setAttribute("aria-label", copy("projects.filtersLabel"));
        for (const key of ["all", "active", "archived", "recycled"]) {
          const filterButton = element(document, "button", copy(`projects.filter.${key}`));
          filterButton.type = "button";
          filterButton.setAttribute("aria-pressed", String(projectStateFilter === key));
          filterButton.addEventListener("click", () => {
            projectStateFilter = key;
            render();
          });
          filters.append(filterButton);
        }
        const draftsFilter = element(document, "button", copy("projects.draftsOnly"));
        draftsFilter.type = "button";
        draftsFilter.setAttribute("aria-pressed", String(projectDraftsOnly));
        draftsFilter.addEventListener("click", () => {
          projectDraftsOnly = !projectDraftsOnly;
          render();
        });
        filters.append(draftsFilter);
        page.append(filters);
        if (projectStateFilter !== "all" || projectDraftsOnly) {
          const clearProjectFilters = element(document, "button", copy("projects.clearFilters"));
          clearProjectFilters.type = "button";
          clearProjectFilters.addEventListener("click", () => {
            projectStateFilter = "all";
            projectDraftsOnly = false;
            render();
          });
          page.append(clearProjectFilters);
        }
        const filtered = projects
          .filter((project) => project.name.toLowerCase().includes(projectQuery.trim().toLowerCase()))
          .filter((project) => projectStateFilter === "all" || (project.state ?? "active") === projectStateFilter)
          .filter((project) => !projectDraftsOnly || (project.draftSummary?.draft_count ?? 0) > 0);
        page.append(element(document, "p", copy("projects.resultCount", { count: filtered.length })));
        if (filtered.length === 0) {
          page.append(element(document, "p", copy("projects.empty")));
        } else {
          const grid = element(document, "div");
          grid.className = "project-grid";
          for (const project of filtered) {
            const card = element(document, "article");
            card.className = "project-card";
            card.append(element(document, "h3", project.name));
            card.append(element(document, "p", copy(`projects.state.${project.state ?? "active"}`)));
            if (project.goal?.title) card.append(element(document, "p", copy("projects.goal", { title: project.goal.title })));
            if (project.updatedAtMs) {
              card.append(element(document, "p", copy("projects.updatedAt", {
                value: new Date(project.updatedAtMs).toLocaleString(context.locale)
              })));
            }
            if (renameProjectId === project.projectId) {
              const nameInput = element(document, "input");
              nameInput.type = "text";
              nameInput.setAttribute("aria-label", copy("projects.renameLabel"));
              nameInput.value = renameProjectValue;
              nameInput.addEventListener("input", () => {
                renameProjectValue = nameInput.value;
              });
              const saveName = element(document, "button", copy("projects.renameSave"));
              saveName.type = "button";
              saveName.addEventListener("click", () => void renameProject(project));
              const cancelName = element(document, "button", copy("projects.renameCancel"));
              cancelName.type = "button";
              cancelName.addEventListener("click", () => {
                renameProjectId = null;
                renameProjectValue = "";
                render();
              });
              card.append(nameInput, saveName, cancelName);
            } else {
              const rename = element(document, "button", copy("projects.rename"));
              rename.type = "button";
              rename.addEventListener("click", () => {
                renameProjectId = project.projectId;
                renameProjectValue = project.name;
                render();
              });
              const copyProjectButton = element(document, "button", copy("projects.copy"));
              copyProjectButton.type = "button";
              copyProjectButton.addEventListener("click", () => void copyProject(project));
              const state = project.state ?? "active";
              const stateButton = element(document, "button", state === "active"
                ? copy("projects.archive")
                : copy("projects.restore"));
              stateButton.type = "button";
              stateButton.addEventListener("click", () => void changeProjectState(project, state === "active" ? "archived" : "active"));
              card.append(rename, copyProjectButton, stateButton);
            }
            const draftCount = project.draftSummary?.draft_count ?? 0;
            card.append(element(document, "p", draftCount === 0
              ? copy("drafts.none")
              : copy("drafts.count", { count: draftCount })));
            const open = element(document, "button", copy("projects.continue"));
            open.className = "primary";
            open.type = "button";
            open.addEventListener("click", () => {
              activePage = "workbench";
              switchProject(project);
            });
            card.append(open);
            grid.append(card);
          }
          page.append(grid);
        }
        for (const state of ["renamed", "copied", "archived", "restored", "empty", "failed"]) {
          if (projectActionState === state) {
            page.append(statusMessage(document, copy(`projects.action.${state}`)));
          }
        }
      } else if (activePage === "delivery") {
        page.append(element(document, "h1", copy("delivery.title")));
        page.append(element(document, "p", copy("delivery.subtitle")));
        if (pageProject) page.append(element(document, "p", copy("projects.currentName", { name: pageProject.name })));
        const scopeButton = element(document, "button", deliveryScope === "all"
          ? copy("delivery.scopeProject")
          : copy("delivery.scopeAll"));
        scopeButton.type = "button";
        scopeButton.addEventListener("click", () => {
          if (deliveryScope === "all") {
            deliveryScope = "project";
            if (context.projectId) void loadDeliveries();
            else render();
          } else {
            deliveryScope = "all";
            void loadAllDeliveries();
          }
        });
        page.append(scopeButton);
        const deliveryFilters = element(document, "div");
        deliveryFilters.className = "project-filters";
        deliveryFilters.setAttribute("aria-label", copy("delivery.filterLabel"));
        for (const key of ["all", "accepted", "ready_for_review", "blocked"]) {
          const filterButton = element(document, "button", copy(`delivery.filter.${key}`));
          filterButton.type = "button";
          filterButton.setAttribute("aria-pressed", String(deliveryStatusFilter === key));
          filterButton.addEventListener("click", () => {
            deliveryStatusFilter = key;
            render();
          });
          deliveryFilters.append(filterButton);
        }
        page.append(deliveryFilters);
        if (deliveryScope !== "project" || deliveryStatusFilter !== "all") {
          const clearDeliveryFilters = element(document, "button", copy("delivery.clearFilters"));
          clearDeliveryFilters.type = "button";
          clearDeliveryFilters.addEventListener("click", () => {
            deliveryScope = "project";
            deliveryStatusFilter = "all";
            if (context.projectId) void loadDeliveries();
            else render();
          });
          page.append(clearDeliveryFilters);
        }
        const matchesDeliveryStatus = (report) =>
          deliveryStatusFilter === "all" || report.delivery_status === deliveryStatusFilter;
        const visibleAllDeliveries = allDeliveries.filter(({ report }) => matchesDeliveryStatus(report));
        const visibleDeliveries = (Array.isArray(deliveries) ? deliveries : []).filter(matchesDeliveryStatus);
        if (deliveryScope === "all") {
          if (allDeliveriesState === "loading" || allDeliveriesState === "idle") {
            page.append(statusMessage(document, copy("menu.deliveriesLoading")));
          } else if (allDeliveriesState === "failed") {
            page.append(statusMessage(document, copy("menu.deliveriesUnavailable")));
          } else if (visibleAllDeliveries.length === 0) {
            page.append(element(document, "p", copy("menu.noDeliveries")));
          } else {
            const table = element(document, "div");
            table.className = "delivery-table";
            for (const { project, report } of visibleAllDeliveries) {
              const row = element(document, "article");
              row.className = "delivery-row";
              row.append(element(document, "h3", report.acceptance_id));
              row.append(element(document, "p", copy("delivery.projectItem", { name: project.name })));
              row.append(element(document, "span", copy(`menu.deliveryStatus.${report.delivery_status}`)));
              row.append(element(document, "p", copy("delivery.revision", { revision: report.revision_id ?? "" })));
              appendDeliveryDetail(row, report);
              table.append(row);
            }
            page.append(table);
          }
        } else if (!context.projectId) {
          page.append(element(document, "p", copy("delivery.chooseProject")));
        } else if (deliveriesState === "loading" || deliveriesState === "idle") {
          page.append(statusMessage(document, copy("menu.deliveriesLoading")));
        } else if (deliveriesState === "failed") {
          page.append(statusMessage(document, copy("menu.deliveriesUnavailable")));
        } else if (visibleDeliveries.length === 0) {
          page.append(element(document, "p", copy("menu.noDeliveries")));
        } else {
          const table = element(document, "div");
          table.className = "delivery-table";
          for (const report of visibleDeliveries) {
            const row = element(document, "article");
            row.className = "delivery-row";
            row.append(element(document, "h3", report.acceptance_id));
            row.append(element(document, "p", report.revision_id ?? ""));
            row.append(element(document, "span", copy(`menu.deliveryStatus.${report.delivery_status}`)));
            row.append(element(document, "p", copy("delivery.revision", { revision: report.revision_id ?? "" })));
            appendDeliveryDetail(row, report);
            table.append(row);
          }
          page.append(table);
        }
      } else if (activePage === "materials") {
        page.append(element(document, "h1", copy("materials.title")));
        page.append(element(document, "p", copy("materials.subtitle")));
        if (pageProject) page.append(element(document, "p", copy("projects.currentName", { name: pageProject.name })));
        if (!context.projectId) {
          page.append(element(document, "p", copy("materials.chooseProject")));
        } else {
          const search = element(document, "input");
          search.type = "search";
          search.className = "project-search";
          search.value = assetQuery;
          search.placeholder = copy("materials.searchPlaceholder");
          search.setAttribute("aria-label", copy("materials.searchLabel"));
          markFocusable(search, "materials.search");
          search.addEventListener("input", () => {
            assetQuery = search.value;
            void loadAssetLibrary();
          });
          page.append(search);
          if (assetQuery) {
            const clearSearch = element(document, "button", copy("materials.clearSearch"));
            clearSearch.type = "button";
            clearSearch.addEventListener("click", () => {
              assetQuery = "";
              void loadAssetLibrary();
            });
            page.append(clearSearch);
          }
          const availabilityFilters = element(document, "div");
          availabilityFilters.className = "project-filters";
          availabilityFilters.setAttribute("aria-label", copy("materials.filterLabel"));
          for (const key of ["all", "available", "unavailable"]) {
            const filterButton = element(document, "button", copy(key === "all" ? "materials.filter.all" : `materials.${key}`));
            filterButton.type = "button";
            filterButton.setAttribute("aria-pressed", String(assetAvailabilityFilter === key));
            filterButton.addEventListener("click", () => {
              assetAvailabilityFilter = key;
              render();
            });
            availabilityFilters.append(filterButton);
          }
          page.append(availabilityFilters);
          const scopeFilters = element(document, "div");
          scopeFilters.className = "project-filters";
          scopeFilters.setAttribute("aria-label", copy("materials.scopeFilterLabel"));
          for (const key of ["all", "workspace", "project"]) {
            const filterButton = element(document, "button", copy(key === "all"
              ? "materials.scopeFilter.all"
              : `materials.scope.${key}`));
            filterButton.type = "button";
            filterButton.setAttribute("aria-pressed", String(assetScopeFilter === key));
            filterButton.addEventListener("click", () => {
              assetScopeFilter = key;
              render();
            });
            scopeFilters.append(filterButton);
          }
          page.append(scopeFilters);
          if (assetQuery || assetAvailabilityFilter !== "all" || assetScopeFilter !== "all") {
            const clearFilters = element(document, "button", copy("materials.clearFilters"));
            clearFilters.type = "button";
            clearFilters.addEventListener("click", () => {
              assetQuery = "";
              assetAvailabilityFilter = "all";
              assetScopeFilter = "all";
              void loadAssetLibrary();
            });
            page.append(clearFilters);
          }
          const visibleAssets = assetLibrary.filter((entry) => {
            if (assetAvailabilityFilter === "all") return true;
            if (assetAvailabilityFilter === "available") return entry.available === true;
            return entry.available === false;
          }).filter((entry) => assetScopeFilter === "all" || (entry.access_scope?.kind ?? "") === assetScopeFilter);
          if (assetsState === "ready") {
            page.append(element(document, "p", copy("materials.resultCount", { count: visibleAssets.length })));
          }
          if (assetsState === "loading" || assetsState === "idle") {
            page.append(statusMessage(document, copy("status.loading")));
          } else if (assetsState === "failed") {
            page.append(statusMessage(document, copy("materials.empty")));
          } else if (visibleAssets.length === 0) {
            page.append(element(document, "p", copy("materials.empty")));
          } else {
            const grid = element(document, "div");
            grid.className = "asset-grid";
            for (const entry of visibleAssets) {
              const card = element(document, "article");
              card.className = "asset-card";
              const asset = entry.asset ?? {};
              card.append(element(document, "h3", asset.original_name || asset.asset_id || ""));
              card.append(element(document, "p", copy("materials.identity", {
                id: asset.asset_id ?? "",
                version: String(asset.content_hash ?? "").slice(0, 12)
              })));
              card.append(element(document, "p", copy("materials.meta", {
                type: asset.media_type ?? "",
                bytes: asset.byte_len ?? 0
              })));
              card.append(element(document, "p", entry.available
                ? copy("materials.available")
                : copy("materials.unavailable")));
              card.append(element(document, "span", copy(`materials.scope.${entry.access_scope?.kind ?? "workspace"}`)));
              if (entry.access_scope?.kind === "project" && entry.owner_project_id) {
                const owner = projects.find((project) => project.projectId === entry.owner_project_id);
                card.append(element(document, "p", copy("materials.owner", {
                  name: owner?.name ?? entry.owner_project_id
                })));
              }
              const purpose = assetPurposes[asset.asset_id] ?? "editing";
              const purposeSelect = element(document, "select");
              purposeSelect.setAttribute("aria-label", copy("materials.purposeLabel"));
              for (const purposeKey of ["editing", "production"]) {
                const option = element(document, "option", copy(`materials.purpose.${purposeKey}`));
                option.value = purposeKey;
                option.selected = purposeKey === purpose;
                purposeSelect.append(option);
              }
              purposeSelect.addEventListener("change", () => {
                assetPurposes[asset.asset_id] = purposeSelect.value;
                render();
              });
              card.append(purposeSelect);
              const attached = projectAssets.some((projectAsset) =>
                projectAsset.reference?.asset_id === asset.asset_id &&
                projectAsset.reference?.content_hash === asset.content_hash &&
                projectAsset.reference?.purpose === purpose);
              const actionButton = element(document, "button", attached
                ? copy("materials.detach")
                : copy("materials.attach"));
              actionButton.type = "button";
              actionButton.disabled = !attached && !entry.available;
              actionButton.addEventListener("click", () => void toggleAssetReference(asset, attached, purpose));
              card.append(actionButton);
              const detailButton = element(document, "button", copy(assetDetailId === asset.asset_id
                ? "materials.hideDetails"
                : "materials.showDetails"));
              detailButton.type = "button";
              markFocusable(detailButton, `materials.detail.${asset.asset_id}`);
              detailButton.addEventListener("click", () => void toggleAssetDetail(asset));
              card.append(detailButton);
              if (assetDetailId === asset.asset_id) {
                const detail = element(document, "div");
                detail.className = "delivery-detail";
                if (assetDetailState === "loading") {
                  detail.append(statusMessage(document, copy("status.loading")));
                } else if (assetDetailState === "failed") {
                  detail.append(statusMessage(document, copy("materials.detailFailed")));
                } else if (assetDetail) {
                  const representations = assetDetail.representations ?? [];
                  const usages = assetDetail.usages ?? [];
                  const relations = assetDetail.relations ?? [];
                  detail.append(element(document, "p", copy("materials.representations", { count: representations.length })));
                  for (const representation of representations) {
                    detail.append(element(document, "p", copy("materials.representationItem", {
                      id: representation.representation_id ?? "",
                      kind: representation.representation_kind ?? "",
                      type: representation.media_type ?? "",
                      hash: String(representation.content_hash ?? "").slice(0, 12)
                    })));
                  }
                  detail.append(element(document, "p", copy("materials.usages", { count: usages.length })));
                  for (const usage of usages) {
                    detail.append(element(document, "p", copy("materials.usageItem", {
                      id: usage.usage_id ?? "",
                      purpose: usage.purpose ?? "",
                      project: usage.project_id ?? "—",
                      revision: usage.revision_id ?? "—"
                    })));
                  }
                  detail.append(element(document, "p", copy("materials.relations", { count: relations.length })));
                  for (const relation of relations) {
                    detail.append(element(document, "p", copy("materials.relationItem", {
                      id: relation.relation_id ?? "",
                      kind: relation.relation_kind ?? "",
                      target: relation.to_asset_id ?? ""
                    })));
                  }
                }
                card.append(detail);
              }
              grid.append(card);
            }
            page.append(grid);
          }
          for (const state of ["attaching", "attached", "detached", "failed"]) {
            if (assetActionState === state) {
              const key = state === "attaching" ? "materials.attaching"
                : state === "attached" ? "materials.attached"
                  : state === "detached" ? "materials.detached"
                    : "materials.actionFailed";
              page.append(statusMessage(document, copy(key)));
            }
          }
        }
      } else if (activePage === "jobs") {
        page.append(element(document, "h1", copy("jobs.title")));
        page.append(element(document, "p", copy("jobs.subtitle")));
        if (pageProject) page.append(element(document, "p", copy("projects.currentName", { name: pageProject.name })));
        const jobFilters = element(document, "div");
        jobFilters.className = "project-filters";
        jobFilters.setAttribute("aria-label", copy("jobs.filtersLabel"));
        for (const key of ["all", "active", "succeeded", "failed", "cancelled"]) {
          const filterButton = element(document, "button", copy(`jobs.filter.${key}`));
          filterButton.type = "button";
          filterButton.setAttribute("aria-pressed", String(jobFilter === key));
          filterButton.addEventListener("click", () => {
            jobFilter = key;
            render();
          });
          jobFilters.append(filterButton);
        }
        page.append(jobFilters);
        if (jobFilter !== "all") {
          const clearJobFilters = element(document, "button", copy("jobs.clearFilters"));
          clearJobFilters.type = "button";
          clearJobFilters.addEventListener("click", () => {
            jobFilter = "all";
            render();
          });
          page.append(clearJobFilters);
        }
        const visibleJobs = jobs.filter((job) => {
          if (jobFilter === "all") return true;
          if (jobFilter === "active") {
            return ["queued", "running", "verifying", "reconciling", "retry_wait", "input_required", "cancelling"].includes(job.state);
          }
          return job.state === jobFilter;
        });
        if (!context.projectId) {
          page.append(element(document, "p", copy("jobs.chooseProject")));
        } else if (jobsState === "loading" || jobsState === "idle") {
          page.append(statusMessage(document, copy("status.loading")));
        } else if (jobsState === "failed") {
          page.append(statusMessage(document, copy("jobs.empty")));
        } else if (visibleJobs.length === 0) {
          page.append(element(document, "p", copy("jobs.empty")));
        } else {
          const table = element(document, "div");
          table.className = "delivery-table";
          for (const job of visibleJobs) {
            const row = element(document, "article");
            row.className = "delivery-row";
            row.append(element(document, "h3", job.job_id));
            row.append(element(document, "p", copy("jobs.plan", { plan: job.plan_id })));
            row.append(element(document, "span", copy(`jobs.state.${job.state}`)));
            row.append(element(document, "p", copy(`jobs.kind.${job.kind ?? "operation"}`)));
            const progress = job.progress ?? {};
            row.append(element(document, "p", progress.indeterminate
              ? copy("jobs.progressIndeterminate")
              : copy("jobs.progress", {
                completed: progress.completed_nodes ?? 0,
                total: progress.total_nodes ?? 0
              })));
            if (progress.phase) row.append(element(document, "p", copy("jobs.phase", { phase: progress.phase })));
            row.append(element(document, "p", job.terminal_reason ?? ""));
            if (!["succeeded", "failed", "cancelled", "cancelling"].includes(job.state)) {
              const cancelButton = element(document, "button", copy("jobs.cancel"));
              cancelButton.type = "button";
              cancelButton.addEventListener("click", () => void cancelJobAction(job));
              row.append(cancelButton);
            }
            const detailButton = element(document, "button", copy(jobDetailId === job.job_id
              ? "jobs.hideDetails"
              : "jobs.showDetails"));
            detailButton.type = "button";
            markFocusable(detailButton, `jobs.detail.${job.job_id}`);
            detailButton.addEventListener("click", () => void toggleJobDetail(job));
            row.append(detailButton);
            if (jobDetailId === job.job_id) {
              const detail = element(document, "div");
              detail.className = "delivery-detail";
              if (jobDetailState === "loading") {
                detail.append(statusMessage(document, copy("status.loading")));
              } else if (jobDetailState === "failed") {
                detail.append(statusMessage(document, copy("jobs.resultFailed")));
              } else if (jobDetails) {
                const resultJob = jobDetails.job ?? {};
                detail.append(element(document, "p", copy("jobs.jobMeta", {
                  hash: String(resultJob.plan_hash ?? "").slice(0, 12),
                  cancel: copy(resultJob.cancel_requested ? "jobs.yes" : "jobs.no"),
                  value: resultJob.updated_at_ms
                    ? new Date(resultJob.updated_at_ms).toLocaleString(context.locale)
                    : "—"
                })));
                detail.append(element(document, "p", copy("jobs.resultArtifacts", {
                  count: (jobDetails.artifacts ?? []).length
                })));
                for (const view of jobDetails.artifacts ?? []) {
                  const artifact = view.artifact ?? view;
                  detail.append(element(document, "p", copy("jobs.resultArtifact", {
                    id: artifact.artifact_id ?? artifact.artifactId ?? "",
                    kind: artifact.kind ?? "",
                    type: artifact.media_type ?? "",
                    bytes: artifact.byte_len ?? 0,
                    hash: String(artifact.content_hash ?? "").slice(0, 12)
                  })));
                }
                if (jobDetails.import_report) {
                  detail.append(element(document, "p", copy("jobs.resultImportReport")));
                }
              }
              row.append(detail);
            }
            table.append(row);
          }
          page.append(table);
          if (jobCancelState === "cancelling") {
            page.append(statusMessage(document, copy("jobs.cancelling")));
          } else if (jobCancelState === "failed") {
            page.append(statusMessage(document, copy("jobs.cancelFailed")));
          } else if (jobCancelState === "done") {
            const key = jobCancelOutcome && ["requested", "already_cancelled", "already_terminal"].includes(jobCancelOutcome)
              ? `jobs.cancelOutcome.${jobCancelOutcome}`
              : "jobs.cancelFailed";
            page.append(statusMessage(document, copy(key)));
          }
        }
      } else {
        page.append(element(document, "h1", copy("settings.title")));
        page.append(element(document, "p", copy("settings.subtitle")));
        page.append(element(document, "h2", copy("settings.runtime")));
        page.append(element(document, "p", copy("settings.workspace", { id: runtimeWorkspaceId ?? "—" })));
        page.append(element(document, "p", copy("settings.actor", { actor: actorId })));
        page.append(element(document, "h2", copy("settings.language")));
        const language = element(document, "select");
        language.className = "locale-select settings-language";
        language.setAttribute("aria-label", copy("language.label"));
        markFocusable(language, "settings.locale");
        for (const locale of SUPPORTED_LOCALES) {
          const option = element(document, "option", locale);
          option.value = locale;
          option.selected = locale === context.locale;
          language.append(option);
        }
        language.addEventListener("change", () => setLocale(language.value));
        page.append(language);
        page.append(element(document, "p", copy("settings.privacyText")));
        page.append(element(document, "h2", copy("settings.storageTitle")));
        page.append(element(document, "p", copy(storage ? "settings.storageAvailable" : "settings.storageUnavailable")));
        page.append(element(document, "h2", copy("settings.aiTitle")));
        page.append(element(document, "p", copy("settings.aiNotConnected")));
      }
      root.append(header, rail, page);
      restoreFocus(root, activeFocusKey);
      return;
    }

    const projectSelect = element(document, "select");
    projectSelect.className = "project-select";
    markFocusable(projectSelect, "project");
    projectSelect.setAttribute("aria-label", copy("projects.label"));
    const placeholder = element(document, "option", projects.length ? copy("projects.choose") : copy("projects.none"));
    placeholder.value = "";
    projectSelect.append(placeholder);
    for (const project of projects) {
      const option = element(document, "option", project.name);
      option.value = project.projectId;
      option.selected = project.projectId === context.projectId;
      projectSelect.append(option);
    }
    projectSelect.addEventListener("change", () => {
      const project = projects.find((item) => item.projectId === projectSelect.value);
      if (project) switchProject(project);
    });

    const projectbar = element(document, "div");
    projectbar.className = "projectbar";
    projectbar.append(projectSelect);
    const project = projects.find((item) => item.projectId === context.projectId);
    if (status === "ready" && context.projectId) {
      const menuButton = element(document, "button", `${project?.name ?? ""} ▾`);
      menuButton.className = "menu-trigger";
      markFocusable(menuButton, "project.menu");
      menuButton.type = "button";
      menuButton.setAttribute("aria-label", copy("menu.open", { name: project?.name ?? "" }));
      menuButton.setAttribute("aria-expanded", String(projectMenuOpen));
      menuButton.addEventListener("click", () => void toggleProjectMenu());
      projectbar.append(menuButton);
    }
    const revisionText = context.revisionNumber === null
      ? copy("editor.noRevision")
      : copy("editor.revision", { number: context.revisionNumber });
    const revisionBadge = element(document, "span", revisionText);
    revisionBadge.className = "revision-badge";
    projectbar.append(revisionBadge);
    const topSaveKey = saveState === "saving" ? "drafts.saving"
      : saveState === "saved" ? "drafts.savedUnadopted"
        : saveState === "failed" ? "drafts.saveFailed"
          : draftText.length > 0 ? "drafts.unsaved"
            : null;
    if (topSaveKey) {
      const saveBadge = element(document, "span", copy(topSaveKey));
      saveBadge.className = "save-badge";
      projectbar.append(saveBadge);
    }

    const nav = element(document, "nav");
    nav.className = "view-tabs";
    for (const view of VIEWS) {
      const button = element(document, "button", copy(`nav.${view}`));
      button.className = "view-tab";
      markFocusable(button, `view.${view}`);
      button.type = "button";
      button.setAttribute("aria-pressed", String(view === context.view));
      button.addEventListener("click", () => changeView(view));
      nav.append(button);
    }
    projectbar.append(nav);
    const checkTop = element(document, "button", checks?.stale
      ? copy("checks.topButtonStale")
      : copy("checks.topButton", { count: checks?.counts?.total ?? 0 }));
    checkTop.className = "top-action";
    checkTop.type = "button";
    checkTop.addEventListener("click", () => void loadChecks());
    projectbar.append(checkTop);
    const assistantButton = element(document, "button", copy("assistant.open"));
    assistantButton.className = "top-action";
    assistantButton.type = "button";
    markFocusable(assistantButton, "assistant.open");
    assistantButton.addEventListener("click", () => {
      assistantOpen = !assistantOpen;
      render();
      if (!assistantOpen) restoreFocus(root, "assistant.open");
    });
    projectbar.append(assistantButton);

    const editorbody = element(document, "main");
    editorbody.className = "editorbody";
    setBusy(editorbody, isBusy(saveState, candidateState));
    if (status === "loading") {
      const empty = element(document, "section", copy("status.loading"));
      empty.className = "empty-pane";
      editorbody.append(empty);
    } else if (status === "hostMissing") {
      const empty = element(document, "section", copy("status.hostMissing"));
      empty.className = "empty-pane";
      editorbody.append(empty);
    } else if (status === "loadFailed") {
      const empty = element(document, "section");
      empty.className = "empty-pane";
      empty.append(element(document, "p", copy("status.loadFailed")));
      const retry = element(document, "button", copy("status.retry"));
      retry.className = "primary";
      retry.type = "button";
      retry.addEventListener("click", () => void load());
      empty.append(retry);
      editorbody.append(empty);
    } else if (!context.projectId) {
      const empty = element(document, "section", copy("editor.noProject"));
      empty.className = "empty-pane";
      editorbody.append(empty);
    } else {
      const left = element(document, "aside");
      left.className = "leftpane pane";
      const center = element(document, "section");
      center.className = "centerpane mainpane";
      const right = element(document, "aside");
      right.className = "rightpane pane";

      if (projectMenuOpen) {
        const menu = element(document, "section");
        menu.className = "menu-panel";
        menu.append(element(document, "h3", copy("menu.title")));
        menu.append(element(document, "p", revisionText));
        menu.append(element(document, "h4", copy("drafts.label")));
        menu.append(element(document, "p", drafts.length === 0
          ? copy("drafts.none")
          : copy("drafts.count", { count: drafts.length })));
        menu.append(element(document, "h4", copy("menu.versions")));
        if (namedVersions.length === 0) {
          menu.append(element(document, "p", copy("menu.noVersions")));
        } else {
          for (const version of namedVersions) {
            const versionRow = element(document, "p");
            versionRow.append(element(document, "span", copy("menu.versionItem", {
              label: version.label,
              revision: version.revision_id
            })));
            const restoreButton = element(document, "button", copy("menu.restoreCopy"));
            restoreButton.type = "button";
            restoreButton.addEventListener("click", () => void restoreNamedVersion(version));
            versionRow.append(restoreButton);
            menu.append(versionRow);
          }
        }
        const versionInput = element(document, "input");
        versionInput.type = "text";
        versionInput.className = "version-label-input";
        versionInput.placeholder = copy("menu.versionPlaceholder");
        versionInput.setAttribute("aria-label", copy("menu.versionLabel"));
        versionInput.value = versionLabel;
        versionInput.addEventListener("input", () => {
          versionLabel = versionInput.value;
        });
        menu.append(versionInput);
        const saveVersion = element(document, "button", copy("menu.saveVersion"));
        saveVersion.className = "primary";
        saveVersion.type = "button";
        saveVersion.addEventListener("click", () => void saveNamedVersion());
        menu.append(saveVersion);
        const versionStateKey = versionActionState === "saved" ? "menu.versionSaved"
          : versionActionState === "restored" ? "menu.versionRestored"
            : versionActionState === "empty" ? "menu.versionEmpty"
              : versionActionState === "failed" ? "menu.versionFailed"
                : null;
        if (versionStateKey) menu.append(statusMessage(document, copy(versionStateKey)));
        menu.append(element(document, "h4", copy("menu.deliveries")));
        if (deliveriesState === "loading") {
          menu.append(statusMessage(document, copy("menu.deliveriesLoading")));
        } else if (deliveriesState === "failed") {
          menu.append(statusMessage(document, copy("menu.deliveriesUnavailable")));
        } else if (Array.isArray(deliveries)) {
          if (deliveries.length === 0) {
            menu.append(element(document, "p", copy("menu.noDeliveries")));
          } else {
            for (const report of deliveries) {
              menu.append(element(document, "p", copy("menu.deliveryItem", {
                id: report.acceptance_id,
                status: copy(`menu.deliveryStatus.${report.delivery_status}`)
              })));
            }
          }
        }
        menu.append(element(document, "h4", copy("menu.backup")));
        menu.append(element(document, "p", copy("menu.backupHint")));
        const backupButton = element(document, "button", copy("menu.backupCreate"));
        backupButton.type = "button";
        backupButton.addEventListener("click", () => void createProjectBackup());
        menu.append(backupButton);
        const backupInput = element(document, "textarea");
        backupInput.className = "field code-field backup-json";
        backupInput.setAttribute("aria-label", copy("menu.backupLabel"));
        backupInput.value = backupJson;
        backupInput.addEventListener("input", () => {
          backupJson = backupInput.value;
        });
        menu.append(backupInput);
        const restoreBackupButton = element(document, "button", copy("menu.backupRestore"));
        restoreBackupButton.type = "button";
        restoreBackupButton.addEventListener("click", () => void restoreProjectBackup());
        menu.append(restoreBackupButton);
        const backupStateKey = backupState === "exported" ? "menu.backupExported"
          : backupState === "restored" ? "menu.backupRestored"
            : backupState === "invalid" ? "menu.backupInvalid"
              : backupState === "failed" ? "menu.backupFailed"
                : null;
        if (backupStateKey) menu.append(statusMessage(document, copy(backupStateKey)));
        const closeMenu = element(document, "button", copy("menu.close"));
        closeMenu.type = "button";
        markFocusable(closeMenu, "project.menu.close");
        closeMenu.addEventListener("click", () => {
          projectMenuOpen = false;
          render();
          restoreFocus(root, "project.menu");
        });
        menu.append(closeMenu);
        left.append(menu);
      }

      const draftCount = project?.draftSummary?.draft_count;
      left.append(element(document, "h3", copy("drafts.label")));
      left.append(element(document, "p", draftCount === undefined ? copy("drafts.none") : copy("drafts.count", { count: draftCount })));
      if (drafts.length === 0) {
        left.append(element(document, "p", copy("drafts.none")));
      } else {
        for (const draft of drafts) {
          left.append(element(document, "p", copy("drafts.item", { id: draft.draft_id, seq: draft.draft_seq })));
        }
      }
      const draftInput = element(document, "textarea");
      draftInput.className = "field";
      markFocusable(draftInput, "draft.input");
      draftInput.setAttribute("aria-label", copy("drafts.inputLabel"));
      draftInput.placeholder = copy("drafts.placeholder");
      draftInput.value = draftText;
      draftInput.addEventListener("input", () => {
        draftText = draftInput.value;
        writeRecoveryCopy(storage, actorId, context.projectId, {
          text: draftText,
          baseRevisionId: context.revisionId,
          savedAtMs: Date.now()
        });
      });
      left.append(draftInput);
      const saveButton = element(document, "button", copy("drafts.save"));
      saveButton.className = "primary";
      markFocusable(saveButton, "draft.save");
      saveButton.type = "button";
      saveButton.disabled = saveState === "saving" || draftText.trim().length === 0;
      saveButton.addEventListener("click", () => void saveDraftNow());
      left.append(saveButton);
      if (saveState === "saving") left.append(statusMessage(document, copy("drafts.saving")));
      if (saveState === "saved") {
        left.append(statusMessage(document, copy("drafts.saved")));
        left.append(statusMessage(document, copy("drafts.savedUnadopted")));
      }
      if (saveState === "failed") left.append(statusMessage(document, copy("drafts.saveFailed")));
      if (draftStale) left.append(statusMessage(document, copy("drafts.stale")));
      if (recoveredNotice) left.append(statusMessage(document, copy("drafts.recoveryFound")));
      if (recoveredNotice) {
        const discardRecovery = element(document, "button", copy("drafts.discardRecovery"));
        discardRecovery.type = "button";
        discardRecovery.addEventListener("click", () => discardRecoveryCopy());
        left.append(discardRecovery);
      }
      const leftScenes = revision?.composition?.scenes ?? [];
      left.append(element(document, "h3", copy("sceneList.title")));
      if (leftScenes.length === 0) {
        left.append(element(document, "p", copy("stage.noScenes")));
      } else {
        for (const scene of leftScenes) {
          const sceneItem = element(document, "button", scene.id);
          sceneItem.type = "button";
          sceneItem.className = "scene-list-item";
          markFocusable(sceneItem, `scene.list.${scene.id}`);
          sceneItem.setAttribute("aria-pressed", String(
            context.selection.kind === "scene" && context.selection.sceneId === scene.id
          ));
          sceneItem.addEventListener("click", () => {
            context = selectContext(context, { kind: "scene", sceneId: scene.id });
            render();
          });
          sceneItem.append(element(document, "span", copy("stage.sceneCardMeta", {
            layers: scene.layers?.length ?? 0,
            duration: scene.duration?.kind === "fixed"
              ? durationSeconds(scene.duration.duration).toFixed(1)
              : "—"
          })));
          left.append(sceneItem);
        }
      }
      const addScene = element(document, "button", copy("sceneList.add"));
      addScene.type = "button";
      addScene.addEventListener("click", () => void previewAddScene());
      left.append(addScene);
      const targetScene = leftScenes.find((scene) => scene.id === context.selection.sceneId) ?? leftScenes[0] ?? null;
      if (targetScene) {
        const newText = element(document, "input");
        newText.type = "text";
        newText.className = "field";
        newText.placeholder = copy("sceneList.newTextPlaceholder");
        newText.setAttribute("aria-label", copy("sceneList.newTextLabel"));
        newText.value = newLayerText;
        newText.addEventListener("input", () => {
          newLayerText = newText.value;
        });
        left.append(newText);
        const addTextLayer = element(document, "button", copy("sceneList.addTextLayer"));
        addTextLayer.type = "button";
        addTextLayer.addEventListener("click", () => void previewAddLayer(targetScene.id));
        left.append(addTextLayer);
        const addRectLayer = element(document, "button", copy("sceneList.addRectLayer"));
        addRectLayer.type = "button";
        addRectLayer.addEventListener("click", () => void previewAddRectLayer(targetScene.id));
        left.append(addRectLayer);
        const removeScene = element(document, "button", copy("sceneList.remove"));
        removeScene.type = "button";
        removeScene.addEventListener("click", () => void previewRemoveScene(targetScene.id));
        left.append(removeScene);
        const attachedImage = projectAssets.find((entry) =>
          entry.available !== false && entry.reference?.asset_id && entry.reference?.content_hash
        );
        if (attachedImage) {
          const addImageLayer = element(document, "button", copy("sceneList.addImageLayer"));
          addImageLayer.type = "button";
          addImageLayer.addEventListener("click", () => void previewAddImageLayer(targetScene.id, attachedImage.reference));
          left.append(addImageLayer);
        }
      }

      const stageToolbar = element(document, "div");
      stageToolbar.className = "previewtoolbar";
      stageToolbar.append(element(document, "span", copy(`panel.${context.view}`)), element(document, "span", copy("stage.preview")));
      center.append(stageToolbar);
      const stage = element(document, "div");
      stage.className = "stage";
      const canvas = element(document, "div");
      canvas.className = "canvas";
      const canvasSpec = revision?.composition?.canvas ?? {};
      if (Number(canvasSpec.width) > 0 && Number(canvasSpec.height) > 0) {
        canvas.setAttribute("style", `aspect-ratio:${canvasSpec.width}/${canvasSpec.height};`);
      }
      const selected = selectionLabelKey(context.selection);
      const scenes = revision?.composition?.scenes ?? [];
      const selectedScene = scenes.find((scene) =>
        scene.id === (context.selection.sceneId ?? (context.selection.kind === "scene" ? context.selection.sceneId : null))
      ) ?? scenes[0] ?? null;
      const previewLayers = element(document, "div");
      previewLayers.className = "preview-layers";
      for (const layer of (selectedScene?.layers ?? []).slice(0, 6)) {
        const kind = layer.content?.kind ?? "rect";
        const layerNode = element(document, "button");
        layerNode.type = "button";
        layerNode.className = `preview-layer ${kind}`;
        layerNode.setAttribute("aria-pressed", String(context.selection.kind === "object" && context.selection.objectId === layer.id));
        layerNode.addEventListener("click", () => {
          if (!selectedScene) return;
          context = selectContext(context, { kind: "object", sceneId: selectedScene.id, objectId: layer.id });
          render();
        });
        const layerOpacity = Number.isFinite(layer.opacity) ? layer.opacity : 1;
        const color = layer.content?.color;
        const hasColor = color && [color.r, color.g, color.b, color.a].every(Number.isFinite);
        const colorCss = hasColor
          ? `rgba(${color.r}, ${color.g}, ${color.b}, ${(color.a / 255).toFixed(3)})`
          : "";
        const transform = layer.transform ?? {};
        const transformX = Number.isFinite(transform.x) ? transform.x : 0;
        const transformY = Number.isFinite(transform.y) ? transform.y : 0;
        const scaleX = Number.isFinite(transform.scale_x) ? transform.scale_x : 1;
        const scaleY = Number.isFinite(transform.scale_y) ? transform.scale_y : 1;
        const rotation = Number.isFinite(transform.rotation_deg) ? transform.rotation_deg : 0;
        const transformCss = `translate(${transformX}px, ${transformY}px) scale(${scaleX}, ${scaleY}) rotate(${rotation}deg)`;
        if (kind === "text") {
          layerNode.textContent = layer.content?.text ?? "";
          const styleParts = [`opacity:${layerOpacity}`, `transform:${transformCss}`];
          if (hasColor) {
            const fontSize = Math.min(42, Math.max(14, (layer.content?.font_size ?? 32) / 2.4));
            styleParts.push(`color:${colorCss}`, `font-size:${fontSize}px`);
          }
          layerNode.setAttribute("style", styleParts.join(";"));
        } else if (kind === "image") {
          layerNode.textContent = copy("stage.imageLayer", { id: layer.content?.asset?.asset_id ?? "" });
          layerNode.setAttribute("style", `opacity:${layerOpacity};transform:${transformCss}`);
        } else {
          layerNode.textContent = "";
          layerNode.setAttribute("aria-label", copy("stage.shapeLayer"));
          const width = Math.min(560, Math.max(32, (Number(layer.content?.width) || 200) / 3));
          const height = Math.min(320, Math.max(18, (Number(layer.content?.height) || 120) / 3));
          const radius = Math.min(36, Math.max(0, Number(layer.content?.corner_radius) || 0));
          const styleParts = [
            `width:${width}px`,
            `height:${height}px`,
            `border-radius:${radius}px`,
            `opacity:${layerOpacity}`,
            `transform:${transformCss}`
          ];
          if (hasColor) styleParts.push(`background:${colorCss}`, `border-color:${colorCss}`);
          layerNode.setAttribute("style", styleParts.join(";"));
        }
        previewLayers.append(layerNode);
      }
      canvas.append(
        element(document, "h2", copy(`panel.${context.view}`)),
        element(document, "p", copy(selected.key, { id: selected.id })),
        element(document, "p", revisionText),
        element(document, "p", selectedScene
          ? copy("stage.sceneMeta", { layers: selectedScene.layers?.length ?? 0 })
          : copy("stage.noScenes")),
        previewLayers
      );
      stage.append(canvas);
      center.append(stage);
      const transport = element(document, "div");
      transport.className = "transport";
      const totalMs = scenes.reduce((sum, scene) => sum + (
        scene.duration?.kind === "fixed" ? durationSeconds(scene.duration.duration) * 1000 : 0
      ), 0);
      const playheadMs = totalMs > 0 ? Math.min(context.playheadMs, totalMs) : 0;
      const timecode = element(document, "span", copy("stage.timecode", {
        current: (playheadMs / 1000).toFixed(1),
        total: (totalMs / 1000).toFixed(1)
      }));
      transport.append(timecode, element(document, "span", copy("stage.canvasSize", {
        width: canvasSpec.width ?? "—",
        height: canvasSpec.height ?? "—"
      })));
      const playButton = element(document, "button", isPlaying ? "⏸" : "▶");
      playButton.type = "button";
      markFocusable(playButton, "stage.play");
      playButton.setAttribute("aria-label", copy(isPlaying ? "stage.pause" : "stage.play"));
      playButton.disabled = totalMs <= 0;
      playButton.addEventListener("click", () => togglePlayback());
      transport.append(playButton);
      let scrub = null;
      const currentSceneIndex = scenes.findIndex((scene) => scene.id === selectedScene?.id);
      const previousScene = element(document, "button", "◀");
      previousScene.type = "button";
      markFocusable(previousScene, "stage.prevScene");
      previousScene.setAttribute("aria-label", copy("stage.prevScene"));
      previousScene.disabled = currentSceneIndex <= 0;
      previousScene.addEventListener("click", () => {
        if (currentSceneIndex <= 0) return;
        context = selectContext(context, { kind: "scene", sceneId: scenes[currentSceneIndex - 1].id });
        render();
      });
      const nextScene = element(document, "button", "▶");
      nextScene.type = "button";
      markFocusable(nextScene, "stage.nextScene");
      nextScene.setAttribute("aria-label", copy("stage.nextScene"));
      nextScene.disabled = currentSceneIndex < 0 || currentSceneIndex >= scenes.length - 1;
      nextScene.addEventListener("click", () => {
        if (currentSceneIndex < 0 || currentSceneIndex >= scenes.length - 1) return;
        context = selectContext(context, { kind: "scene", sceneId: scenes[currentSceneIndex + 1].id });
        render();
      });
      transport.append(previousScene, nextScene);
      if (totalMs > 0) {
        scrub = element(document, "input");
        scrub.type = "range";
        scrub.className = "scrub";
        markFocusable(scrub, "stage.scrub");
        scrub.min = "0";
        scrub.max = String(totalMs / 1000);
        scrub.step = "0.1";
        scrub.value = String(playheadMs / 1000);
        scrub.setAttribute("aria-label", copy("stage.playhead"));
        scrub.addEventListener("input", () => {
          const raw = Number(scrub.value);
          if (!Number.isFinite(raw)) return;
          const next = Math.max(0, Math.min(totalMs, raw * 1000));
          context = setPlayheadContext(context, next);
          timecode.textContent = copy("stage.timecode", {
            current: (next / 1000).toFixed(1),
            total: (totalMs / 1000).toFixed(1)
          });
        });
        transport.append(scrub);
      }
      playbackRefs = { totalMs, timecode, scrub, playButton };
      center.append(transport);
      const storyboard = element(document, "div");
      storyboard.className = "storyboard";
      const storyHeader = element(document, "div");
      storyHeader.className = "story-header";
      storyHeader.append(element(document, "span", copy("storyboard.title")), element(document, "span", copy("storyboard.selected")));
      const cards = element(document, "div");
      cards.className = "cards";
      if (scenes.length === 0) {
        cards.append(element(document, "span", copy("stage.noScenes")));
      } else {
        for (const scene of scenes) {
          const sceneCard = element(document, "button", scene.id);
          sceneCard.className = `scene${selectedScene?.id === scene.id ? " active" : ""}`;
          sceneCard.type = "button";
          markFocusable(sceneCard, `storyboard.${scene.id}`);
          sceneCard.setAttribute("aria-pressed", String(selectedScene?.id === scene.id));
          sceneCard.append(element(document, "span", copy("stage.sceneCardMeta", {
            layers: scene.layers?.length ?? 0,
            duration: scene.duration?.kind === "fixed"
              ? durationSeconds(scene.duration.duration).toFixed(1)
              : "—"
          })));
          sceneCard.addEventListener("click", () => {
            context = selectContext(context, { kind: "scene", sceneId: scene.id });
            render();
          });
          cards.append(sceneCard);
        }
      }
      storyboard.append(storyHeader, cards);
      center.append(storyboard);
      const timeline = element(document, "div");
      timeline.className = "timeline";
      const timelineHead = element(document, "div");
      timelineHead.className = "timeline-head";
      timelineHead.append(element(document, "span", copy("timeline.title")), element(document, "span", copy("timeline.sequence")));
      const tracksLabel = element(document, "div");
      tracksLabel.className = "tracks-label";
      for (const key of ["timeline.visual", "timeline.audio", "timeline.caption"]) {
        tracksLabel.append(element(document, "span", copy(key)));
      }
      const tracks = element(document, "div");
      tracks.className = "tracks";
      const layers = selectedScene?.layers ?? [];
      for (let index = 0; index < 3; index += 1) {
        const layer = layers[index];
        if (layer) {
          const clip = element(document, "button", layer.id);
          clip.type = "button";
          clip.className = "track-clip";
          clip.setAttribute("aria-pressed", String(context.selection.kind === "object" && context.selection.objectId === layer.id));
          clip.addEventListener("click", () => {
            context = selectContext(context, { kind: "object", sceneId: selectedScene.id, objectId: layer.id });
            render();
          });
          tracks.append(clip);
        } else {
          tracks.append(element(document, "div", copy("timeline.empty")));
        }
      }
      timeline.append(timelineHead, tracksLabel, tracks);
      center.append(timeline);
      center.append(element(document, "p", copy("stage.note")));
      if (interactionError) center.append(statusMessage(document, copy(interactionError)));

      right.append(element(document, "h2", copy(`panel.${context.view}`)));
      if (context.view === "brief") {
        right.append(element(document, "h3", copy("inspector.videoSettings")));
        const goal = project?.goal ?? null;
        if (goal) {
          right.append(element(document, "p", copy("inspector.goalTitle", { title: goal.title ?? "" })));
          if (goal.description) right.append(element(document, "p", copy("inspector.goalDescription", { description: goal.description })));
          if (goal.target_fps) {
            const fps = goal.target_fps.den ? goal.target_fps.num / goal.target_fps.den : goal.target_fps.num;
            right.append(element(document, "p", copy("inspector.goalFps", { fps })));
          }
          if (goal.target_width && goal.target_height) {
            right.append(element(document, "p", copy("inspector.goalDimensions", {
              width: goal.target_width,
              height: goal.target_height
            })));
          }
        } else {
          right.append(element(document, "p", copy("inspector.noGoal")));
        }
      }
      if (context.view === "animation") {
        right.append(element(document, "h3", copy("inspector.objectProperties")));
        const selectedLayer = (selectedScene?.layers ?? []).find((layer) => layer.id === context.selection.objectId) ?? null;
        if (selectedLayer) {
          const transform = selectedLayer.transform ?? {};
          right.append(element(document, "p", copy("inspector.objectId", { id: selectedLayer.id })));
          right.append(element(document, "p", copy("inspector.objectKind", {
            kind: copy(`inspector.layerKind.${selectedLayer.content?.kind ?? "rect"}`)
          })));
          right.append(element(document, "p", copy("inspector.objectOpacity", { opacity: selectedLayer.opacity ?? 1 })));
          right.append(element(document, "p", copy("inspector.objectTransform", {
            x: transform.x ?? 0,
            y: transform.y ?? 0,
            sx: transform.scale_x ?? 1,
            sy: transform.scale_y ?? 1,
            rotation: transform.rotation_deg ?? 0
          })));
          if (candidateOpacityLayerId !== selectedLayer.id) {
            candidateOpacity = String(selectedLayer.opacity ?? 1);
            candidateOpacityLayerId = selectedLayer.id;
          }
          const opacityInput = element(document, "input");
          opacityInput.type = "number";
          opacityInput.min = "0";
          opacityInput.max = "1";
          opacityInput.step = "0.05";
          opacityInput.className = "field";
          opacityInput.setAttribute("aria-label", copy("inspector.opacityLabel"));
          markFocusable(opacityInput, "inspector.opacity");
          opacityInput.value = candidateOpacity;
          opacityInput.addEventListener("input", () => {
            candidateOpacity = opacityInput.value;
          });
          right.append(opacityInput);
          const opacityPreview = element(document, "button", copy("inspector.previewOpacity"));
          opacityPreview.type = "button";
          opacityPreview.addEventListener("click", () => void previewLayerOpacity(selectedScene.id, selectedLayer.id));
          right.append(opacityPreview);
          if (candidatePreview && candidatePreviewKind === "layer-opacity") {
            right.append(element(document, "p", copy("inspector.opacityDiff", {
              from: selectedLayer.opacity ?? 1,
              to: Number(candidateOpacity)
            })));
          }
          if (candidateTransformLayerId !== selectedLayer.id) {
            const currentTransform = selectedLayer.transform ?? {};
            candidateTransform = {
              x: String(currentTransform.x ?? 0),
              y: String(currentTransform.y ?? 0),
              scaleX: String(currentTransform.scale_x ?? 1),
              scaleY: String(currentTransform.scale_y ?? 1),
              rotation: String(currentTransform.rotation_deg ?? 0)
            };
            candidateTransformLayerId = selectedLayer.id;
          }
          right.append(element(document, "h3", copy("inspector.transformEdit")));
          const transformFields = element(document, "div");
          transformFields.className = "transform-fields";
          for (const field of ["x", "y", "scaleX", "scaleY", "rotation"]) {
            const label = element(document, "label");
            label.append(element(document, "span", copy(`inspector.transformField.${field}`)));
            const fieldInput = element(document, "input");
            fieldInput.type = "number";
            fieldInput.step = field === "rotation" ? "1" : "0.1";
            fieldInput.className = "field";
            fieldInput.setAttribute("aria-label", copy(`inspector.transformField.${field}`));
            markFocusable(fieldInput, `inspector.transform.${field}`);
            fieldInput.value = candidateTransform[field];
            fieldInput.addEventListener("input", () => {
              candidateTransform[field] = fieldInput.value;
            });
            label.append(fieldInput);
            transformFields.append(label);
          }
          right.append(transformFields);
          const transformPreview = element(document, "button", copy("inspector.previewTransform"));
          transformPreview.type = "button";
          transformPreview.addEventListener("click", () => void previewLayerTransform(selectedScene.id, selectedLayer.id));
          right.append(transformPreview);
          if (candidatePreview && candidatePreviewKind === "layer-transform") {
            right.append(element(document, "p", copy("inspector.transformDiff", {
              from: transformSummary(selectedLayer.transform ?? {}),
              to: transformSummary({
                x: Number(candidateTransform.x),
                y: Number(candidateTransform.y),
                scale_x: Number(candidateTransform.scaleX),
                scale_y: Number(candidateTransform.scaleY),
                rotation_deg: Number(candidateTransform.rotation)
              })
            })));
          }
          const removeLayer = element(document, "button", copy("inspector.removeLayer"));
          removeLayer.type = "button";
          removeLayer.addEventListener("click", () => void previewRemoveLayer(selectedScene.id, selectedLayer.id));
          right.append(removeLayer);
        } else {
          right.append(element(document, "p", copy("inspector.noObject")));
        }
      }
      if (context.view === "timeline") {
        right.append(element(document, "h3", copy("inspector.timelineTracks")));
        const composition = revision?.composition;
        const primary = composition?.primary_scene_track;
        if (primary) {
          right.append(element(document, "p", copy("inspector.primaryTrack", { id: primary.id })));
          const placement = primary.placement ?? {};
          if (placement.mode === "sequential") {
            const refs = placement.ordered_refs ?? [];
            right.append(element(document, "p", copy("inspector.placement.sequential", {
              count: refs.length,
              scenes: refs.join(", ")
            })));
          } else if (placement.mode === "free") {
            right.append(element(document, "p", copy("inspector.placement.free", {
              count: (placement.explicit_placements ?? []).length
            })));
          }
        }
        const tracks = composition?.tracks ?? [];
        if (tracks.length === 0) {
          right.append(element(document, "p", copy("inspector.noTracks")));
        } else {
          for (const track of tracks) {
            right.append(element(document, "p", copy("inspector.trackItem", {
              id: track.id,
              kind: copy(`inspector.trackKind.${track.kind}`),
              items: (track.items ?? []).length,
              flags: copy("inspector.trackFlags", { muted: track.muted ?? false, locked: track.locked ?? false })
            })));
          }
        }
      }
      const selectedFixedDuration = selectedScene?.duration?.kind === "fixed" ? selectedScene.duration.duration : null;
      if (selectedScene && context.selection.kind === "scene" && selectedFixedDuration) {
        if (candidateDurationSceneId !== selectedScene.id) {
          candidateDuration = String(durationSeconds(selectedFixedDuration));
          candidateDurationSceneId = selectedScene.id;
        }
        right.append(element(document, "h3", copy("inspector.sceneDuration")));
        right.append(element(document, "p", copy("inspector.durationHint")));
        const durationInput = element(document, "input");
        durationInput.type = "number";
        durationInput.min = "0.1";
        durationInput.step = "0.1";
        durationInput.className = "field";
        durationInput.setAttribute("aria-label", copy("inspector.durationLabel"));
        markFocusable(durationInput, "inspector.duration");
        durationInput.value = candidateDuration;
        durationInput.addEventListener("input", () => {
          candidateDuration = durationInput.value;
        });
        right.append(durationInput);
        const durationPreview = element(document, "button", copy("inspector.previewDuration"));
        durationPreview.className = "primary";
        durationPreview.type = "button";
        markFocusable(durationPreview, "inspector.previewDuration");
        durationPreview.addEventListener("click", () => void previewSceneDuration(selectedScene));
        right.append(durationPreview);
        if (candidatePreview && candidatePreviewKind === "scene-duration") {
          right.append(element(document, "p", copy("inspector.durationDiff", {
            from: durationSeconds(selectedFixedDuration),
            to: Number(candidateDuration)
          })));
        }
      }
      const selectedTextLayer = (selectedScene?.layers ?? []).find((layer) =>
        layer.id === context.selection.objectId && layer.content?.kind === "text"
      ) ?? null;
      if (selectedTextLayer) {
        const targetKey = `${selectedScene.id}:${selectedTextLayer.id}`;
        if (candidateTextTargetKey !== targetKey) {
          candidateText = selectedTextLayer.content?.text ?? "";
          candidateTextTargetKey = targetKey;
        }
        right.append(element(document, "h3", copy("inspector.textTitle")));
        right.append(element(document, "p", copy("inspector.textHint")));
        const textInput = element(document, "textarea");
        textInput.className = "field inspector-text";
        markFocusable(textInput, "inspector.text");
        textInput.setAttribute("aria-label", copy("inspector.textLabel"));
        textInput.value = candidateText;
        textInput.addEventListener("input", () => {
          candidateText = textInput.value;
        });
        right.append(textInput);
        const replacementInput = element(document, "textarea");
        replacementInput.className = "field inspector-text";
        replacementInput.setAttribute("aria-label", copy("inspector.replacementLabel"));
        replacementInput.placeholder = copy("inspector.replacementPlaceholder");
        replacementInput.value = inspectorReplacement;
        replacementInput.addEventListener("input", () => {
          inspectorReplacement = replacementInput.value;
        });
        right.append(replacementInput);
        const replaceSelectionButton = element(document, "button", copy("inspector.replaceSelection"));
        replaceSelectionButton.type = "button";
        replaceSelectionButton.addEventListener("click", () => replaceInspectorSelection(textInput));
        right.append(replaceSelectionButton);
        right.append(element(document, "p", copy("inspector.selectionHint")));
        const textPreview = element(document, "button", copy("inspector.previewText"));
        textPreview.className = "primary";
        textPreview.type = "button";
        markFocusable(textPreview, "inspector.previewText");
        textPreview.addEventListener("click", () => void previewTextRewrite(selectedScene.id, selectedTextLayer.id));
        right.append(textPreview);
        if (candidatePreview && candidatePreviewKind === "text") {
          const diff = element(document, "div");
          diff.className = "diff-panel";
          diff.append(element(document, "h4", copy("inspector.diffTitle")));
          const original = element(document, "del", selectedTextLayer.content?.text ?? "");
          const proposed = element(document, "ins", candidateText);
          diff.append(element(document, "p", copy("inspector.original")), original);
          diff.append(element(document, "p", copy("inspector.proposed")), proposed);
          right.append(diff);
        }
      }
      right.append(element(document, "h3", copy("candidates.advanced")));
      const candidateInput = element(document, "textarea");
      candidateInput.className = "field code-field";
      markFocusable(candidateInput, "candidate.input");
      candidateInput.setAttribute("aria-label", copy("candidates.commandsLabel"));
      candidateInput.placeholder = copy("candidates.commandsLabel");
      candidateInput.value = candidateCommandsJson;
      candidateInput.addEventListener("input", () => {
        candidateCommandsJson = candidateInput.value;
      });
      right.append(candidateInput);
      const previewButton = element(document, "button", copy("candidates.preview"));
      previewButton.type = "button";
      markFocusable(previewButton, "candidate.preview");
      previewButton.addEventListener("click", () => void previewCandidate());
      right.append(previewButton);
      if (candidatePreview) {
        right.append(element(document, "p", copy("candidates.changed", {
          count: candidatePreview.changed_objects?.length ?? 0
        })));
        const adoptButton = element(document, "button", copy("candidates.adopt"));
        adoptButton.className = "primary";
        markFocusable(adoptButton, "candidate.adopt");
        adoptButton.type = "button";
        adoptButton.addEventListener("click", () => void adoptCandidate());
        const cancelButton = element(document, "button", copy("candidates.cancel"));
        markFocusable(cancelButton, "candidate.cancel");
        cancelButton.type = "button";
        cancelButton.addEventListener("click", () => void dismissCandidate());
        right.append(adoptButton, cancelButton);
      }
      for (const state of ["adopting", "adopted", "dismissed", "failed"]) {
        if (candidateState === state) right.append(statusMessage(document, copy(`candidates.${state}`)));
      }

      const checkButton = element(document, "button", copy("checks.refresh"));
      markFocusable(checkButton, "checks.refresh");
      checkButton.type = "button";
      checkButton.addEventListener("click", () => void loadChecks());
      right.append(element(document, "h3", copy("checks.label")), checkButton);
      if (checks === null) {
        right.append(statusMessage(document, copy("checks.notRun")));
      } else if (checks.stale) {
        right.append(statusMessage(document, copy("checks.stale")));
      } else if (checks.passed) {
        right.append(statusMessage(document, copy("checks.passed")));
      } else {
        right.append(statusMessage(document, copy("checks.blocked")));
        right.append(element(document, "p", copy("checks.count", { count: checks.counts?.total ?? 0 })));
        if (checks.counts) {
          right.append(element(document, "p", copy("checks.countsDetail", {
            error: checks.counts.error ?? 0,
            warning: checks.counts.warning ?? 0,
            info: checks.counts.info ?? 0,
            blocking: checks.counts.blocking ?? 0
          })));
        }
      }
      const issueList = checks ? [...(checks.issues ?? []), ...(checks.draft_issues ?? [])] : [];
      if (issueList.length > 0) {
        right.append(element(document, "h3", copy("checks.issuesTitle")));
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
          locateButton.addEventListener("click", () => locateIssue(issue));
          row.append(locateButton);
          const recheckButton = element(document, "button", copy("checks.recheck"));
          markFocusable(recheckButton, `check.recheck.${issue.issue_id}`);
          recheckButton.type = "button";
          recheckButton.addEventListener("click", () => void revalidateIssue(issue));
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
          right.append(row);
        }
      }
      if (checkDetail) {
        right.append(statusMessage(document, copy("checks.detail", {
          disposition: copy(`checks.disposition.${checkDetail.disposition}`)
        })));
      }

      const exportButton = element(document, "button", copy("export.prepare"));
      exportButton.className = "primary";
      markFocusable(exportButton, "export.prepare");
      exportButton.type = "button";
      exportButton.addEventListener("click", () => void prepareExport());
      right.append(element(document, "h3", copy("export.label")), exportButton);
      if (exportPrepared) {
        if (exportPrepared.draft_count > 0) {
          right.append(statusMessage(document, copy("export.draftWarning", { count: exportPrepared.draft_count })));
          const saveDrafts = element(document, "button", copy("export.reviewDrafts"));
          saveDrafts.type = "button";
          saveDrafts.addEventListener("click", () => {
            exportPrepared = null;
            render();
            const draftField = root.querySelectorAll("[data-focus-key]")
              .find((node) => getFocusKey(node) === "draft.input");
            restoreFocus(root, "draft.input");
            if (draftField && typeof draftField.scrollIntoView === "function") {
              draftField.scrollIntoView({ block: "center" });
            }
          });
          right.append(saveDrafts);
        }
        const continueButton = element(document, "button", copy("export.continueAdopted"));
        continueButton.className = "primary";
        markFocusable(continueButton, "export.continue");
        continueButton.type = "button";
        continueButton.addEventListener("click", () => void confirmExport());
        right.append(continueButton);
      }
      if (exportBound) {
        right.append(statusMessage(document, copy("export.bound", { number: exportBound.revision_number })));
      }

      if (assistantOpen) {
        const drawer = element(document, "aside");
        drawer.className = "assistant-drawer";
        drawer.append(element(document, "h2", copy("assistant.title")));
        drawer.append(element(document, "p", copy("assistant.unavailable")));
        drawer.append(element(document, "p", copy("assistant.selection", {
          selection: copy(selected.key, { id: selected.id })
        })));
        const manual = element(document, "button", copy("assistant.manual"));
        manual.className = "primary";
        manual.type = "button";
        manual.addEventListener("click", () => {
          assistantOpen = false;
          render();
          restoreFocus(root, "inspector.text");
        });
        const closeAssistant = element(document, "button", copy("assistant.close"));
        closeAssistant.type = "button";
        closeAssistant.addEventListener("click", () => {
          assistantOpen = false;
          render();
          restoreFocus(root, "assistant.open");
        });
        drawer.append(manual, closeAssistant);
        editorbody.append(left, center, right, drawer);
      } else {
        editorbody.append(left, center, right);
      }
    }
    root.append(header, rail, projectbar, editorbody);
    restoreFocus(root, activeFocusKey);
  }

  async function load() {
    const generation = context.generation + 1;
    context = { ...context, generation };
    status = "loading";
    render();
    try {
      createHostBridge(bridge);
    } catch {
      status = "hostMissing";
      render();
      return;
    }
    try {
      const loaded = await loadWorkbench(bridge, actorId);
      if (!isCurrentResponse(context, generation)) return;
      projects = [...loaded];
      status = "ready";
      render();
    } catch {
      if (!isCurrentResponse(context, generation)) return;
      status = "loadFailed";
      render();
    }
  }

  function changeView(view) {
    context = switchViewContext(context, view);
    render();
  }

  function select(selection) {
    context = selectContext(context, selection);
    render();
  }

  function locateIssue(issue) {
    const selection = selectionForCheckTarget(issue?.target);
    if (!selection) {
      interactionError = "checks.locateUnsupported";
      render();
      return;
    }
    interactionError = null;
    select(selection);
  }

  function switchProject(project) {
    context = switchProjectContext(context, project);
    checks = null;
    checkDetail = null;
    exportPrepared = null;
    exportBound = null;
    interactionError = null;
    drafts = [];
    draftText = "";
    saveState = "idle";
    recoveredNotice = false;
    draftStale = false;
    candidateCommandsJson = "";
    candidatePreview = null;
    candidateState = "idle";
    projectMenuOpen = false;
    namedVersions = [];
    versionLabel = "";
    versionActionState = "idle";
    backupJson = "";
    backupState = "idle";
    revision = null;
    deliveries = null;
    deliveriesState = "idle";
    deliveryScope = "project";
    deliveryStatusFilter = "all";
    allDeliveries = [];
    allDeliveriesState = "idle";
    deliveryDetailsOpenId = null;
    deliveryReviewNotes = {};
    deliveryReviewState = "idle";
    deliveryReviewAcceptanceId = null;
    assetLibrary = [];
    assetsState = "idle";
    assetQuery = "";
    assetAvailabilityFilter = "all";
    assetScopeFilter = "all";
    assetPurposes = {};
    assetDetailId = null;
    assetDetail = null;
    assetDetailState = "idle";
    jobs = [];
    jobsState = "idle";
    jobFilter = "all";
    jobCancelState = "idle";
    jobCancelOutcome = null;
    jobDetailId = null;
    jobDetails = null;
    jobDetailState = "idle";
    projectActionState = "idle";
    renameProjectId = null;
    renameProjectValue = "";
    projectStateFilter = "all";
    projectDraftsOnly = false;
    assistantOpen = false;
    newLayerText = "";
    if (playbackTimer !== null) {
      clearInterval(playbackTimer);
      playbackTimer = null;
    }
    isPlaying = false;
    playbackRefs = null;
    projectAssets = [];
    assetActionState = "idle";
    render();
    void loadDrafts();
    void loadNamedVersions();
    void loadDeliveries();
    void loadRevision();
    void loadProjectAssets();
  }

  async function loadRevision() {
    if (!context.projectId || !context.revisionId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const loaded = await bridge.getRevision({ revisionId: context.revisionId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      revision = loaded;
      render();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) {
        revision = null;
      }
    }
  }

  async function loadNamedVersions() {
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const loaded = await bridge.listNamedVersions({ projectId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      namedVersions = Array.isArray(loaded) ? loaded : [];
      render();
    } catch {
      // Leave the localized empty state; the project menu remains usable.
    }
  }

  async function saveNamedVersion() {
    if (!context.projectId || !bridge) return;
    const label = versionLabel.trim();
    if (!label) {
      versionActionState = "empty";
      render();
      return;
    }
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      await bridge.nameRevision({
        actorId,
        projectId,
        revisionId: context.revisionId,
        label
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      versionActionState = "saved";
      versionLabel = "";
      await loadNamedVersions();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) versionActionState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function restoreNamedVersion(version) {
    if (!context.projectId || !bridge || !version) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      await bridge.restoreNamedVersion({
        actorId,
        projectId,
        versionId: version.version_id
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      versionActionState = "restored";
      await reloadProjects();
      await loadNamedVersions();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) versionActionState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function createProjectBackup() {
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    try {
      const backup = await bridge.createProjectBackup({
        actorId,
        projectId,
        selectedDraftIds: []
      });
      backupJson = JSON.stringify(backup, null, 2);
      backupState = "exported";
    } catch {
      backupState = "failed";
    }
    render();
  }

  async function restoreProjectBackup() {
    if (!bridge) return;
    try {
      const backup = JSON.parse(backupJson);
      await bridge.restoreProjectBackup({ actorId, backup });
      backupState = "restored";
      backupJson = "";
      await reloadProjects();
      await loadNamedVersions();
    } catch (error) {
      backupState = error instanceof SyntaxError ? "invalid" : "failed";
    }
    render();
  }

  async function toggleProjectMenu() {
    projectMenuOpen = !projectMenuOpen;
    if (projectMenuOpen) {
      await Promise.all([loadNamedVersions(), loadDeliveries()]);
    }
    else render();
  }

  async function loadDeliveries() {
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    deliveriesState = "loading";
    render();
    try {
      const loaded = await bridge.listProjectDeliveries({ projectId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      deliveries = Array.isArray(loaded) ? loaded : [];
      deliveriesState = "ready";
    } catch {
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      deliveries = null;
      deliveriesState = "failed";
    }
    render();
  }

  async function loadAllDeliveries() {
    if (!bridge) return;
    allDeliveriesState = "loading";
    render();
    try {
      const targetProjects = projects.length > 0 ? projects : await loadWorkbench(bridge, actorId);
      const results = await Promise.all(targetProjects.map(async (project) => ({
        project,
        reports: await bridge.listProjectDeliveries({ projectId: project.projectId })
      })));
      allDeliveries = results.flatMap(({ project, reports }) =>
        (Array.isArray(reports) ? reports : []).map((report) => ({ project, report }))
      );
      allDeliveriesState = "ready";
    } catch {
      allDeliveries = [];
      allDeliveriesState = "failed";
    }
    render();
  }

  async function reviewDelivery(report, decision) {
    if (!bridge || !report?.job_id) return;
    const acceptanceId = report.acceptance_id;
    deliveryReviewAcceptanceId = acceptanceId;
    deliveryReviewState = "saving";
    render();
    try {
      const note = (deliveryReviewNotes[acceptanceId] ?? "").trim();
      await bridge.recordAcceptanceReview({
        actorId,
        jobId: report.job_id,
        decision,
        note: note || null
      });
      deliveryReviewState = decision === "accept" ? "accepted" : "rejected";
      if (deliveryScope === "all") await loadAllDeliveries();
      else await loadDeliveries();
    } catch {
      deliveryReviewState = "failed";
    }
    render();
  }

  async function loadAssetLibrary() {
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    assetsState = "loading";
    render();
    try {
      const loaded = await bridge.searchAssetLibrary({
        projectId,
        query: assetQuery,
        includeUnavailable: true
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      assetLibrary = Array.isArray(loaded) ? loaded : [];
      assetsState = "ready";
      void loadProjectAssets();
    } catch {
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      assetLibrary = [];
      assetsState = "failed";
    }
    render();
  }

  async function loadJobs() {
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    jobsState = "loading";
    render();
    try {
      const loaded = await bridge.listProjectJobs({ projectId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      jobs = Array.isArray(loaded) ? loaded : [];
      jobsState = "ready";
    } catch {
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      jobs = [];
      jobsState = "failed";
    }
    render();
  }

  async function cancelJobAction(job) {
    if (!bridge || !context.projectId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    jobCancelState = "cancelling";
    render();
    try {
      const outcome = await bridge.cancelJob({ jobId: job.job_id });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      jobCancelOutcome = typeof outcome === "string" ? outcome : "unknown";
      jobCancelState = "done";
      await loadJobs();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) jobCancelState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function toggleJobDetail(job) {
    if (!bridge || !context.projectId) return;
    if (jobDetailId === job.job_id) {
      jobDetailId = null;
      jobDetails = null;
      jobDetailState = "idle";
      render();
      return;
    }
    const projectId = context.projectId;
    const startGeneration = context.generation;
    jobDetailId = job.job_id;
    jobDetails = null;
    jobDetailState = "loading";
    render();
    try {
      const result = await bridge.getJobResult({ jobId: job.job_id });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      jobDetails = result;
      jobDetailState = "ready";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) jobDetailState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function loadProjectAssets() {
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const loaded = await bridge.listProjectAssets({ projectId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      projectAssets = Array.isArray(loaded) ? loaded : [];
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) projectAssets = [];
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function toggleAssetReference(asset, attached, purpose = "editing") {
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    assetActionState = "attaching";
    render();
    try {
      if (attached) {
        await bridge.detachAsset({
          actorId,
          projectId,
          assetId: asset.asset_id,
          contentHash: asset.content_hash,
          purpose
        });
      } else {
        await bridge.attachAsset({
          actorId,
          projectId,
          assetId: asset.asset_id,
          contentHash: asset.content_hash,
          purpose,
          requestKey: `workbench-asset-${requestNonce()}`
        });
      }
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      assetActionState = attached ? "detached" : "attached";
      await loadProjectAssets();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) assetActionState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function toggleAssetDetail(asset) {
    if (!bridge || !asset?.asset_id) return;
    if (assetDetailId === asset.asset_id) {
      assetDetailId = null;
      assetDetail = null;
      assetDetailState = "idle";
      render();
      return;
    }
    assetDetailId = asset.asset_id;
    assetDetail = null;
    assetDetailState = "loading";
    render();
    try {
      const loaded = await bridge.getAsset({ assetId: asset.asset_id });
      if (assetDetailId !== asset.asset_id) return;
      assetDetail = loaded;
      assetDetailState = "ready";
    } catch {
      if (assetDetailId === asset.asset_id) assetDetailState = "failed";
    }
    render();
  }

  async function loadDrafts() {
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const loaded = await bridge.listEditingDrafts({ actorId, projectId });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      drafts = Array.isArray(loaded) ? loaded : [];
      const recovered = readRecoveryCopy(storage, actorId, projectId);
      if (recovered && recovered.text.length > 0 && draftText.length === 0) {
        draftText = recovered.text;
        recoveredNotice = true;
      }
      const hostDraft = drafts.find((draft) => draft.kind === "script" && draft.target?.kind === "project_root");
      if (draftText.length === 0 && hostDraft && typeof hostDraft.payload?.text === "string") {
        draftText = hostDraft.payload.text;
        saveState = "saved";
        draftStale = Boolean(hostDraft.base_revision_id && context.revisionId && hostDraft.base_revision_id !== context.revisionId);
      }
      render();
    } catch {
      // Keep the localized empty state; draft loading errors do not discard input.
    }
  }

  async function saveDraftNow() {
    if (!context.projectId || !bridge || draftText.trim().length === 0) return;
    const payload = draftText;
    const baseRevisionId = context.revisionId;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    if (!baseRevisionId) {
      saveState = "failed";
      render();
      return;
    }
    const existing = drafts.find((draft) => draft.kind === "script" && draft.target?.kind === "project_root");
    const expectedSeq = existing?.draft_seq ?? 0;
    saveState = "saving";
    render();
    try {
      const reloaded = await (async () => {
        await bridge.saveDraft({
          actorId,
          projectId,
          kind: "script",
          target: { kind: "project_root" },
          baseRevisionId,
          expectedSeq,
          payload: { text: payload },
          requestKey: `workbench-draft-${requestNonce()}`
        });
        return await bridge.listEditingDrafts({ actorId, projectId });
      })();
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      drafts = reloaded;
      draftText = "";
      saveState = "saved";
      recoveredNotice = false;
      draftStale = false;
      clearRecoveryCopy(storage, actorId, projectId);
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) saveState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  function discardRecoveryCopy() {
    if (!context.projectId) return;
    clearRecoveryCopy(storage, actorId, context.projectId);
    if (recoveredNotice) {
      draftText = "";
      saveState = "idle";
      recoveredNotice = false;
      draftStale = false;
    }
    void loadDrafts();
  }

  async function previewCandidate() {
    if (!context.projectId || !bridge || !context.revisionId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const commands = JSON.parse(candidateCommandsJson);
      if (!Array.isArray(commands) || commands.length === 0) {
        throw new TypeError("candidate commands must be a non-empty array");
      }
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "commands";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function previewTextRewrite(sceneId, layerId) {
    if (!context.projectId || !bridge || !context.revisionId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      if (candidateText.trim().length === 0) {
        throw new TypeError("candidate text must not be empty");
      }
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands: [{
          command: "set_layer_text",
          scene_id: sceneId,
          layer_id: layerId,
          text: candidateText
        }]
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "text";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  function durationSeconds(duration) {
    const ticks = Number(duration?.ticks ?? 0);
    const numerator = Number(duration?.timebase_num ?? 0);
    const denominator = Number(duration?.timebase_den ?? 0);
    if (!Number.isFinite(ticks) || numerator <= 0 || denominator <= 0) return 0;
    return (ticks * numerator) / denominator;
  }

  async function previewSceneDuration(scene) {
    if (!context.projectId || !bridge || !context.revisionId) return;
    if (scene?.duration?.kind !== "fixed" || !scene.duration.duration) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const seconds = Number(candidateDuration);
      if (!Number.isFinite(seconds) || seconds <= 0) {
        throw new TypeError("scene duration must be positive");
      }
      const previous = scene.duration.duration;
      const ticks = Math.max(1, Math.round((seconds * previous.timebase_den) / previous.timebase_num));
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands: [{
          command: "set_scene_duration",
          scene_id: scene.id,
          duration: {
            ticks,
            timebase_num: previous.timebase_num,
            timebase_den: previous.timebase_den
          }
        }]
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "scene-duration";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function previewAddScene() {
    if (!context.projectId || !bridge || !context.revisionId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands: [{
          command: "add_scene",
          scene_id: `scene-${requestNonce()}`,
          duration: { ticks: 5, timebase_num: 1, timebase_den: 1 }
        }]
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "add-scene";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function previewAddLayer(sceneId) {
    if (!context.projectId || !bridge || !context.revisionId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const text = newLayerText.trim() || copy("sceneList.defaultText");
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands: [{
          command: "add_layer",
          scene_id: sceneId,
          layer: {
            id: `layer-${requestNonce()}`,
            parent: null,
            transform: { x: 0, y: 0, scale_x: 1, scale_y: 1, rotation_deg: 0 },
            opacity: 1,
            content: {
              kind: "text",
              text,
              font_family: "Microsoft YaHei",
              font_fallbacks: [],
              font_size: 42,
              color: { r: 237, g: 240, b: 246, a: 255 },
              max_width: null,
              line_height: null
            }
          }
        }]
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "add-layer";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function previewAddRectLayer(sceneId) {
    if (!context.projectId || !bridge || !context.revisionId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands: [{
          command: "add_layer",
          scene_id: sceneId,
          layer: {
            id: `layer-${requestNonce()}`,
            parent: null,
            transform: { x: 0, y: 0, scale_x: 1, scale_y: 1, rotation_deg: 0 },
            opacity: 1,
            content: {
              kind: "rect",
              width: 480,
              height: 270,
              color: { r: 90, g: 120, b: 180, a: 255 },
              corner_radius: 12
            }
          }
        }]
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "add-rect-layer";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function previewAddImageLayer(sceneId, reference) {
    if (!context.projectId || !bridge || !context.revisionId || !reference) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands: [{
          command: "add_layer",
          scene_id: sceneId,
          layer: {
            id: `layer-${requestNonce()}`,
            parent: null,
            transform: { x: 0, y: 0, scale_x: 1, scale_y: 1, rotation_deg: 0 },
            opacity: 1,
            content: {
              kind: "image",
              asset: {
                asset_id: reference.asset_id,
                content_hash: reference.content_hash
              },
              width: 640,
              height: 360
            }
          }
        }]
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "add-image-layer";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function previewRemoveLayer(sceneId, layerId) {
    if (!context.projectId || !bridge || !context.revisionId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands: [{ command: "remove_layer", scene_id: sceneId, layer_id: layerId }]
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "remove-layer";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function previewRemoveScene(sceneId) {
    if (!context.projectId || !bridge || !context.revisionId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands: [{ command: "remove_scene", scene_id: sceneId }]
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "remove-scene";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function previewLayerOpacity(sceneId, layerId) {
    if (!context.projectId || !bridge || !context.revisionId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const opacity = Number(candidateOpacity);
      if (!Number.isFinite(opacity) || opacity < 0 || opacity > 1) {
        throw new RangeError("layer opacity must be between 0 and 1");
      }
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands: [{
          command: "set_layer_opacity",
          scene_id: sceneId,
          layer_id: layerId,
          opacity
        }]
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "layer-opacity";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  function transformSummary(transform) {
    return `x ${transform.x ?? 0} · y ${transform.y ?? 0} · scale ${transform.scale_x ?? 1}×${transform.scale_y ?? 1} · rotation ${transform.rotation_deg ?? 0}°`;
  }

  async function previewLayerTransform(sceneId, layerId) {
    if (!context.projectId || !bridge || !context.revisionId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const transform = {
        x: Number(candidateTransform.x),
        y: Number(candidateTransform.y),
        scale_x: Number(candidateTransform.scaleX),
        scale_y: Number(candidateTransform.scaleY),
        rotation_deg: Number(candidateTransform.rotation)
      };
      if (!Object.values(transform).every(Number.isFinite) || transform.scale_x <= 0 || transform.scale_y <= 0) {
        throw new RangeError("layer transform is invalid");
      }
      const preview = await bridge.previewChange({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        targets: [{ kind: "project_root" }],
        inputDrafts: [],
        commands: [{
          command: "set_layer_transform",
          scene_id: sceneId,
          layer_id: layerId,
          transform
        }]
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = preview;
      candidatePreviewKind = "layer-transform";
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  function replaceInspectorSelection(input) {
    const start = Number.isInteger(input?.selectionStart) ? input.selectionStart : 0;
    const end = Number.isInteger(input?.selectionEnd) ? input.selectionEnd : 0;
    if (end <= start || inspectorReplacement.length === 0) return;
    candidateText = candidateText.slice(0, start) + inspectorReplacement + candidateText.slice(end);
    inspectorReplacement = "";
    render();
  }

  async function adoptCandidate() {
    if (!context.projectId || !bridge || !candidatePreview) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    const preview = candidatePreview;
    candidateState = "adopting";
    render();
    try {
      await bridge.adoptProposal({
        actorId,
        projectId,
        proposalId: preview.proposal_id,
        expectedBaseRevisionId: preview.base_revision_id,
        expectedInputDrafts: preview.input_drafts ?? [],
        idempotencyKey: `workbench-adopt-${requestNonce()}`
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = null;
      candidateState = "adopted";
      await reloadProjects();
      void loadDrafts();
      void loadRevision();
      void loadChecks();
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function reloadProjects() {
    if (!bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const loaded = await loadWorkbench(bridge, actorId);
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      projects = [...loaded];
      const current = projects.find((project) => project.projectId === context.projectId);
      if (current) {
        context = {
          ...context,
          revisionId: current.revisionId,
          revisionNumber: current.revisionNumber
        };
      }
    } catch {
      // Keep the last confirmed project projection; the next explicit reload can recover.
    }
    render();
  }

  async function renameProject(project) {
    if (!bridge || !project) return;
    const name = renameProjectValue.trim();
    if (!name) {
      projectActionState = "empty";
      render();
      return;
    }
    try {
      await bridge.renameProject({
        actorId,
        projectId: project.projectId,
        expectedMetadataVersion: project.metadataVersion,
        name
      });
      projectActionState = "renamed";
      renameProjectId = null;
      renameProjectValue = "";
      await reloadProjects();
    } catch {
      projectActionState = "failed";
    }
    render();
  }

  async function copyProject(project) {
    if (!bridge || !project) return;
    try {
      await bridge.forkProject({
        actorId,
        projectId: project.projectId,
        name: `${project.name}${copy("projects.copySuffix")}`
      });
      projectActionState = "copied";
      await reloadProjects();
    } catch {
      projectActionState = "failed";
    }
    render();
  }

  async function changeProjectState(project, targetState) {
    if (!bridge || !project) return;
    try {
      await bridge.setProjectState({
        actorId,
        projectId: project.projectId,
        expectedMetadataVersion: project.metadataVersion,
        targetState
      });
      projectActionState = targetState === "archived" ? "archived" : "restored";
      await reloadProjects();
    } catch {
      projectActionState = "failed";
    }
    render();
  }

  async function createNewProject() {
    if (!bridge) return;
    const name = newProjectName.trim();
    if (!name) {
      newProjectState = "empty";
      render();
      return;
    }
    newProjectState = "creating";
    render();
    try {
      const result = await bridge.createProject({
        actorId,
        name,
        goal: { title: name }
      });
      newProjectName = "";
      newProjectState = "created";
      await reloadProjects();
      const createdId = result?.project?.project_id ?? result?.project?.projectId ?? null;
      const created = projects.find((project) => project.projectId === createdId);
      if (created) {
        activePage = "workbench";
        switchProject(created);
        return;
      }
    } catch {
      newProjectState = "failed";
    }
    render();
  }

  function appendNewProjectForm(page) {
    const section = element(document, "div");
    section.className = "new-project-panel";
    section.append(element(document, "h2", copy("projects.new")));
    const input = element(document, "input");
    input.type = "text";
    input.className = "project-search";
    input.placeholder = copy("projects.newPlaceholder");
    input.setAttribute("aria-label", copy("projects.newLabel"));
    markFocusable(input, "projects.newName");
    input.value = newProjectName;
    input.addEventListener("input", () => {
      newProjectName = input.value;
    });
    const create = element(document, "button", copy("projects.create"));
    create.className = "primary";
    create.type = "button";
    create.disabled = newProjectState === "creating";
    create.addEventListener("click", () => void createNewProject());
    section.append(input, create);
    for (const state of ["creating", "created", "failed", "empty"]) {
      if (newProjectState !== state) continue;
      const key = state === "empty" ? "projects.nameRequired"
        : state === "creating" ? "projects.creating"
          : state === "created" ? "projects.created"
            : "projects.createFailed";
      section.append(statusMessage(document, copy(key)));
    }
    page.append(section);
  }

  async function dismissCandidate() {
    if (!context.projectId || !bridge || !candidatePreview) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      await bridge.dismissProposal({ actorId, projectId, proposalId: candidatePreview.proposal_id });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      candidatePreview = null;
      candidateState = "dismissed";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  async function loadChecks() {
    if (!context.projectId || !bridge || typeof bridge.listChecks !== "function") return;
    try {
      checks = await bridge.listChecks({ actorId, projectId: context.projectId });
      checkDetail = null;
      interactionError = null;
    } catch {
      interactionError = "checks.notRun";
    }
    render();
  }

  async function revalidateIssue(issue) {
    if (!context.projectId || !bridge) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    try {
      const detail = await bridge.revalidateCheckIssue({
        actorId,
        projectId,
        revisionId: checks?.revision_id ?? null,
        issueId: issue.issue_id,
        target: issue.target
      });
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      checkDetail = detail;
      const selection = selectionForCheckTarget(issue.target);
      if (selection) context = selectContext(context, selection);
      interactionError = null;
    } catch {
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      checkDetail = null;
      interactionError = "checks.detailFailed";
    }
    render();
  }

  async function prepareExport() {
    if (!context.projectId || !bridge) return;
    try {
      exportPrepared = await bridge.prepareExport({ actorId, projectId: context.projectId });
      exportBound = null;
      interactionError = null;
    } catch (error) {
      exportPrepared = null;
      interactionError = errorMessageKey(error);
    }
    render();
  }

  async function confirmExport() {
    if (!context.projectId || !bridge || !exportPrepared) return;
    try {
      exportBound = await bridge.confirmExport({
        actorId,
        projectId: context.projectId,
        revisionId: exportPrepared.head_revision_id,
        expectedHeadRevisionId: exportPrepared.head_revision_id,
        continueWithDrafts: true
      });
      exportPrepared = null;
      interactionError = null;
    } catch (error) {
      interactionError = errorMessageKey(error);
      if (error?.details?.reason === "export_head_changed") {
        await reloadProjects();
        void loadChecks();
      }
    }
    render();
  }

  function setLocale(locale) {
    if (!SUPPORTED_LOCALES.includes(locale)) return;
    context = { ...context, locale };
    render();
  }

  render();
  if (root && typeof root.addEventListener === "function") {
    root.addEventListener("keydown", (event) => {
      if (event?.key !== "Escape") return;
      if (projectMenuOpen) {
        projectMenuOpen = false;
        render();
        restoreFocus(root, "project.menu");
      } else if (assistantOpen) {
        assistantOpen = false;
        render();
        restoreFocus(root, "assistant.open");
      }
    });
  }

  return {
    getState: () => ({ context, projects, status }),
    load,
    changeView,
    select,
    switchProject,
    loadChecks,
    revalidateIssue,
    locateIssue,
    prepareExport,
    confirmExport,
    reloadProjects,
    renameProject,
    copyProject,
    changeProjectState,
    createNewProject,
    loadDrafts,
    loadNamedVersions,
    saveNamedVersion,
    restoreNamedVersion,
    createProjectBackup,
    restoreProjectBackup,
    loadDeliveries,
    loadAllDeliveries,
    loadAssetLibrary,
    loadJobs,
    cancelJobAction,
    toggleJobDetail,
    loadRevision,
    loadProjectAssets,
    toggleAssetReference,
    toggleProjectMenu,
    saveDraftNow,
    discardRecoveryCopy,
    previewCandidate,
    previewTextRewrite,
    previewSceneDuration,
    previewAddScene,
    previewAddLayer,
    previewAddRectLayer,
    previewAddImageLayer,
    previewRemoveLayer,
    previewRemoveScene,
    previewLayerOpacity,
    previewLayerTransform,
    replaceInspectorSelection,
    adoptCandidate,
    dismissCandidate,
    setLocale,
    destroy: () => {
      if (playbackTimer !== null) {
        clearInterval(playbackTimer);
        playbackTimer = null;
      }
      isPlaying = false;
      root?.replaceChildren();
    }
  };
}

async function bootstrap() {
  const internals = window.__TAURI_INTERNALS__;
  const invoke = internals?.invoke;
  if (window.__AUTOV_HOST__) {
    createWorkbench({ bridge: window.__AUTOV_HOST__, document, actorId: window.__AUTOV_ACTOR__ }).load();
    return;
  }
  if (typeof invoke === "function") {
    try {
      const context = await invoke.call(internals, "workbench_context");
      const bridge = createTauriBridge(
        (command, args) => invoke.call(internals, command, args),
        { workspaceId: context.workspace_id }
      );
      createWorkbench({ bridge, document, actorId: context.actor_id, workspaceId: context.workspace_id }).load();
      return;
    } catch {
      // Fall through to the localized Host-missing state.
    }
  }
  createWorkbench({ bridge: undefined, document, actorId: window.__AUTOV_ACTOR__ }).load();
}

if (typeof document !== "undefined" && typeof window !== "undefined") {
  void bootstrap();
}
