import { element } from "./dom.mjs";
import { SUPPORTED_LOCALES, t } from "./i18n.mjs";
import {
  VIEWS,
  createEditorContext,
  isCurrentResponse,
  select as selectContext,
  selectionLabelKey,
  setPlayhead as setPlayheadContext,
  switchProject as switchProjectContext,
  switchView as switchViewContext,
} from "./editor-context.mjs";
import { createHostBridge, loadWorkbench } from "./host-adapter.mjs";
import { createTauriBridge } from "./tauri-bridge.mjs";
import {
  clearRecoveryCopy,
  readRecoveryCopy,
  writeRecoveryCopy,
} from "./recovery.mjs";
import {
  cycleFocus,
  focusOverlayInitial,
  getFocusKey,
  isWithin,
  markFocusable,
  restoreFocus,
} from "./focus.mjs";
import { isBusy, setBusy, statusMessage } from "./a11y.mjs";
import { errorMessageKey } from "./errors.mjs";
import { selectionForCheckTarget } from "./locate.mjs";
import { durationSeconds } from "./format.mjs";
import {
  clipDisplayLabel,
  formatTimecode,
  layerDisplayLabel,
  sceneDisplayTitle,
  sceneRangeMs,
  shotNumber,
  trackDisplayLabel,
} from "./presentation.mjs";
import { sceneIssueSummary } from "./check-issue-index.mjs";
import { renderSettingsPage } from "./pages/settings-page.mjs";
import { renderHomePage } from "./pages/home-page.mjs";
import { renderNewProjectForm } from "./components/new-project-form.mjs";
import { renderProjectsPage } from "./pages/projects-page.mjs";
import { renderDeliveryPage } from "./pages/delivery-page.mjs";
import { renderJobsPage } from "./pages/jobs-page.mjs";
import { renderMaterialsPage } from "./pages/materials-page.mjs";
import { appendDeliveryDetail as renderDeliveryDetail } from "./components/delivery-detail.mjs";
import { renderProjectMenu } from "./components/project-menu.mjs";
import { renderScriptWorkspace } from "./components/script-workspace.mjs";
import { renderBriefWorkspace } from "./components/brief-workspace.mjs";
import { renderTimeline } from "./components/timeline.mjs";
import { renderStageCanvas } from "./components/stage-canvas.mjs";
import { renderTransport } from "./components/transport.mjs";
import { renderBriefInspector } from "./components/brief-inspector.mjs";
import { renderTimelineInspector } from "./components/timeline-inspector.mjs";
import { appendAnimationInspector } from "./components/animation-inspector.mjs";
import { appendSceneDurationInspector } from "./components/scene-duration-inspector.mjs";
import { appendShotInspector } from "./components/shot-inspector.mjs";
import { appendCandidatePanel } from "./components/candidate-panel.mjs";
import { appendChecksInspector } from "./components/checks-inspector.mjs";
import {
  appendExportPanel,
  countUnsupportedRenderTracks,
} from "./components/export-panel.mjs";
import { renderAssistantDrawer } from "./components/assistant-drawer.mjs";
import { appendWorkbenchLeftPane } from "./components/workbench-left-pane.mjs";
import { renderConfirmDialog } from "./components/modal.mjs";
import { renderStatePanel } from "./components/state-panel.mjs";
import { renderWorkbenchProjectBar } from "./components/workbench-project-bar.mjs";
import { renderAppShell } from "./components/app-shell.mjs";
import { renderStatusBar } from "./components/status-bar.mjs";
import { renderFeedbackToast } from "./components/feedback-toast.mjs";
import { createPlaybackController } from "./playback-controller.mjs";
import { createAssetDetailController } from "./asset-detail-controller.mjs";
import { createDeliveryReviewController } from "./delivery-review-controller.mjs";
import { createJobsController } from "./jobs-controller.mjs";
import { createPreviewFrameController } from "./preview-frame-controller.mjs";
import { previewFpsFromGoal } from "./preview-requests.mjs";
import {
  PREVIEW_FRAME_MODES,
  resolvePreviewFrameTarget,
} from "./preview-frame-target.mjs";
import { createAssetsController } from "./assets-controller.mjs";
import { createDeliveriesController } from "./deliveries-controller.mjs";
import { createProjectMenuController } from "./project-menu-controller.mjs";
import { createProjectOperationsController } from "./project-operations-controller.mjs";
import { createCandidateController } from "./candidate-controller.mjs";
import { createDraftsController } from "./drafts-controller.mjs";
import { createInteractionFeedback } from "./interaction-feedback.mjs";
import { createChecksController } from "./checks-controller.mjs";
import { createExportController } from "./export-controller.mjs";
import { createWorkspaceUiController } from "./workspace-ui-controller.mjs";
import { createUiPreferences } from "./ui-preferences.mjs";
import {
  readEditHistory,
  rememberEditHistory,
} from "./edit-history-session.mjs";
import { createRevisionController } from "./revision-controller.mjs";
import { createTimelineController } from "./timeline-controller.mjs";
import { createWorkspaceProjectsController } from "./workspace-projects-controller.mjs";
import { createMediaUrl } from "./media-url.mjs";
import { createAiSettingsController } from "./ai-settings-controller.mjs";
import { createWorkspaceSettingsController } from "./workspace-settings-controller.mjs";
import { createAssistantController } from "./assistant-controller.mjs";
import { createLocalAiProvider } from "./local-ai-provider.mjs";
import { createToolDrawer } from "./components/tool-drawer.mjs";
import { reconcileSelection } from "./selection-recovery.mjs";
import {
  lastSessionProjectId,
  readProjectPosition,
  rememberProjectPosition,
} from "./workspace-session.mjs";

let requestCounter = 0;
function requestNonce() {
  requestCounter += 1;
  return `${Date.now()}-${requestCounter}`;
}

/**
 * Dynamic workbench shell. Every project name, revision and empty state comes
 * from the Host bridge; no project data is embedded in the frontend.
 */
export function workbenchPreviewFonts(context) {
  return Array.isArray(context?.fonts) ? context.fonts : [];
}

export function createWorkbench({
  bridge,
  document,
  actorId,
  workspaceId: workspaceIdOption,
  storage: storageOption,
  previewFonts = [],
}) {
  const storage =
    storageOption ??
    (typeof globalThis.localStorage !== "undefined"
      ? globalThis.localStorage
      : null);
  const runtimeWorkspaceId = workspaceIdOption ?? bridge?.workspaceId ?? null;
  let root = document.getElementById("app");
  let context = createEditorContext({ locale: "zh-CN" });
  let resumeSaveTimer = null;
  let scrubPreviewTimer = null;
  let pendingSceneRemovalId = null;

  // Loads and persisted writes are valid for the current project even when a
  // selection or view change bumps EditorContext.generation. Preview results
  // keep using the strict generation-based isCurrentResponse.
  function isCurrentProjectResponse(
    snapshot,
    _generation,
    projectId = snapshot?.projectId,
  ) {
    return context.projectId === projectId;
  }

  function rememberCurrentPosition({ immediate = false } = {}) {
    if (!context.projectId) return;
    const position = {
      view: context.view,
      selection: context.selection,
      playheadMs: context.playheadMs,
    };
    rememberProjectPosition(
      storage,
      runtimeWorkspaceId,
      actorId,
      context.projectId,
      position,
    );
    if (!context.revisionId || typeof bridge?.saveResumePosition !== "function")
      return;
    const snapshot = {
      actorId,
      projectId: context.projectId,
      revisionId: context.revisionId,
      ...position,
    };
    if (resumeSaveTimer !== null) {
      globalThis.clearTimeout(resumeSaveTimer);
      resumeSaveTimer = null;
    }
    const send = () => {
      resumeSaveTimer = null;
      void bridge.saveResumePosition(snapshot).catch(() => {});
    };
    if (immediate) send();
    else resumeSaveTimer = globalThis.setTimeout(send, 250);
  }

  function scheduleScrubPreviewRender() {
    if (scrubPreviewTimer !== null) globalThis.clearTimeout(scrubPreviewTimer);
    scrubPreviewTimer = globalThis.setTimeout(() => {
      scrubPreviewTimer = null;
      render();
    }, 140);
  }

  function reconcileLoadedSelection(revision) {
    const result = reconcileSelection(context.selection, revision?.composition);
    if (!result.changed) return;
    context = selectContext(context, result.selection);
    rememberCurrentPosition();
    if (result.noticeKey) feedback.set(result.noticeKey);
  }

  function assistantTextTarget() {
    const selection = context.selection;
    if (selection?.kind !== "object") return null;
    const scenes = revisionController.revision?.composition?.scenes ?? [];
    const scene = scenes.find((item) => item.id === selection.sceneId);
    const layer = (scene?.layers ?? []).find(
      (item) => item.id === selection.objectId,
    );
    if (!layer || layer.content?.kind !== "text") return null;
    return {
      sceneId: selection.sceneId,
      layerId: selection.objectId,
      revisionId: context.revisionId,
      selectionStart: candidate.textSelectionStart,
      selectionEnd: candidate.textSelectionEnd,
    };
  }

  const copy = (key, params) => t(context.locale, key, params ?? {});
  const workspaceUi = createWorkspaceUiController({ render: () => render() });
  const uiPreferences = createUiPreferences({ storage });
  const aiSettings = createAiSettingsController({
    storage,
    render: () => render(),
  });
  const workspaceSettingsController = createWorkspaceSettingsController({
    bridge,
    render: () => render(),
  });
  const mediaUrl = createMediaUrl((path, protocol) =>
    globalThis.window?.__TAURI__?.core?.convertFileSrc?.(path, protocol),
  );
  const revisionController = createRevisionController({
    bridge,
    render: () => render(),
    getContext: () => context,
    onRevisionLoaded: (revision) => reconcileLoadedSelection(revision),
  });
  const workspaceProjects = createWorkspaceProjectsController({
    bridge,
    render: () => render(),
    getContext: () => context,
    setContext: (next) => {
      context = next;
    },
    isCurrentResponse: isCurrentProjectResponse,
    loadProjects: () => loadWorkbench(bridge, actorId),
    validateBridge: () => createHostBridge(bridge),
  });
  const playback = createPlaybackController({
    getPlayheadMs: () => context.playheadMs,
    setPlayheadMs: (next) => {
      context = { ...context, playheadMs: next };
    },
    copy,
    render: () => render(),
  });
  const timelineController = createTimelineController({
    bridge,
    actorId,
    render: () => render(),
    getContext: () => context,
  });
  const assetDetailController = createAssetDetailController({
    bridge,
    render: () => render(),
  });
  const deliveriesController = createDeliveriesController({
    bridge,
    render: () => render(),
    getContext: () => context,
    getProjects: () => workspaceProjects.projects,
    loadAllProjects: () => loadWorkbench(bridge, actorId),
    isCurrentResponse: isCurrentProjectResponse,
  });
  const projectMenu = createProjectMenuController({
    bridge,
    actorId,
    copy,
    render: () => render(),
    getContext: () => context,
    isCurrentResponse: isCurrentProjectResponse,
    reloadProjects: () => workspaceProjects.reloadProjects(),
    reloadDeliveries: () => deliveriesController.loadCurrent(),
  });
  const projectOps = createProjectOperationsController({
    bridge,
    actorId,
    render: () => render(),
    copy,
    getProjects: () => workspaceProjects.projects,
    reloadProjects: () => workspaceProjects.reloadProjects(),
    onCreated: (created) => {
      workspaceUi.setActivePage("workbench");
      switchProject(created);
    },
  });
  const draftsController = createDraftsController({
    bridge,
    actorId,
    storage,
    render: () => render(),
    getContext: () => context,
    isCurrentResponse,
    requestNonce,
    readRecoveryCopy,
    writeRecoveryCopy,
    clearRecoveryCopy,
  });
  const feedback = createInteractionFeedback({ render: () => render() });
  const checksController = createChecksController({
    bridge,
    actorId,
    render: () => render(),
    getContext: () => context,
    isCurrentResponse: isCurrentProjectResponse,
    feedback,
    applySelection: (target) => {
      const selection = selectionForCheckTarget(target);
      if (selection) {
        context = selectContext(context, selection);
        rememberCurrentPosition();
      }
    },
  });
  const exportController = createExportController({
    bridge,
    actorId,
    render: () => render(),
    getContext: () => context,
    feedback,
    errorMessageKey,
    reloadProjects: () => workspaceProjects.reloadProjects(),
    reloadChecks: () => checksController.load(),
  });
  const candidate = createCandidateController({
    bridge,
    actorId,
    render: () => render(),
    getContext: () => context,
    isCurrentResponse,
    isProjectCurrent: isCurrentProjectResponse,
    requestNonce,
    copy,
    getNewLayerText: () => workspaceUi.newLayerText,
    getComposition: () => revisionController.revision?.composition,
    loadHistory: (projectId) =>
      readEditHistory(storage, runtimeWorkspaceId, actorId, projectId),
    saveHistory: (projectId, history) =>
      rememberEditHistory(
        storage,
        runtimeWorkspaceId,
        actorId,
        projectId,
        history,
      ),
    reloadProjects: () => workspaceProjects.reloadProjects(),
    afterAdopt: () => {
      void draftsController.load();
      void revisionController.loadRevision();
      void checksController.load();
    },
  });
  const assistant = createAssistantController({
    provider: createLocalAiProvider({
      fetchImpl:
        typeof globalThis.fetch === "function"
          ? globalThis.fetch.bind(globalThis)
          : undefined,
    }),
    settings: aiSettings,
    getSourceText: () => {
      const start = candidate.textSelectionStart;
      const end = candidate.textSelectionEnd;
      return start < end ? candidate.text.slice(start, end) : candidate.text;
    },
    getTarget: () => assistantTextTarget(),
    isTargetCurrent: (target) => {
      const current = assistantTextTarget();
      return Boolean(
        current &&
          target &&
          current.sceneId === target.sceneId &&
          current.layerId === target.layerId &&
          current.revisionId === target.revisionId &&
          current.selectionStart === target.selectionStart &&
          current.selectionEnd === target.selectionEnd,
      );
    },
    applyText: (value, target) => {
      if (target && target.selectionStart < target.selectionEnd) {
        candidate.replaceTextRange(
          target.selectionStart,
          target.selectionEnd,
          value,
        );
      } else {
        candidate.setText(value);
      }
    },
    onApplied: (target) => {
      if (target)
        void candidate.previewTextRewrite(target.sceneId, target.layerId);
    },
    render: () => render(),
  });
  const deliveryReview = createDeliveryReviewController({
    bridge,
    actorId,
    render: () => render(),
    getScope: () => deliveriesController.scope,
    reloadDeliveries: () => deliveriesController.loadCurrent(),
    reloadAllDeliveries: () => deliveriesController.loadAll(),
  });
  const jobsController = createJobsController({
    bridge,
    render: () => render(),
    getContext: () => context,
    isCurrentResponse: isCurrentProjectResponse,
  });
  // Desktop sessions must inject font resources for real preview frames;
  // without them the controller records the "fonts" reason and the UI keeps
  // the approximate editor preview.
  const previewFrameController = createPreviewFrameController({
    bridge,
    actorId,
    render: () => render(),
    getContext: () => context,
    getFonts: () =>
      typeof previewFonts === "function" ? previewFonts() : previewFonts,
    requestNonce,
    mediaUrl,
  });
  const onPreviewWindowFocus = () => {
    if (context.projectId) previewFrameController.invalidateReady();
  };
  globalThis.addEventListener?.("focus", onPreviewWindowFocus);
  const assetsController = createAssetsController({
    bridge,
    actorId,
    render: () => render(),
    getContext: () => context,
    isCurrentResponse: isCurrentProjectResponse,
    requestNonce,
  });

  function appendDeliveryDetail(row, report, projectName = null) {
    renderDeliveryDetail(row, report, {
      document,
      copy,
      markFocusable,
      statusMessage,
      locale: context.locale,
      projectName,
      openId: deliveriesController.detailsOpenId,
      notes: deliveryReview.notes,
      reviewState: deliveryReview.state,
      reviewAcceptanceId: deliveryReview.acceptanceId,
      onToggle: (acceptanceId) =>
        deliveriesController.toggleDetails(acceptanceId),
      onNoteChange: (acceptanceId, value) => {
        deliveryReview.setNote(acceptanceId, value);
      },
      onReview: (report, decision) =>
        void deliveryReview.review(report, decision),
    });
  }

  let overlayFocusState = { key: null, node: null, trapNode: null };

  function markOverlayEntering(node) {
    if (!node) return;
    if (node.classList && typeof node.classList.add === "function") {
      node.classList.add("is-entering");
      return;
    }
    node.className = `${node.className ?? ""} is-entering`.trim();
  }

  function render() {
    assistant.checkStale();
    if (!aiSettings.configured && workspaceUi.assistantOpen) {
      workspaceUi.setAssistantOpen(false);
    }
    if (!root) return;
    if (context.projectId && context.revisionId) {
      candidate.hydrateHistory(context.projectId, context.revisionId);
    }
    const activeFocusKey = getFocusKey(document.activeElement);
    root.replaceChildren();
    document.title = copy("app.title");
    document.documentElement.lang = context.locale;
    root.className =
      workspaceUi.activePage === "workbench" ? "shell workbench-mode" : "shell";
    root.setAttribute("data-theme", uiPreferences.theme);
    root.setAttribute("data-expert", String(uiPreferences.expert));
    if (document.body?.classList) {
      document.body.classList.toggle("light", uiPreferences.theme === "light");
      document.body.classList.toggle("expert", uiPreferences.expert);
    }

    const { header, rail } = renderAppShell({
      document,
      copy,
      markFocusable,
      supportedLocales: SUPPORTED_LOCALES,
      locale: context.locale,
      activePage: workspaceUi.activePage,
      theme: uiPreferences.theme,
      expert: uiPreferences.expert,
      onToggleTheme: () => {
        uiPreferences.toggleTheme();
        render();
      },
      onToggleExpert: () => {
        uiPreferences.toggleExpert();
        render();
      },
      onLocaleChange: setLocale,
      onNavigate: (key) => {
        void draftsController.flush();
        workspaceUi.setActivePage(key);
        if (
          ["delivery", "materials", "jobs"].includes(key) &&
          context.projectId
        ) {
          if (key === "delivery") void deliveriesController.loadCurrent();
          else if (key === "materials") void assetsController.loadLibrary();
          else void jobsController.load();
        } else if (key === "settings") {
          void workspaceSettingsController.load();
        } else {
          render();
        }
      },
    });
    const statusProject = workspaceProjects.projects.find(
      (item) => item.projectId === context.projectId,
    );
    const statusLocation =
      workspaceUi.activePage === "workbench"
        ? copy(`nav.${context.view}`)
        : copy(`rail.${workspaceUi.activePage}`);
    const statusBar = renderStatusBar({
      document,
      copy,
      workspaceId: runtimeWorkspaceId,
      actorId,
      projectName: statusProject?.name ?? null,
      revisionNumber: context.revisionNumber,
      locationLabel: statusLocation,
    });
    const feedbackToast = renderFeedbackToast({
      document,
      copy,
      message: feedback.message,
      onDismiss: () => {
        feedback.clear();
        render();
      },
    });

    if (
      [
        "home",
        "projects",
        "delivery",
        "materials",
        "jobs",
        "settings",
      ].includes(workspaceUi.activePage)
    ) {
      const page = element(document, "section");
      page.className = "page-content";
      page.setAttribute("role", "main");
      const pageProject = workspaceProjects.projects.find(
        (item) => item.projectId === context.projectId,
      );
      if (workspaceProjects.status === "loading") {
        page.append(
          renderStatePanel({
            document,
            copy,
            tone: "loading",
            titleKey: "status.loading",
            hintKey: "status.loadingHint",
            busy: true,
          }),
        );
      } else if (workspaceProjects.status === "hostMissing") {
        page.append(
          renderStatePanel({
            document,
            copy,
            tone: "error",
            titleKey: "status.hostMissing",
            hintKey: "status.hostMissingHint",
          }),
        );
      } else if (workspaceProjects.status === "loadFailed") {
        page.append(
          renderStatePanel({
            document,
            copy,
            markFocusable,
            tone: "error",
            titleKey: "status.loadFailed",
            hintKey: "status.loadFailedHint",
            actionLabelKey: "status.retry",
            onAction: () => void workspaceProjects.load(),
            actionFocusKey: "state.retry",
          }),
        );
      } else if (workspaceUi.activePage === "home") {
        page.append(
          ...renderHomePage({
            document,
            copy,
            locale: context.locale,
            projects: workspaceProjects.projects,
            lastProjectId: lastSessionProjectId(
              storage,
              runtimeWorkspaceId,
              actorId,
            ),
            newProjectForm: renderNewProjectForm({
              document,
              copy,
              markFocusable,
              statusMessage,
              name: projectOps.newProjectName,
              state: projectOps.newProjectState,
              titleKey: "home.createGoal",
              hintKey: "home.createGoalHint",
              labelKey: "home.createGoalLabel",
              placeholderKey: "home.createGoalPlaceholder",
              actionKey: "home.createGoalAction",
              onNameChange: (value) => projectOps.setNewProjectName(value),
              onCreate: () => void projectOps.createNewProject(),
            }),
            onOpenProject: (project) => {
              workspaceUi.setActivePage("workbench");
              switchProject(project);
            },
            onOpenProjects: () => {
              workspaceUi.setActivePage("projects");
              render();
            },
            onOpenMaterials: () => {
              void draftsController.flush();
              workspaceUi.setActivePage("materials");
              void assetsController.loadLibrary();
            },
          }),
        );
      } else if (workspaceUi.activePage === "projects") {
        page.append(
          ...renderProjectsPage({
            document,
            copy,
            markFocusable,
            statusMessage,
            locale: context.locale,
            projects: workspaceProjects.projects,
            newProjectForm: renderNewProjectForm({
              document,
              copy,
              markFocusable,
              statusMessage,
              name: projectOps.newProjectName,
              state: projectOps.newProjectState,
              onNameChange: (value) => projectOps.setNewProjectName(value),
              onCreate: () => void projectOps.createNewProject(),
            }),
            query: projectOps.query,
            stateFilter: projectOps.stateFilter,
            draftsOnly: projectOps.draftsOnly,
            viewMode: projectOps.viewMode,
            actionState: projectOps.actionState,
            renameId: projectOps.renameProjectId,
            renameValue: projectOps.renameProjectValue,
            onQueryChange: (value) => projectOps.setQuery(value),
            onClearQuery: () => projectOps.clearQuery(),
            onStateFilter: (key) => projectOps.setStateFilter(key),
            onToggleDrafts: () => projectOps.toggleDraftsOnly(),
            onViewModeChange: (mode) => projectOps.setViewMode(mode),
            onClearFilters: () => projectOps.clearFilters(),
            onRenameStart: (project) => projectOps.startRename(project),
            onRenameValue: (value) => projectOps.setRenameValue(value),
            onRenameSave: (project) => void projectOps.rename(project),
            onRenameCancel: () => projectOps.cancelRename(),
            onCopy: (project) => void projectOps.copyProject(project),
            onStateChange: (project, state) =>
              void projectOps.changeState(project, state),
            onOpen: (project) => {
              workspaceUi.setActivePage("workbench");
              switchProject(project);
            },
          }),
        );
      } else if (workspaceUi.activePage === "delivery") {
        page.append(
          ...renderDeliveryPage({
            document,
            copy,
            statusMessage,
            pageProject,
            scope: deliveriesController.scope,
            filter: deliveriesController.statusFilter,
            allDeliveries: deliveriesController.allDeliveries,
            allDeliveriesState: deliveriesController.allDeliveriesState,
            deliveries: deliveriesController.deliveries,
            deliveriesState: deliveriesController.deliveriesState,
            hasProject: Boolean(context.projectId),
            appendDeliveryDetail,
            onToggleScope: () => deliveriesController.toggleScope(),
            onFilterChange: (key) => deliveriesController.setFilter(key),
            onClearFilters: () => deliveriesController.clearFilters(),
            onRetry: () =>
              void (deliveriesController.scope === "all"
                ? deliveriesController.loadAll()
                : deliveriesController.loadCurrent()),
          }),
        );
      } else if (workspaceUi.activePage === "materials") {
        page.append(
          ...renderMaterialsPage({
            document,
            copy,
            markFocusable,
            statusMessage,
            pageProject,
            projects: workspaceProjects.projects,
            hasProject: Boolean(context.projectId),
            query: assetsController.query,
            availabilityFilter: assetsController.availabilityFilter,
            scopeFilter: assetsController.scopeFilter,
            assetLibrary: assetsController.library,
            assetsState: assetsController.libraryState,
            thumbnails: assetsController.thumbnails,
            projectAssets: assetsController.projectAssets,
            purposes: assetsController.purposes,
            detailId: assetDetailController.id,
            detailState: assetDetailController.state,
            detail: assetDetailController.data,
            mediaUrl,
            actionState: assetsController.actionState,
            onQueryChange: (value) => assetsController.setQuery(value),
            onClearSearch: () => assetsController.clearSearch(),
            onAvailabilityFilter: (key) =>
              assetsController.setAvailabilityFilter(key),
            onScopeFilter: (key) => assetsController.setScopeFilter(key),
            onClearFilters: () => assetsController.clearFilters(),
            onPurposeChange: (assetId, value) =>
              assetsController.setPurpose(assetId, value),
            onToggleReference: (asset, attached, purpose) =>
              void assetsController.toggleReference(asset, attached, purpose),
            onToggleDetail: (asset) => void assetDetailController.toggle(asset),
            onRetry: () => void assetsController.loadLibrary(),
          }),
        );
      } else if (workspaceUi.activePage === "jobs") {
        page.append(
          ...renderJobsPage({
            document,
            copy,
            statusMessage,
            markFocusable,
            locale: context.locale,
            pageProject,
            filter: jobsController.filter,
            jobs: jobsController.jobs,
            jobsState: jobsController.state,
            hasProject: Boolean(context.projectId),
            detailId: jobsController.detailId,
            detailState: jobsController.detailState,
            details: jobsController.details,
            mediaUrl,
            cancelState: jobsController.cancelState,
            cancelOutcome: jobsController.cancelOutcome,
            onFilterChange: (key) => jobsController.setFilter(key),
            onClearFilters: () => jobsController.clearFilters(),
            onCancelJob: (job) => void jobsController.cancel(job),
            onToggleDetail: (job) => void jobsController.toggleDetail(job),
            onRetry: () => void jobsController.load(),
          }),
        );
      } else {
        page.append(
          ...renderSettingsPage({
            document,
            copy,
            markFocusable,
            supportedLocales: SUPPORTED_LOCALES,
            locale: context.locale,
            workspaceId: runtimeWorkspaceId,
            actorId,
            storageAvailable: Boolean(storage),
            onLocaleChange: setLocale,
            statusMessage,
            localAi: {
              enabled: aiSettings.enabled,
              baseUrl: aiSettings.baseUrl,
              model: aiSettings.model,
              configured: aiSettings.configured,
              state: aiSettings.state,
            },
            workspaceSettings: {
              state: workspaceSettingsController.state,
              settings: workspaceSettingsController.settings,
            },
            onAiEnabledChange: (value) => aiSettings.setEnabled(value),
            onAiBaseUrlChange: (value) => aiSettings.setBaseUrl(value),
            onAiModelChange: (value) => aiSettings.setModel(value),
            onSaveAi: () => aiSettings.save(),
          }),
        );
      }
      root.append(header, rail, page, statusBar);
      if (feedbackToast) root.append(feedbackToast);
      restoreFocus(root, activeFocusKey);
      return;
    }

    const project = workspaceProjects.projects.find(
      (item) => item.projectId === context.projectId,
    );
    const { projectbar, revisionText } = renderWorkbenchProjectBar({
      document,
      copy,
      markFocusable,
      projects: workspaceProjects.projects,
      currentProjectId: context.projectId,
      statusReady: workspaceProjects.status === "ready",
      projectMenuOpen: projectMenu.menuOpen,
      revisionNumber: context.revisionNumber,
      saveState: draftsController.saveState,
      draftText: draftsController.text,
      view: context.view,
      views: VIEWS,
      checks: checksController.checks,
      leftPaneOpen: workspaceUi.isLeftPaneOpen(context.view),
      aiAvailable: aiSettings.configured,
      canUndo: candidate.canUndo,
      canRedo: candidate.canRedo,
      onUndo: undoWithFeedback,
      onRedo: redoWithFeedback,
      onOpenProjects: () => {
        void draftsController.flush();
        workspaceUi.setActivePage("projects");
        render();
      },
      onToggleMenu: () => void projectMenu.toggleMenu(),
      onToggleLeftPane: () => {
        workspaceUi.toggleLeftPane(context.view);
        render();
      },
      onChangeView: changeView,
      onChecks: () => {
        const panel = workspaceUi.toggleToolPanel("checks");
        if (panel === "checks") {
          workspaceUi.setAssistantOpen(false);
          void checksController.load();
        } else {
          render();
        }
      },
      onExport: () => {
        workspaceUi.toggleToolPanel("export");
        workspaceUi.setAssistantOpen(false);
        render();
      },
      onCandidate: () => {
        workspaceUi.toggleToolPanel("candidate");
        workspaceUi.setAssistantOpen(false);
        render();
      },
      onToggleAssistant: () => {
        if (!aiSettings.configured) return;
        if (!workspaceUi.assistantOpen) workspaceUi.closeToolPanel();
        const open = workspaceUi.toggleAssistant();
        if (!open) restoreFocus(root, "assistant.open");
      },
    });

    const leftPaneOpen = workspaceUi.isLeftPaneOpen(context.view);
    const assistantPinned =
      workspaceUi.assistantOpen && workspaceUi.assistantPinned;
    let menuOverlayNode = null;
    let assistantNode = null;
    let toolDrawerNode = null;
    const editorbody = element(document, "main");
    editorbody.className = `editorbody${leftPaneOpen ? "" : " left-collapsed"}${assistantPinned ? " assistant-pinned" : ""}`;
    setBusy(editorbody, isBusy(draftsController.saveState, candidate.state));
    if (workspaceProjects.status === "loading") {
      const empty = element(document, "section", copy("status.loading"));
      empty.className = "empty-pane";
      editorbody.append(empty);
    } else if (workspaceProjects.status === "hostMissing") {
      const empty = element(document, "section", copy("status.hostMissing"));
      empty.className = "empty-pane";
      editorbody.append(empty);
    } else if (workspaceProjects.status === "loadFailed") {
      const empty = element(document, "section");
      empty.className = "empty-pane";
      empty.append(element(document, "p", copy("status.loadFailed")));
      const retry = element(document, "button", copy("status.retry"));
      retry.className = "primary";
      retry.type = "button";
      retry.addEventListener("click", () => void workspaceProjects.load());
      empty.append(retry);
      editorbody.append(empty);
    } else if (!context.projectId) {
      const empty = element(document, "section", copy("editor.noProject"));
      empty.className = "empty-pane";
      editorbody.append(empty);
    } else {
      const left = element(document, "aside");
      left.className = "leftpane pane";
      left.id = "workbench-left-pane";
      left.setAttribute("aria-label", copy("workbench.leftPane"));
      const center = element(document, "section");
      center.className = "centerpane mainpane";
      const right = element(document, "aside");
      right.className = "rightpane pane";
      right.setAttribute("aria-label", copy("workbench.rightPane"));

      if (projectMenu.menuOpen) {
        const menuNode = renderProjectMenu({
          document,
          copy,
          markFocusable,
          statusMessage,
          revisionText,
          drafts: draftsController.drafts,
          namedVersions: projectMenu.versions,
          versionLabel: projectMenu.versionLabel,
          versionActionState: projectMenu.versionActionState,
          deliveriesState: deliveriesController.deliveriesState,
          deliveries: deliveriesController.deliveries,
          backupState: projectMenu.backupState,
          backupJson: projectMenu.backupJson,
          onRestoreVersion: (version) =>
            void projectMenu.restoreVersion(version),
          onVersionLabelChange: (value) => projectMenu.setVersionLabel(value),
          onSaveVersion: () => void projectMenu.saveVersion(),
          onCreateBackup: () => void projectMenu.createBackup(),
          onBackupJsonChange: (value) => projectMenu.setBackupJson(value),
          onRestoreBackup: () => void projectMenu.restoreBackup(),
          onClose: () => {
            projectMenu.closeMenu();
            render();
            restoreFocus(root, "project.menu");
          },
        });
        left.append(menuNode);
        menuOverlayNode = menuNode;
      }

      const leftScenes = revisionController.revision?.composition?.scenes ?? [];
      const attachedImage =
        assetsController.projectAssets.find(
          (entry) =>
            entry.available !== false &&
            entry.reference?.asset_id &&
            entry.reference?.content_hash,
        ) ?? null;
      appendWorkbenchLeftPane(left, {
        document,
        copy,
        markFocusable,
        statusMessage,
        project,
        drafts: draftsController.drafts,
        draftText: draftsController.text,
        saveState: draftsController.saveState,
        saveErrorKey: draftsController.saveErrorKey,
        draftStale: draftsController.draftStale,
        recoveredNotice: draftsController.recoveredNotice,
        scenes: leftScenes,
        selection: context.selection,
        newLayerText: workspaceUi.newLayerText,
        attachedImage,
        view: context.view,
        tracks: revisionController.revision?.composition?.tracks ?? [],
        assets: assetsController.projectAssets,
        leftPaneOpen,
        leftTab: workspaceUi.leftTab,
        checks: checksController.checks,
        onChangeLeftTab: (tab) => {
          workspaceUi.setLeftTab(tab);
          render();
        },
        onCollapseLeftPane: () => {
          workspaceUi.toggleLeftPane(context.view);
          render();
        },
        onSelectLayer: (sceneId, layerId) => {
          void draftsController.flush();
          context = selectContext(context, {
            kind: "object",
            sceneId,
            objectId: layerId,
          });
          rememberCurrentPosition();
          render();
        },
        onDraftInput: (value) => draftsController.input(value),
        onSaveDraft: () => void draftsController.save(),
        onRefreshDrafts: () => {
          void draftsController.load();
        },
        onDiscardRecovery: () => draftsController.discardRecovery(),
        onSelectScene: (sceneId) => {
          void draftsController.flush();
          context = selectContext(context, { kind: "scene", sceneId });
          rememberCurrentPosition();
          render();
        },
        onNewLayerText: (value) => workspaceUi.setNewLayerText(value),
        onAddScene: () => void candidate.previewAddScene(),
        onAddTextLayer: (sceneId) => void candidate.previewAddLayer(sceneId),
        onAddRectLayer: (sceneId) =>
          void candidate.previewAddRectLayer(sceneId),
        onRemoveScene: (sceneId) => requestRemoveSceneConfirmation(sceneId),
        onAddImageLayer: (sceneId, reference) =>
          void candidate.previewAddImageLayer(sceneId, reference),
      });

      const selected = selectionLabelKey(context.selection);
      const scenes = revisionController.revision?.composition?.scenes ?? [];
      const selectedScene =
        scenes.find(
          (scene) =>
            scene.id ===
            (context.selection.sceneId ??
              (context.selection.kind === "scene"
                ? context.selection.sceneId
                : null)),
        ) ??
        scenes[0] ??
        null;
      const canvasSpec = revisionController.revision?.composition?.canvas ?? {};
      const previewRevisionId =
        revisionController.revision?.revision_id ?? null;
      const previewFps = previewFpsFromGoal(project?.goal);
      const previewTarget = resolvePreviewFrameTarget({
        view: context.view,
        revisionId: previewRevisionId,
        composition: revisionController.revision?.composition,
        scenes,
        selectedSceneId: selectedScene?.id ?? null,
        resolvedTimeline: timelineController.resolved,
        playheadMs: context.playheadMs,
        fps: previewFps,
      });
      const previewScene = previewTarget?.scene ?? null;
      const previewFrameAtPlayhead =
        previewTarget?.mode === PREVIEW_FRAME_MODES.PLAYHEAD;
      // Real preview frames are requested only for the adopted revision.
      // Timeline view uses the Host-resolved placement at the current
      // playhead; other views keep the selected shot's derivable start frame.
      // Loading, failure, timeout or missing capability keep the approximate
      // editor preview instead of fabricating a frame.
      const previewFrameEntry = (() => {
        if (revisionController.state !== "ready") return null;
        // Playback ticks only update timecode/scrub (250ms, no full render).
        // A real frame at every tick would queue a preview job per tick, so
        // playback deliberately keeps the neutral approximate preview and
        // resolves the exact frame again on pause/stop (stop() renders).
        if (playback.isPlaying) return null;
        if (!previewTarget) return null;
        return previewFrameController.ensure({
          projectId: context.projectId,
          revisionId: previewRevisionId,
          frameIndex: previewTarget.frameIndex,
          fps: previewTarget.fps,
        });
      })();
      const stageScene =
        context.view === "timeline" ? previewScene : selectedScene;
      const reportPreviewFrameError = () => {
        if (!previewFrameEntry || !context.projectId) return;
        previewFrameController.reportMediaError({
          projectId: context.projectId,
          revisionId: previewFrameEntry.revisionId,
          frameIndex: previewFrameEntry.frameIndex,
          fps: previewFrameEntry.fps,
        });
      };
      const reportPreviewFrameLoaded = () => {
        if (!previewFrameEntry) return;
        previewFrameController.reportMediaLoad({
          revisionId: previewFrameEntry.revisionId,
          frameIndex: previewFrameEntry.frameIndex,
          fps: previewFrameEntry.fps,
        });
      };
      const selectedLayer =
        (selectedScene?.layers ?? []).find(
          (layer) => layer.id === context.selection.objectId,
        ) ?? null;
      const selectedFixedDuration =
        selectedScene?.duration?.kind === "fixed"
          ? selectedScene.duration.duration
          : null;
      const selectedTextLayer =
        (selectedScene?.layers ?? []).find(
          (layer) =>
            layer.id === context.selection.objectId &&
            layer.content?.kind === "text",
        ) ?? null;
      const shotTextLayers = (selectedScene?.layers ?? []).filter(
        (layer) => layer.content?.kind === "text",
      );
      // Storyboard shot editing always targets a narration text layer so a
      // scene card can be edited without selecting an individual layer first.
      const activeNarrationLayer =
        context.view === "storyboard"
          ? (selectedTextLayer ?? shotTextLayers[0] ?? null)
          : selectedTextLayer;
      const selectedTrack =
        context.selection.kind === "clip"
          ? ((revisionController.revision?.composition?.tracks ?? []).find(
              (track) => track.id === context.selection.trackId,
            ) ?? null)
          : null;
      const selectedTrackItem =
        selectedTrack?.items?.find(
          (item) => item.id === context.selection.clipId,
        ) ?? null;
      candidate.syncDefaults({
        selectedLayer,
        selectedScene,
        selectedFixedDuration,
        selectedTextLayer: activeNarrationLayer,
        revisionId: revisionController.revision?.revision_id ?? null,
      });
      candidate.syncClipTiming(
        selectedTrack,
        selectedTrackItem,
        revisionController.revision?.revision_id ?? null,
      );
      const selectShotTextLayer = (sceneId, layerId) => {
        void draftsController.flush();
        feedback.clear();
        context = selectContext(context, {
          kind: "object",
          sceneId,
          objectId: layerId,
        });
        rememberCurrentPosition();
        render();
      };
      const openShotAnimation = (sceneId) => {
        feedback.clear();
        context = selectContext(context, { kind: "scene", sceneId });
        context = switchViewContext(context, "animation");
        rememberCurrentPosition();
        render();
      };
      const moveShot = (sceneId, direction) => {
        feedback.clear();
        void candidate.previewMoveScene(sceneId, direction);
      };
      if (context.view === "brief") {
        projectOps.syncGoal(project);
        center.append(
          renderBriefWorkspace({
            document,
            copy,
            markFocusable,
            goal: project?.goal ?? null,
            draft: projectOps.goalDraft,
            saveState: projectOps.goalState,
            errorKey: projectOps.goalErrorKey,
            onFieldInput: (field, value) =>
              projectOps.setGoalField(field, value),
            onSaveGoal: () => void projectOps.saveGoal(project),
            onOpenStoryboard: () => changeView("storyboard"),
          }),
        );
      } else if (context.view === "storyboard") {
        center.append(
          renderScriptWorkspace({
            document,
            copy,
            markFocusable,
            scenes,
            selectedScene,
            selectedFrame: previewFrameEntry,
            onSelectedFrameLoad: reportPreviewFrameLoaded,
            onSelectedFrameError: reportPreviewFrameError,
            canvasSpec,
            checks: checksController.checks,
            onOpenAnimation: openShotAnimation,
            onAddScene: () => void candidate.previewAddScene(),
            onSelectScene: (sceneId) => {
              void draftsController.flush();
              context = selectContext(context, { kind: "scene", sceneId });
              rememberCurrentPosition();
              render();
            },
          }),
        );
      } else {
        center.append(
          ...renderStageCanvas({
            document,
            copy,
            view: context.view,
            canvasSpec,
            selection: context.selection,
            selectedScene: stageScene,
            mediaUrl,
            previewFrame: previewFrameEntry,
            previewFrameAtPlayhead,
            onPreviewFrameLoad: reportPreviewFrameLoaded,
            onPreviewFrameError: reportPreviewFrameError,
            revisionState: revisionController.state,
            unsupportedTrackCount: countUnsupportedRenderTracks(
              revisionController.revision?.composition?.tracks,
            ),
            draftTransform: candidate.transform,
            onDragLayer: (layerId, position) => {
              if (!stageScene) return;
              candidate.setTransformField("x", String(position.x));
              candidate.setTransformField("y", String(position.y));
              render();
            },
            onRetryPreviewFrame: () => {
              if (!previewFrameEntry || !context.projectId) return;
              previewFrameController.retry({
                projectId: context.projectId,
                revisionId: previewFrameEntry.revisionId,
                frameIndex: previewFrameEntry.frameIndex,
                fps: previewFrameEntry.fps,
              });
            },
            onSelectLayer: (layerId) => {
              if (!stageScene) return;
              context = selectContext(context, {
                kind: "object",
                sceneId: stageScene.id,
                objectId: layerId,
              });
              rememberCurrentPosition();
              render();
            },
          }),
        );
        if (context.view === "timeline") timelineController.ensure(context);
        const sceneTotalMs = scenes.reduce(
          (sum, scene) =>
            sum +
            (scene.duration?.kind === "fixed"
              ? durationSeconds(scene.duration.duration) * 1000
              : 0),
          0,
        );
        const resolvedTotalMs =
          context.view === "timeline" && timelineController.resolved
            ? durationSeconds(timelineController.resolved.total_duration) * 1000
            : 0;
        const totalMs =
          context.view === "timeline" && timelineController.resolved
            ? resolvedTotalMs
            : sceneTotalMs;
        const playheadMs =
          totalMs > 0 ? Math.min(context.playheadMs, totalMs) : 0;
        const currentSceneIndex = scenes.findIndex(
          (scene) => scene.id === selectedScene?.id,
        );
        const transportView = renderTransport({
          document,
          copy,
          markFocusable,
          totalMs,
          playheadMs,
          canvasSpec,
          isPlaying: playback.isPlaying,
          currentSceneIndex,
          sceneCount: scenes.length,
          onTogglePlayback: () => playback.toggle(),
          onPreviousScene: () => {
            void draftsController.flush();
            context = selectContext(context, {
              kind: "scene",
              sceneId: scenes[currentSceneIndex - 1].id,
            });
            rememberCurrentPosition();
            render();
          },
          onNextScene: () => {
            void draftsController.flush();
            context = selectContext(context, {
              kind: "scene",
              sceneId: scenes[currentSceneIndex + 1].id,
            });
            rememberCurrentPosition();
            render();
          },
          onScrub: (next) => {
            context = setPlayheadContext(context, next);
            rememberCurrentPosition();
            if (timelineView) timelineView.setPlayhead(next);
            scheduleScrubPreviewRender();
          },
        });
        center.append(transportView.transport);
        let timelineView = null;
        let timelineFallback = null;
        if (context.view === "timeline" && timelineController.resolved) {
          const draftClipStart = Number(candidate.clipStart);
          const draftClip =
            context.selection.kind === "clip" &&
            candidate.clipStart !== "" &&
            Number.isFinite(draftClipStart)
              ? {
                  trackId: context.selection.trackId,
                  clipId: context.selection.clipId,
                  startSeconds: draftClipStart,
                }
              : null;
          timelineView = renderTimeline({
            draftClip,
            document,
            copy,
            markFocusable,
            resolvedTimeline: timelineController.resolved,
            selection: context.selection,
            playheadMs,
            totalMs,
            collapsed: workspaceUi.timelineCollapsed,
            sceneTitleFor: (sceneId) => {
              const index = scenes.findIndex((scene) => scene.id === sceneId);
              return index >= 0
                ? sceneDisplayTitle(scenes[index], index + 1, copy)
                : null;
            },
            onToggleCollapse: () => {
              workspaceUi.toggleTimelineCollapsed();
              render();
            },
            onSelectScene: (sceneId) => {
              void draftsController.flush();
              feedback.clear();
              context = selectContext(context, { kind: "scene", sceneId });
              rememberCurrentPosition();
              render();
            },
            onSelectClip: (trackId, clipId) => {
              void draftsController.flush();
              feedback.clear();
              context = selectContext(context, {
                kind: "clip",
                trackId,
                clipId,
              });
              rememberCurrentPosition();
              render();
            },
            onMoveClip: (trackId, clipId, startSeconds) => {
              const dragTrack = (
                revisionController.revision?.composition?.tracks ?? []
              ).find((track) => track.id === trackId);
              const dragItem = dragTrack?.items?.find(
                (item) => item.id === clipId,
              );
              if (!dragTrack || !dragItem) return;
              void draftsController.flush();
              feedback.clear();
              context = selectContext(context, {
                kind: "clip",
                trackId,
                clipId,
              });
              candidate.syncClipTiming(
                dragTrack,
                dragItem,
                revisionController.revision?.revision_id ?? null,
              );
              candidate.setClipStart(String(startSeconds));
              rememberCurrentPosition();
              render();
            },
          });
        } else if (context.view === "timeline") {
          timelineFallback = element(document, "div");
          timelineFallback.className = "timeline timeline-state";
          timelineFallback.setAttribute("role", "status");
          timelineFallback.setAttribute("aria-live", "polite");
          timelineFallback.append(
            element(
              document,
              "p",
              copy(
                timelineController.state === "error"
                  ? (timelineController.errorKey ?? "timeline.loadFailed")
                  : "timeline.loading",
              ),
            ),
          );
          if (timelineController.state === "error") {
            const retry = element(document, "button", copy("timeline.retry"));
            retry.type = "button";
            retry.className = "primary";
            markFocusable(retry, "timeline.retry");
            retry.addEventListener("click", () =>
              timelineController.reload(context),
            );
            timelineFallback.append(retry);
          }
        }
        playback.setRefs({
          ...transportView.playbackRefs,
          playheads: timelineView?.playbackRefs?.playheads ?? [],
          playheadSpanMs: timelineView?.playbackRefs?.playheadSpanMs ?? 0,
        });
        if (timelineView) center.append(timelineView);
        if (timelineFallback) center.append(timelineFallback);
        center.append(element(document, "p", copy("stage.note")));
      }

      const inspectorHeader = element(document, "div");
      inspectorHeader.className = "inspector-head";
      if (context.view === "storyboard" && selectedScene) {
        const shotIndex = Math.max(
          0,
          scenes.findIndex((scene) => scene.id === selectedScene.id),
        );
        const shotKicker = element(
          document,
          "p",
          copy("scriptWorkspace.sequence", {
            index: shotNumber(shotIndex + 1),
          }),
        );
        shotKicker.className = "inspector-kicker";
        const shotTitle = element(
          document,
          "h2",
          sceneDisplayTitle(selectedScene, shotIndex + 1, copy),
        );
        const shotMeta = element(document, "div");
        shotMeta.className = "inspector-shot-meta";
        const range = sceneRangeMs(scenes, selectedScene.id);
        if (range) {
          const rangeText =
            range.endMs === null
              ? formatTimecode(range.startMs)
              : `${formatTimecode(range.startMs)} – ${formatTimecode(range.endMs)}`;
          const rangeNode = element(document, "span", rangeText);
          rangeNode.className = "inspector-target";
          shotMeta.append(rangeNode);
        }
        const shotIssueSummary = sceneIssueSummary(
          selectedScene.id,
          checksController.checks,
        );
        if (shotIssueSummary.count > 0) {
          const badge = element(
            document,
            "span",
            copy("storyboard.issueBadge", { count: shotIssueSummary.count }),
          );
          badge.className = `badge badge-${shotIssueSummary.worstSeverity === "error" ? "danger" : "warn"}`;
          shotMeta.append(badge);
        }
        inspectorHeader.append(shotKicker, shotTitle, shotMeta);
      } else {
        const inspectorKicker = element(
          document,
          "p",
          copy("inspector.kicker"),
        );
        inspectorKicker.className = "inspector-kicker";
        const inspectorTitle = element(
          document,
          "h2",
          copy(`panel.${context.view}`),
        );
        let inspectorTargetText = copy(selected.key, { id: selected.id });
        if (context.selection.kind === "scene" && selectedScene) {
          const sceneIndex = scenes.findIndex(
            (scene) => scene.id === selectedScene.id,
          );
          inspectorTargetText = sceneDisplayTitle(
            selectedScene,
            sceneIndex + 1,
            copy,
          );
        } else if (
          context.selection.kind === "object" &&
          selectedLayer &&
          selectedScene
        ) {
          const layerIndex = (selectedScene.layers ?? []).findIndex(
            (layer) => layer.id === selectedLayer.id,
          );
          inspectorTargetText = layerDisplayLabel(
            selectedLayer,
            layerIndex + 1,
            copy,
          );
        } else if (context.selection.kind === "clip") {
          inspectorTargetText = [
            selectedTrack ? trackDisplayLabel(selectedTrack, copy) : null,
            clipDisplayLabel(selectedTrackItem, 1, copy),
          ]
            .filter(Boolean)
            .join(" · ");
        }
        if (context.view === "brief") {
          inspectorHeader.append(inspectorKicker, inspectorTitle);
        } else {
          const inspectorTarget = element(document, "p", inspectorTargetText);
          inspectorTarget.className = "inspector-target";
          inspectorHeader.append(
            inspectorKicker,
            inspectorTitle,
            inspectorTarget,
          );
        }
      }
      const inspectorBody = element(document, "div");
      inspectorBody.className = "inspector-body";
      if (context.view === "brief") {
        inspectorBody.setAttribute("tabindex", "0");
        inspectorBody.setAttribute("role", "region");
        inspectorBody.setAttribute(
          "aria-label",
          copy("briefInspector.regionLabel"),
        );
      }
      right.append(inspectorHeader, inspectorBody);
      if (context.view === "brief") {
        inspectorBody.append(
          ...renderBriefInspector({
            document,
            copy,
            goal: project?.goal ?? null,
          }),
        );
      } else if (context.view === "storyboard") {
        appendShotInspector(inspectorBody, {
          document,
          copy,
          markFocusable,
          scenes,
          selectedScene,
          placementMode:
            revisionController.revision?.composition?.primary_scene_track
              ?.placement?.mode ?? null,
          canvasSpec,
          textLayers: shotTextLayers,
          activeTextLayer: activeNarrationLayer,
          candidateText: candidate.text,
          replacement: candidate.replacement,
          candidateDuration: candidate.duration,
          selectedFixedDuration,
          candidatePreview: candidate.preview,
          candidatePreviewKind: candidate.previewKind,
          onTextInput: (value) => candidate.setText(value),
          onTextSelectionChange: (start, end) =>
            candidate.setTextSelection(start, end),
          onReplacementInput: (value) => candidate.setReplacement(value),
          onReplaceSelection: (textInput) =>
            candidate.replaceInspectorSelection(textInput),
          onPreviewText: () => {
            if (!selectedScene || !activeNarrationLayer) return;
            void candidate.previewTextRewrite(
              selectedScene.id,
              activeNarrationLayer.id,
            );
          },
          onSelectTextLayer: selectShotTextLayer,
          onDurationInput: (value) => candidate.setDuration(value),
          onPreviewDuration: (scene) =>
            void candidate.previewSceneDuration(scene),
          onMoveScene: moveShot,
          onOpenAnimation: openShotAnimation,
        });
      } else if (context.view === "animation") {
        if (
          !selectedLayer &&
          selectedScene &&
          context.selection.kind === "scene"
        ) {
          if (selectedFixedDuration) {
            appendSceneDurationInspector(inspectorBody, {
              document,
              copy,
              markFocusable,
              selectedScene,
              selectedFixedDuration,
              candidateDuration: candidate.duration,
              candidatePreview: candidate.preview,
              candidatePreviewKind: candidate.previewKind,
              onDurationInput: (value) => candidate.setDuration(value),
              onPreviewDuration: (scene) =>
                void candidate.previewSceneDuration(scene),
            });
          } else {
            inspectorBody.append(
              element(document, "p", copy("inspector.selectTarget")),
            );
          }
        } else {
          appendAnimationInspector(inspectorBody, {
            document,
            copy,
            markFocusable,
            selectedScene,
            selectedLayer,
            layerIndex: Math.max(
              0,
              (selectedScene?.layers ?? []).findIndex(
                (layer) => layer.id === selectedLayer?.id,
              ),
            ),
            candidateOpacity: candidate.opacity,
            candidateTransform: candidate.transform,
            candidateOverlayRole: candidate.overlayRole,
            candidateOverlayClip: candidate.overlayClip,
            candidatePreview: candidate.preview,
            candidatePreviewKind: candidate.previewKind,
            candidateAnimationProperty: candidate.animationProperty,
            candidateAnimationSeconds: candidate.animationSeconds,
            candidateAnimationValue: candidate.animationValue,
            onOpacityInput: (value) => candidate.setOpacity(value),
            onPreviewOpacity: (sceneId, layerId) =>
              void candidate.previewLayerOpacity(sceneId, layerId),
            onTransformInput: (field, value) =>
              candidate.setTransformField(field, value),
            onPreviewTransform: (sceneId, layerId) =>
              void candidate.previewLayerTransform(sceneId, layerId),
            onOverlayRoleInput: (value) => candidate.setOverlayRole(value),
            onOverlayClipInput: (field, value) =>
              candidate.setOverlayClipField(field, value),
            onPreviewOverlayRole: (sceneId, layerId) =>
              void candidate.previewOverlayRole(sceneId, layerId),
            onPreviewOverlayClip: (sceneId, layerId) =>
              void candidate.previewOverlayClip(sceneId, layerId),
            onAnimationPropertyInput: (value) =>
              candidate.setAnimationProperty(value),
            onAnimationSecondsInput: (value) =>
              candidate.setAnimationSeconds(value),
            onAnimationValueInput: (value) =>
              candidate.setAnimationValue(value),
            onPreviewAnimation: (sceneId, layer) =>
              void candidate.previewAddAnimation(sceneId, layer),
            onPreviewRemoveAnimation: (sceneId, animationId) =>
              void candidate.previewRemoveAnimation(sceneId, animationId),
            onRemoveLayer: (sceneId, layerId) =>
              void candidate.previewRemoveLayer(sceneId, layerId),
          });
        }
      } else if (context.view === "timeline") {
        const projectAssetKeys = new Set(
          assetsController.projectAssets
            .filter((entry) => entry?.available !== false)
            .map((entry) => entry.reference ?? entry)
            .filter(
              (reference) => reference?.asset_id && reference?.content_hash,
            )
            .map(
              (reference) => `${reference.asset_id}:${reference.content_hash}`,
            ),
        );
        const linkedLibrary = assetsController.library.filter((entry) => {
          if (!entry || entry.available === false || !entry.asset) return false;
          return projectAssetKeys.has(
            `${entry.asset.asset_id}:${entry.asset.content_hash}`,
          );
        });
        const bindableAssets = {
          audio: linkedLibrary.filter((entry) =>
            String(entry.asset.media_type ?? "")
              .toLowerCase()
              .startsWith("audio/"),
          ),
          caption: linkedLibrary.filter((entry) => {
            const kind = String(entry.asset.media_type ?? "").toLowerCase();
            return kind.startsWith("text/") || kind === "application/x-subrip";
          }),
        };
        inspectorBody.append(
          ...renderTimelineInspector({
            document,
            copy,
            markFocusable,
            composition: revisionController.revision?.composition,
            scenes,
            selection: context.selection,
            timing: {
              start: candidate.clipStart,
              duration: candidate.clipDuration,
              sourceStart: candidate.clipSourceStart,
              sourceEnd: candidate.clipSourceEnd,
              trackMuted: candidate.clipTrackMuted,
              trackLocked: candidate.clipTrackLocked,
            },
            candidatePreview: candidate.preview,
            candidatePreviewKind: candidate.previewKind,
            onTimingStartInput: (value) => candidate.setClipStart(value),
            onTimingDurationInput: (value) => candidate.setClipDuration(value),
            onPreviewTiming: (trackId, item) =>
              void candidate.previewTrackItemTiming(trackId, item),
            onTimingSourceStartInput: (value) =>
              candidate.setClipSourceStart(value),
            onTimingSourceEndInput: (value) =>
              candidate.setClipSourceEnd(value),
            onPreviewSourceRange: (trackId, item) =>
              void candidate.previewTrackItemSourceRange(trackId, item),
            onTimingTrackMutedInput: (value) =>
              candidate.setClipTrackMuted(value),
            onTimingTrackLockedInput: (value) =>
              candidate.setClipTrackLocked(value),
            onPreviewTrackFlags: (trackId) =>
              void candidate.previewTrackFlags(trackId),
            onAddTrack: (kind) => void candidate.previewAddTrack(kind),
            onRemoveTrack: (trackId) =>
              void candidate.previewRemoveTrack(trackId),
            bindableAssets,
            onBindAsset: (trackId, asset) =>
              void candidate.previewBindTrackItem(trackId, asset),
            onRemoveTrackItem: (trackId, itemId) =>
              void candidate.previewRemoveTrackItem(trackId, itemId),
          }),
        );
      }

      if (workspaceUi.toolPanel) {
        const titleKey =
          workspaceUi.toolPanel === "checks"
            ? "checks.label"
            : workspaceUi.toolPanel === "export"
              ? "export.label"
              : "candidates.toolTitle";
        const tool = createToolDrawer({
          document,
          copy,
          titleKey,
          onClose: closeActiveToolPanel,
          markFocusable,
        });
        if (workspaceUi.toolPanel === "checks") {
          appendChecksInspector(tool.body, {
            document,
            copy,
            markFocusable,
            statusMessage,
            checks: checksController.checks,
            checkDetail: checksController.checkDetail,
            composition: revisionController.revision?.composition ?? null,
            assets: assetsController.projectAssets,
            onRefresh: () => void checksController.load(),
            onLocate: (issue) => locateIssue(issue),
            onRevalidate: (issue) => void checksController.revalidate(issue),
          });
        } else if (workspaceUi.toolPanel === "export") {
          appendExportPanel(tool.body, {
            document,
            copy,
            markFocusable,
            statusMessage,
            prepared: exportController.prepared,
            bound: exportController.bound,
            trackCount: countUnsupportedRenderTracks(
              revisionController.revision?.composition?.tracks,
            ),
            onPrepare: () => void exportController.prepare(),
            onReviewDrafts: () => {
              exportController.clearPrepared();
              workspaceUi.closeToolPanel();
              render();
              const draftField = root
                .querySelectorAll("[data-focus-key]")
                .find((node) => getFocusKey(node) === "draft.input");
              restoreFocus(root, "draft.input");
              if (
                draftField &&
                typeof draftField.scrollIntoView === "function"
              ) {
                draftField.scrollIntoView({ block: "center" });
              }
            },
            onContinue: () => void exportController.confirm(),
          });
        } else {
          appendCandidatePanel(tool.body, {
            document,
            copy,
            markFocusable,
            statusMessage,
            commandsJson: candidate.commandsJson,
            preview: candidate.preview,
            previewCommands: candidate.previewCommands,
            composition: revisionController.revision?.composition ?? null,
            state: candidate.state,
            errorKey: candidate.errorKey,
            errorText: candidate.errorText,
            onCommandsChange: (value) => candidate.setCommandsJson(value),
            onPreview: () => void candidate.previewCandidate(),
            onAdopt: () => void candidate.adoptCandidate(),
            onCancel: () => void candidate.dismissCandidate(),
            onLater: closeActiveToolPanel,
          });
        }
        toolDrawerNode = tool.drawer;
      }

      const visiblePanes =
        leftPaneOpen || projectMenu.menuOpen
          ? [left, center, right]
          : [center, right];
      if (workspaceUi.assistantOpen && aiSettings.configured) {
        const assistantSelectionText = (() => {
          if (context.selection.kind === "scene" && selectedScene) {
            const sceneIndex = scenes.findIndex(
              (scene) => scene.id === selectedScene.id,
            );
            return sceneDisplayTitle(selectedScene, sceneIndex + 1, copy);
          }
          if (context.selection.kind === "object" && selectedScene) {
            const layers = selectedScene.layers ?? [];
            const layerIndex = layers.findIndex(
              (layer) => layer.id === context.selection.objectId,
            );
            if (layerIndex >= 0)
              return layerDisplayLabel(
                layers[layerIndex],
                layerIndex + 1,
                copy,
              );
          }
          return copy(selected.key, { id: selected.id });
        })();
        assistantNode = renderAssistantDrawer({
          document,
          copy,
          markFocusable,
          pinned: assistantPinned,
          onTogglePin: () => {
            workspaceUi.toggleAssistantPinned();
            render();
          },
          selectionLabel: assistantSelectionText,
          ai: {
            configured: aiSettings.configured,
            baseUrl: aiSettings.baseUrl,
            model: aiSettings.model,
            state: assistant.state,
            result: assistant.result,
            errorKey: assistant.errorKey,
          },
          instruction: assistant.instruction,
          onInstructionChange: (value) => assistant.setInstruction(value),
          onGenerateCustom: () => void assistant.generate("custom"),
          onGenerate: (action) => void assistant.generate(action),
          onApply: () => assistant.apply(),
          onDismiss: () => assistant.dismiss(),
          onManual: () => {
            workspaceUi.setAssistantOpen(false);
            render();
            restoreFocus(root, "inspector.text");
          },
          onClose: () => {
            workspaceUi.setAssistantOpen(false);
            render();
            restoreFocus(root, "assistant.open");
          },
        });
        editorbody.append(...visiblePanes, assistantNode);
      } else {
        editorbody.append(...visiblePanes);
      }
      if (toolDrawerNode) editorbody.append(toolDrawerNode);
    }
    root.append(header, rail, projectbar, editorbody, statusBar);
    if (feedbackToast) root.append(feedbackToast);
    if (pendingSceneRemovalId) {
      for (const node of [header, rail, projectbar, editorbody, statusBar]) {
        node.inert = true;
        node.setAttribute("aria-hidden", "true");
      }
      root.append(
        renderConfirmDialog({
          document,
          markFocusable,
          title: copy("modal.removeScene.title"),
          message: copy("modal.removeScene.message", {
            id: pendingSceneRemovalId,
          }),
          confirmLabel: copy("modal.removeScene.confirm"),
          cancelLabel: copy("modal.removeScene.cancel"),
          onCancel: cancelRemoveSceneConfirmation,
          onConfirm: confirmRemoveScenePreview,
        }),
      );
    }
    const pageOverlay = (() => {
      if (projectMenu.menuOpen && menuOverlayNode) {
        return {
          key: "menu",
          node: menuOverlayNode,
          initialKey: "project.menu.close",
          trap: false,
        };
      }
      if (workspaceUi.toolPanel && toolDrawerNode) {
        return {
          key: `tool:${workspaceUi.toolPanel}`,
          node: toolDrawerNode,
          initialKey: "tool.close",
          trap: true,
        };
      }
      if (workspaceUi.assistantOpen && !assistantPinned && assistantNode) {
        return {
          key: "assistant",
          node: assistantNode,
          initialKey: "assistant.close",
          trap: false,
        };
      }
      return null;
    })();
    const overlayEntering =
      Boolean(pageOverlay) && pageOverlay.key !== overlayFocusState.key;
    if (overlayEntering) markOverlayEntering(pageOverlay.node);
    overlayFocusState = {
      key: pageOverlay?.key ?? null,
      node: pageOverlay?.node ?? null,
      trapNode: pageOverlay?.trap ? pageOverlay.node : null,
    };
    restoreFocus(root, activeFocusKey);
    if (
      pageOverlay &&
      (overlayEntering || !isWithin(pageOverlay.node, document.activeElement))
    ) {
      focusOverlayInitial(pageOverlay.node, pageOverlay.initialKey);
    }
  }

  function changeView(view) {
    feedback.clear();
    pendingSceneRemovalId = null;
    context = switchViewContext(context, view);
    if (view === "timeline" && assetsController.libraryState === "idle") {
      void assetsController.loadLibrary();
    }
    if (view === "timeline" && assetsController.libraryState === "idle") {
      void assetsController.loadLibrary();
    }
    rememberCurrentPosition();
    render();
  }

  function select(selection) {
    feedback.clear();
    context = selectContext(context, selection);
    rememberCurrentPosition();
    render();
  }

  function requestRemoveSceneConfirmation(sceneId) {
    if (!sceneId) return;
    pendingSceneRemovalId = sceneId;
    render();
    restoreFocus(root, "modal.cancel");
  }

  function cancelRemoveSceneConfirmation() {
    pendingSceneRemovalId = null;
    render();
    restoreFocus(root, "scene.remove");
  }

  function confirmRemoveScenePreview() {
    const sceneId = pendingSceneRemovalId;
    pendingSceneRemovalId = null;
    render();
    if (sceneId) void candidate.previewRemoveScene(sceneId);
  }

  function locateIssue(issue) {
    const selection = selectionForCheckTarget(issue?.target);
    if (!selection) {
      feedback.set("checks.locateUnsupported");
      return;
    }
    feedback.clear();
    select(selection);
  }

  async function switchProject(project) {
    pendingSceneRemovalId = null;
    if (
      draftsController.saveState === "saving" ||
      draftsController.saveState === "failed"
    ) {
      await draftsController.flush();
      if (draftsController.saveState === "failed") {
        feedback.set("drafts.saveFailedSwitch");
        return false;
      }
    }
    rememberCurrentPosition({ immediate: true });
    context = switchProjectContext(context, project);
    const savedPosition = readProjectPosition(
      storage,
      runtimeWorkspaceId,
      actorId,
      project.projectId,
    );
    if (savedPosition) {
      context = {
        ...context,
        view: savedPosition.view,
        selection: savedPosition.selection,
        playheadMs: savedPosition.playheadMs,
      };
    }
    rememberProjectPosition(
      storage,
      runtimeWorkspaceId,
      actorId,
      project.projectId,
      {
        view: context.view,
        selection: context.selection,
        playheadMs: context.playheadMs,
      },
    );
    if (context.revisionId && typeof bridge?.getResumePosition === "function") {
      const switchedGeneration = context.generation;
      let remote = null;
      try {
        remote = await bridge.getResumePosition({
          actorId,
          projectId: project.projectId,
        });
      } catch {
        remote = null;
      }
      if (context.projectId !== project.projectId) return false;
      if (
        remote &&
        context.generation === switchedGeneration &&
        remote.revisionId === context.revisionId
      ) {
        context = {
          ...context,
          view: remote.view,
          selection: remote.selection,
          playheadMs: remote.playheadMs,
        };
        rememberProjectPosition(
          storage,
          runtimeWorkspaceId,
          actorId,
          project.projectId,
          {
            view: context.view,
            selection: context.selection,
            playheadMs: context.playheadMs,
          },
        );
      }
    }
    checksController.reset();
    exportController.reset();
    feedback.reset();
    draftsController.reset();
    candidate.resetForProjectSwitch();
    assistant.reset();
    projectMenu.reset();
    revisionController.reset();
    timelineController.reset();
    deliveriesController.reset();
    deliveryReview.reset();
    assetsController.reset();
    assetDetailController.reset();
    jobsController.reset();
    previewFrameController.reset();
    projectOps.resetForProjectSwitch();
    workspaceUi.resetForProjectSwitch();
    playback.reset();
    render();
    void draftsController.load();
    void projectMenu.loadVersions();
    void deliveriesController.loadCurrent();
    void revisionController.loadRevision();
    void assetsController.loadProjectAssets();
    if (
      context.view === "timeline" &&
      assetsController.libraryState === "idle"
    ) {
      void assetsController.loadLibrary();
    }
    if (
      context.view === "timeline" &&
      assetsController.libraryState === "idle"
    ) {
      void assetsController.loadLibrary();
    }
    return true;
  }

  function setLocale(locale) {
    if (!SUPPORTED_LOCALES.includes(locale)) return;
    context = { ...context, locale };
    render();
  }

  function toolFocusKey(panel) {
    return panel === "checks"
      ? "tool.checks"
      : panel === "export"
        ? "tool.export"
        : panel === "candidate"
          ? "tool.candidate"
          : null;
  }

  function closeActiveToolPanel() {
    const key = toolFocusKey(workspaceUi.toolPanel);
    workspaceUi.closeToolPanel();
    render();
    if (key) restoreFocus(root, key);
  }
  function undoWithFeedback() {
    void candidate.undoLast().then((done) => {
      if (done) feedback.set("history.undone");
    });
  }

  function redoWithFeedback() {
    void candidate.redoLast().then((done) => {
      if (done) feedback.set("history.redone");
    });
  }

  async function loadWorkspace() {
    await workspaceProjects.load();
    if (workspaceProjects.status !== "ready" || context.projectId) return;
    const hostLatest = [...workspaceProjects.projects]
      .filter((item) => item.resumePosition?.updatedAtMs != null)
      .sort(
        (left, right) =>
          (right.resumePosition.updatedAtMs ?? 0) -
          (left.resumePosition.updatedAtMs ?? 0),
      )[0];
    const lastProjectId =
      hostLatest?.projectId ??
      lastSessionProjectId(storage, runtimeWorkspaceId, actorId);
    const project = workspaceProjects.projects.find(
      (item) => item.projectId === lastProjectId,
    );
    if (project) await switchProject(project);
  }

  render();
  const keydownTarget =
    typeof document.addEventListener === "function" ? document : root;
  if (keydownTarget && typeof keydownTarget.addEventListener === "function") {
    keydownTarget.addEventListener("keydown", (event) => {
      const target = event?.target;
      const targetTag =
        typeof target?.tagName === "string" ? target.tagName.toLowerCase() : "";
      const textEditing =
        target?.isContentEditable === true ||
        ["input", "textarea", "select"].includes(targetTag);
      if (pendingSceneRemovalId) {
        if (event?.key === "Escape") {
          event.preventDefault?.();
          cancelRemoveSceneConfirmation();
        } else if (event?.key === "Tab") {
          const keys = ["modal.cancel", "modal.confirm"];
          const currentKey = getFocusKey(document.activeElement);
          const index = keys.indexOf(currentKey);
          const nextIndex =
            index < 0
              ? event.shiftKey
                ? keys.length - 1
                : 0
              : (index + (event.shiftKey ? -1 : 1) + keys.length) % keys.length;
          event.preventDefault?.();
          restoreFocus(root, keys[nextIndex]);
        }
        return;
      }
      if (event?.key === "Tab" && overlayFocusState.trapNode) {
        const handled = cycleFocus(overlayFocusState.trapNode, {
          backwards: event.shiftKey === true,
          active: document.activeElement,
        });
        if (handled) {
          event.preventDefault?.();
          return;
        }
      }
      if ((event?.ctrlKey || event?.metaKey) && !event.altKey && !textEditing) {
        const key = String(event.key ?? "").toLowerCase();
        const wantsUndo = key === "z" && !event.shiftKey;
        const wantsRedo = (key === "z" && event.shiftKey) || key === "y";
        if (wantsUndo && candidate.canUndo) {
          event.preventDefault?.();
          undoWithFeedback();
          return;
        }
        if (wantsRedo && candidate.canRedo) {
          event.preventDefault?.();
          redoWithFeedback();
          return;
        }
      }
      if (event?.key !== "Escape") return;
      if (projectMenu.menuOpen) {
        projectMenu.closeMenu();
        render();
        restoreFocus(root, "project.menu");
      } else if (workspaceUi.toolPanel) {
        closeActiveToolPanel();
      } else if (workspaceUi.assistantOpen) {
        workspaceUi.setAssistantOpen(false);
        render();
        restoreFocus(root, "assistant.open");
      }
    });
  }
  if (typeof globalThis.addEventListener === "function") {
    const flushDraftOnLeave = () => {
      rememberCurrentPosition({ immediate: true });
      void draftsController.flush();
    };
    globalThis.addEventListener("pagehide", flushDraftOnLeave);
    globalThis.addEventListener("beforeunload", flushDraftOnLeave);
  }

  return {
    getState: () => ({
      context,
      projects: workspaceProjects.projects,
      status: workspaceProjects.status,
    }),
    load: () => loadWorkspace(),
    changeView,
    select,
    switchProject,
    loadChecks: () => checksController.load(),
    revalidateIssue: (issue) => checksController.revalidate(issue),
    locateIssue,
    prepareExport: () => exportController.prepare(),
    confirmExport: () => exportController.confirm(),
    reloadProjects: () => workspaceProjects.reloadProjects(),
    renameProject: (project) => projectOps.rename(project),
    copyProject: (project) => projectOps.copyProject(project),
    changeProjectState: (project, state) =>
      projectOps.changeState(project, state),
    createNewProject: () => projectOps.createNewProject(),
    loadDrafts: () => draftsController.load(),
    loadNamedVersions: () => projectMenu.loadVersions(),
    saveNamedVersion: () => projectMenu.saveVersion(),
    restoreNamedVersion: (version) => projectMenu.restoreVersion(version),
    createProjectBackup: () => projectMenu.createBackup(),
    restoreProjectBackup: () => projectMenu.restoreBackup(),
    loadDeliveries: () => deliveriesController.loadCurrent(),
    loadAllDeliveries: () => deliveriesController.loadAll(),
    loadAssetLibrary: () => assetsController.loadLibrary(),
    loadJobs: () => jobsController.load(),
    cancelJobAction: (job) => jobsController.cancel(job),
    toggleJobDetail: (job) => jobsController.toggleDetail(job),
    loadRevision: () => revisionController.loadRevision(),
    loadProjectAssets: () => assetsController.loadProjectAssets(),
    toggleAssetReference: (asset, attached, purpose = "editing") =>
      assetsController.toggleReference(asset, attached, purpose),
    toggleProjectMenu: () => projectMenu.toggleMenu(),
    saveDraftNow: () => draftsController.save(),
    discardRecoveryCopy: () => draftsController.discardRecovery(),
    previewCandidate: () => candidate.previewCandidate(),
    previewTextRewrite: (sceneId, layerId) =>
      candidate.previewTextRewrite(sceneId, layerId),
    previewSceneDuration: (scene) => candidate.previewSceneDuration(scene),
    previewAddScene: () => candidate.previewAddScene(),
    previewAddLayer: (sceneId) => candidate.previewAddLayer(sceneId),
    previewAddRectLayer: (sceneId) => candidate.previewAddRectLayer(sceneId),
    previewAddImageLayer: (sceneId, reference) =>
      candidate.previewAddImageLayer(sceneId, reference),
    previewRemoveLayer: (sceneId, layerId) =>
      candidate.previewRemoveLayer(sceneId, layerId),
    previewRemoveScene: (sceneId) => candidate.previewRemoveScene(sceneId),
    previewLayerOpacity: (sceneId, layerId) =>
      candidate.previewLayerOpacity(sceneId, layerId),
    previewLayerTransform: (sceneId, layerId) =>
      candidate.previewLayerTransform(sceneId, layerId),
    replaceInspectorSelection: (input) =>
      candidate.replaceInspectorSelection(input),
    adoptCandidate: () => candidate.adoptCandidate(),
    dismissCandidate: () => candidate.dismissCandidate(),
    setLocale,
    destroy: () => {
      if (scrubPreviewTimer !== null)
        globalThis.clearTimeout(scrubPreviewTimer);
      scrubPreviewTimer = null;
      globalThis.removeEventListener?.("focus", onPreviewWindowFocus);
      playback.destroy();
      root?.replaceChildren();
    },
  };
}

async function bootstrap() {
  const internals = window.__TAURI_INTERNALS__;
  const invoke = internals?.invoke;
  if (window.__AUTOV_HOST__) {
    createWorkbench({
      bridge: window.__AUTOV_HOST__,
      document,
      actorId: window.__AUTOV_ACTOR__,
    }).load();
    return;
  }
  if (typeof invoke === "function") {
    try {
      const context = await invoke.call(internals, "workbench_context");
      const bridge = createTauriBridge(
        (command, args) => invoke.call(internals, command, args),
        { workspaceId: context.workspace_id },
      );
      createWorkbench({
        bridge,
        document,
        actorId: context.actor_id,
        workspaceId: context.workspace_id,
        previewFonts: workbenchPreviewFonts(context),
      }).load();
      return;
    } catch {
      // Fall through to the localized Host-missing state.
    }
  }
  createWorkbench({
    bridge: undefined,
    document,
    actorId: window.__AUTOV_ACTOR__,
  }).load();
}

if (typeof document !== "undefined" && typeof window !== "undefined") {
  void bootstrap();
}
