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

function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/**
 * Dynamic workbench shell. Every project name, revision and empty state comes
 * from the Host bridge; no project data is embedded in the frontend.
 */
export function createWorkbench({ bridge, document, actorId }) {
  let root = document.getElementById("app");
  let context = createEditorContext({ locale: "zh-CN" });
  let projects = [];
  let status = "loading";

  const copy = (key, params) => t(context.locale, key, params ?? {});

  function render() {
    if (!root) return;
    root.replaceChildren();
    document.title = copy("app.title");
    document.documentElement.lang = context.locale;
    const header = element(document, "header");
    header.append(element(document, "h1", copy("app.title")), element(document, "p", copy("app.subtitle")));

    const language = element(document, "select");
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
      button.type = "button";
      button.setAttribute("aria-pressed", String(view === context.view));
      button.addEventListener("click", () => changeView(view));
      nav.append(button);
    }

    const main = element(document, "main");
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
        const draftCount = project?.draftSummary?.draft_count;
        main.append(element(document, "p", draftCount === undefined ? copy("drafts.none") : copy("drafts.count", { count: draftCount })));
      }
    }
    root.append(header, projectSelect, nav, main);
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
    setLocale,
    destroy: () => root?.replaceChildren()
  };
}

if (typeof document !== "undefined" && typeof window !== "undefined") {
  const invoke = window.__TAURI_INTERNALS__?.invoke;
  const bridge =
    window.__AUTOV_HOST__ ??
    (typeof invoke === "function" && window.__AUTOV_WORKSPACE__
      ? createTauriBridge((command, args) => invoke.call(window.__TAURI_INTERNALS__, command, args), {
          workspaceId: window.__AUTOV_WORKSPACE__
        })
      : undefined);
  createWorkbench({ bridge, document, actorId: window.__AUTOV_ACTOR__ }).load();
}
