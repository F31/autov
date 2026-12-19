import { SUPPORTED_LOCALES, t } from "./i18n.mjs";
import {
  VIEWS,
  createEditorContext,
  isCurrentResponse,
  select as selectContext,
  selectionLabelKey,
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
export function createWorkbench({ bridge, document, actorId, storage: storageOption }) {
  const storage = storageOption ?? (typeof globalThis.localStorage !== "undefined" ? globalThis.localStorage : null);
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
  let candidateCommandsJson = "";
  let candidatePreview = null;
  let candidateState = "idle";
  let projectMenuOpen = false;
  let namedVersions = [];
  let deliveries = null;
  let deliveriesState = "idle";

  const copy = (key, params) => t(context.locale, key, params ?? {});

  function render() {
    if (!root) return;
    const activeFocusKey = getFocusKey(document.activeElement);
    root.replaceChildren();
    document.title = copy("app.title");
    document.documentElement.lang = context.locale;
    const header = element(document, "header");
    header.append(element(document, "h1", copy("app.title")), element(document, "p", copy("app.subtitle")));

    const language = element(document, "select");
    markFocusable(language, "locale");
    language.setAttribute("aria-label", copy("language.label"));
    for (const locale of SUPPORTED_LOCALES) {
      const option = element(document, "option", locale);
      option.value = locale;
      option.selected = locale === context.locale;
      language.append(option);
    }
    language.addEventListener("change", () => setLocale(language.value));
    header.append(language);

    const projectSelect = element(document, "select");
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

    const nav = element(document, "nav");
    for (const view of VIEWS) {
      const button = element(document, "button", copy(`nav.${view}`));
      markFocusable(button, `view.${view}`);
      button.type = "button";
      button.setAttribute("aria-pressed", String(view === context.view));
      button.addEventListener("click", () => changeView(view));
      nav.append(button);
    }

    const main = element(document, "main");
    setBusy(main, isBusy(saveState, candidateState));
    if (status === "loading") main.textContent = copy("status.loading");
    if (status === "hostMissing") {
      main.textContent = copy("status.hostMissing");
    }
    if (status === "loadFailed") {
      main.append(element(document, "p", copy("status.loadFailed")));
      const retry = element(document, "button", copy("status.retry"));
      retry.type = "button";
      retry.addEventListener("click", () => void load());
      main.append(retry);
    }
    if (status === "ready") {
      if (!context.projectId) {
        main.append(element(document, "p", copy("editor.noProject")));
      } else {
        const revision = context.revisionNumber === null
          ? copy("editor.noRevision")
          : copy("editor.revision", { number: context.revisionNumber });
        const selected = selectionLabelKey(context.selection);
        main.append(
          element(document, "p", revision),
          element(document, "h2", copy(`panel.${context.view}`)),
          element(document, "p", copy(selected.key, { id: selected.id }))
        );
        const project = projects.find((item) => item.projectId === context.projectId);
        const menuButton = element(document, "button", `${project?.name ?? ""} ▾`);
        markFocusable(menuButton, "project.menu");
        menuButton.type = "button";
        menuButton.setAttribute("aria-label", copy("menu.open", { name: project?.name ?? "" }));
        menuButton.setAttribute("aria-expanded", String(projectMenuOpen));
        menuButton.addEventListener("click", () => void toggleProjectMenu());
        main.append(menuButton);
        if (projectMenuOpen) {
          main.append(element(document, "h3", copy("menu.title")));
          main.append(element(document, "p", revision));
          main.append(element(document, "h4", copy("drafts.label")));
          main.append(element(document, "p", drafts.length === 0
            ? copy("drafts.none")
            : copy("drafts.count", { count: drafts.length })));
          main.append(element(document, "h4", copy("menu.versions")));
          if (namedVersions.length === 0) {
            main.append(element(document, "p", copy("menu.noVersions")));
          } else {
            for (const version of namedVersions) {
              main.append(element(document, "p", copy("menu.versionItem", {
                label: version.label,
                revision: version.revision_id
              })));
            }
          }
          main.append(element(document, "h4", copy("menu.deliveries")));
          if (deliveriesState === "loading") {
            main.append(statusMessage(document, copy("menu.deliveriesLoading")));
          } else if (deliveriesState === "failed") {
            main.append(statusMessage(document, copy("menu.deliveriesUnavailable")));
          } else if (Array.isArray(deliveries)) {
            if (deliveries.length === 0) {
              main.append(element(document, "p", copy("menu.noDeliveries")));
            } else {
              for (const report of deliveries) {
                main.append(element(document, "p", copy("menu.deliveryItem", {
                  id: report.acceptance_id,
                  status: copy(`menu.deliveryStatus.${report.delivery_status}`)
                })));
              }
            }
          }
          const closeMenu = element(document, "button", copy("menu.close"));
          markFocusable(closeMenu, "project.menu.close");
          closeMenu.type = "button";
          closeMenu.addEventListener("click", () => {
            projectMenuOpen = false;
            render();
          });
          main.append(closeMenu);
        }
        const draftCount = project?.draftSummary?.draft_count;
        main.append(element(document, "p", draftCount === undefined ? copy("drafts.none") : copy("drafts.count", { count: draftCount })));
        main.append(element(document, "h3", copy("drafts.label")));
        if (drafts.length === 0) {
          main.append(element(document, "p", copy("drafts.none")));
        } else {
          for (const draft of drafts) {
            main.append(element(document, "p", copy("drafts.item", { id: draft.draft_id, seq: draft.draft_seq })));
          }
        }
        const draftInput = element(document, "textarea");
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
        main.append(draftInput);
        const saveButton = element(document, "button", copy("drafts.save"));
        markFocusable(saveButton, "draft.save");
        saveButton.type = "button";
        saveButton.disabled = saveState === "saving" || draftText.trim().length === 0;
        saveButton.addEventListener("click", () => void saveDraftNow());
        main.append(saveButton);
        if (saveState === "saving") main.append(statusMessage(document, copy("drafts.saving")));
        if (saveState === "saved") {
          main.append(statusMessage(document, copy("drafts.saved")));
          main.append(statusMessage(document, copy("drafts.savedUnadopted")));
        }
        if (saveState === "failed") main.append(statusMessage(document, copy("drafts.saveFailed")));
        if (recoveredNotice) main.append(statusMessage(document, copy("drafts.recoveryFound")));
        main.append(element(document, "h3", copy("candidates.title")));
        const candidateInput = element(document, "textarea");
        markFocusable(candidateInput, "candidate.input");
        candidateInput.setAttribute("aria-label", copy("candidates.commandsLabel"));
        candidateInput.placeholder = copy("candidates.commandsLabel");
        candidateInput.value = candidateCommandsJson;
        candidateInput.addEventListener("input", () => {
          candidateCommandsJson = candidateInput.value;
        });
        main.append(candidateInput);
        const previewButton = element(document, "button", copy("candidates.preview"));
        markFocusable(previewButton, "candidate.preview");
        previewButton.type = "button";
        previewButton.addEventListener("click", () => void previewCandidate());
        main.append(previewButton);
        if (candidatePreview) {
          main.append(element(document, "p", copy("candidates.changed", {
            count: candidatePreview.changed_objects?.length ?? 0
          })));
          const adoptButton = element(document, "button", copy("candidates.adopt"));
          markFocusable(adoptButton, "candidate.adopt");
          adoptButton.type = "button";
          adoptButton.addEventListener("click", () => void adoptCandidate());
          const cancelButton = element(document, "button", copy("candidates.cancel"));
          markFocusable(cancelButton, "candidate.cancel");
          cancelButton.type = "button";
          cancelButton.addEventListener("click", () => void dismissCandidate());
          main.append(adoptButton, cancelButton);
        }
        for (const state of ["adopting", "adopted", "dismissed", "failed"]) {
          if (candidateState === state) main.append(statusMessage(document, copy(`candidates.${state}`)));
        }
        if (interactionError) main.append(statusMessage(document, copy(interactionError)));
        const checkButton = element(document, "button", copy("checks.refresh"));
        markFocusable(checkButton, "checks.refresh");
        checkButton.type = "button";
        checkButton.addEventListener("click", () => void loadChecks());
        main.append(checkButton);
        if (checks === null) {
          main.append(statusMessage(document, copy("checks.notRun")));
        } else if (checks.stale) {
          main.append(statusMessage(document, copy("checks.stale")));
        } else if (checks.passed) {
          main.append(statusMessage(document, copy("checks.passed")));
        } else {
          main.append(statusMessage(document, copy("checks.blocked")));
          main.append(element(document, "p", copy("checks.count", { count: checks.counts?.total ?? 0 })));
        }
        const issueList = checks ? [...(checks.issues ?? []), ...(checks.draft_issues ?? [])] : [];
        if (issueList.length > 0) {
          main.append(element(document, "h3", copy("checks.issuesTitle")));
          for (const issue of issueList) {
            const row = element(document, "p");
            row.append(element(document, "span", issue.rule_id));
            const identity = targetIdentity(issue.target);
            row.append(element(document, "span", ` · ${copy(`checks.target.${identity.kind}`)} ${identity.id} · `));
            const recheckButton = element(document, "button", copy("checks.recheck"));
            markFocusable(recheckButton, `check.recheck.${issue.issue_id}`);
            recheckButton.type = "button";
            recheckButton.addEventListener("click", () => void revalidateIssue(issue));
            row.append(recheckButton);
            main.append(row);
          }
        }
        if (checkDetail) {
          main.append(statusMessage(document, copy("checks.detail", {
            disposition: copy(`checks.disposition.${checkDetail.disposition}`)
          })));
        }
        const exportButton = element(document, "button", copy("export.prepare"));
        markFocusable(exportButton, "export.prepare");
        exportButton.type = "button";
        exportButton.addEventListener("click", () => void prepareExport());
        main.append(exportButton);
        if (exportPrepared) {
          if (exportPrepared.draft_count > 0) {
            main.append(statusMessage(document, copy("export.draftWarning", { count: exportPrepared.draft_count })));
            const saveDrafts = element(document, "button", copy("export.reviewDrafts"));
            saveDrafts.type = "button";
            saveDrafts.addEventListener("click", () => {
              exportPrepared = null;
              render();
            });
            main.append(saveDrafts);
            const continueButton = element(document, "button", copy("export.continueAdopted"));
            markFocusable(continueButton, "export.continue");
            continueButton.type = "button";
            continueButton.addEventListener("click", () => void confirmExport());
            main.append(continueButton);
          } else {
            const continueButton = element(document, "button", copy("export.continueAdopted"));
            markFocusable(continueButton, "export.continue");
            continueButton.type = "button";
            continueButton.addEventListener("click", () => void confirmExport());
            main.append(continueButton);
          }
        }
        if (exportBound) {
          main.append(statusMessage(document, copy("export.bound", { number: exportBound.revision_number })));
        }
      }
    }
    root.append(header, projectSelect, nav, main);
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
    candidateCommandsJson = "";
    candidatePreview = null;
    candidateState = "idle";
    projectMenuOpen = false;
    namedVersions = [];
    deliveries = null;
    deliveriesState = "idle";
    render();
    void loadDrafts();
    void loadNamedVersions();
    void loadDeliveries();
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
      clearRecoveryCopy(storage, actorId, projectId);
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) saveState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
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
      candidateState = "idle";
    } catch {
      if (isCurrentResponse(context, startGeneration, projectId)) candidateState = "failed";
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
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
    if (!context.projectId || !bridge) return;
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
  return {
    getState: () => ({ context, projects, status }),
    load,
    changeView,
    select,
    switchProject,
    loadChecks,
    revalidateIssue,
    prepareExport,
    confirmExport,
    reloadProjects,
    loadDrafts,
    loadNamedVersions,
    loadDeliveries,
    toggleProjectMenu,
    saveDraftNow,
    previewCandidate,
    adoptCandidate,
    dismissCandidate,
    setLocale,
    destroy: () => root?.replaceChildren()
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
      createWorkbench({ bridge, document, actorId: context.actor_id }).load();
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
