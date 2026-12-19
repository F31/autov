function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/**
 * Settings view. Caller owns runtime dependencies and locale state; this view
 * only produces DOM nodes from the passed-in dynamic values.
 */
export function renderSettingsPage({
  document,
  copy,
  markFocusable,
  supportedLocales,
  locale,
  workspaceId,
  actorId,
  storageAvailable,
  onLocaleChange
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
  nodes.push(element(document, "p", copy("settings.aiNotConnected")));
  return nodes;
}
