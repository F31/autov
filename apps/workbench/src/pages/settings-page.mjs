import { element } from "../dom.mjs";
/**
 * Settings view. Caller owns runtime dependencies and locale state; this view
 * only produces DOM nodes from the passed-in dynamic values.
 */
export function renderSettingsPage({
  document,
  copy,
  markFocusable,
  statusMessage,
  supportedLocales,
  locale,
  workspaceId,
  actorId,
  storageAvailable,
  onLocaleChange,
  localAi = null,
  onAiEnabledChange = () => {},
  onAiBaseUrlChange = () => {},
  onAiModelChange = () => {},
  onSaveAi = () => {}
}) {
  const nodes = [];
  nodes.push(element(document, "h1", copy("settings.title")));
  nodes.push(element(document, "p", copy("settings.subtitle")));
  nodes.push(element(document, "h2", copy("settings.runtime")));
  nodes.push(element(document, "p", copy("settings.workspace", { id: workspaceId ?? "—" })));
  nodes.push(element(document, "p", copy("settings.actor", { actor: actorId })));
  nodes.push(element(document, "h2", copy("settings.language")));
  const language = element(document, "select");
  language.className = "locale-select settings-language";
  language.setAttribute("aria-label", copy("language.label"));
  markFocusable(language, "settings.locale");
  for (const supported of supportedLocales) {
    const option = element(document, "option", supported);
    option.value = supported;
    option.selected = supported === locale;
    language.append(option);
  }
  language.addEventListener("change", () => onLocaleChange(language.value));
  nodes.push(language);
  nodes.push(element(document, "p", copy("settings.privacyText")));
  nodes.push(element(document, "h2", copy("settings.storageTitle")));
  nodes.push(element(document, "p", copy(storageAvailable ? "settings.storageAvailable" : "settings.storageUnavailable")));
  nodes.push(element(document, "h2", copy("settings.aiTitle")));
  if (!localAi?.configured) nodes.push(element(document, "p", copy("settings.aiNotConnected")));
  if (localAi) {
    nodes.push(element(document, "h3", copy("settings.aiLocalTitle")));
    nodes.push(element(document, "p", copy("settings.aiScope")));
    const enabled = element(document, "input");
    enabled.type = "checkbox";
    enabled.checked = localAi.enabled === true;
    enabled.setAttribute("aria-label", copy("settings.aiEnable"));
    enabled.addEventListener("change", () => onAiEnabledChange(enabled.checked));
    const enabledLabel = element(document, "label");
    enabledLabel.append(enabled, element(document, "span", copy("settings.aiEnable")));
    const baseUrl = element(document, "input");
    baseUrl.type = "url";
    baseUrl.className = "field";
    baseUrl.value = localAi.baseUrl ?? "";
    baseUrl.placeholder = "http://127.0.0.1:11434/v1";
    baseUrl.setAttribute("aria-label", copy("settings.aiBaseUrl"));
    baseUrl.addEventListener("input", () => onAiBaseUrlChange(baseUrl.value));
    const model = element(document, "input");
    model.type = "text";
    model.className = "field";
    model.value = localAi.model ?? "";
    model.setAttribute("aria-label", copy("settings.aiModel"));
    model.addEventListener("input", () => onAiModelChange(model.value));
    const save = element(document, "button", copy("settings.aiSave"));
    save.type = "button";
    save.addEventListener("click", () => onSaveAi());
    nodes.push(enabledLabel, baseUrl, model, save);
    if (localAi.configured) {
      nodes.push(element(document, "p", copy("settings.aiReady", { endpoint: localAi.baseUrl, model: localAi.model })));
    }
    for (const state of ["saved", "invalid", "invalid_saved", "storage_failed"]) {
      if (localAi.state === state) nodes.push(statusMessage(document, copy(`settings.ai${state === "invalid_saved" ? "InvalidSaved" : state === "storage_failed" ? "StorageFailed" : state === "saved" ? "Saved" : "Invalid"}`)));
    }
  }
  return nodes;
}
