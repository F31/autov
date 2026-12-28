import { element } from "../dom.mjs";
import { renderPageHeader } from "../components/page-header.mjs";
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
  workspaceSettings = null,
  onAiEnabledChange = () => {},
  onAiBaseUrlChange = () => {},
  onAiModelChange = () => {},
  onSaveAi = () => {},
}) {
  const nodes = [];
  nodes.push(
    renderPageHeader({
      document,
      copy,
      titleKey: "settings.title",
      subtitleKey: "settings.subtitle",
    }),
  );
  const grid = element(document, "div");
  grid.className = "settings-grid";
  const addCard = (titleKey, extraClass = "") => {
    const card = element(document, "section");
    card.className = extraClass
      ? `settings-card ${extraClass}`
      : "settings-card";
    card.append(element(document, "h2", copy(titleKey)));
    grid.append(card);
    return card;
  };

  const runtime = addCard("settings.runtime");
  runtime.append(
    element(
      document,
      "p",
      copy("settings.workspace", { id: workspaceId ?? "—" }),
    ),
    element(document, "p", copy("settings.actor", { actor: actorId })),
  );

  const languageCard = addCard("settings.language");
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
  languageCard.append(
    language,
    element(document, "p", copy("settings.privacyText")),
  );

  const storage = addCard("settings.storageTitle");
  storage.append(
    element(
      document,
      "p",
      copy(
        storageAvailable
          ? "settings.storageAvailable"
          : "settings.storageUnavailable",
      ),
    ),
  );

  const hostSettings = addCard("settings.workspaceSettingsTitle");
  if (workspaceSettings?.state === "ready" && workspaceSettings.settings) {
    const saved = workspaceSettings.settings;
    hostSettings.append(
      element(
        document,
        "p",
        copy("settings.workspaceSettingsPrivacy", {
          telemetry: String(saved.privacy.telemetry_enabled === true),
          remote: String(saved.privacy.remote_providers_enabled === true),
          background: String(
            saved.privacy.background_analysis_enabled === true,
          ),
        }),
      ),
      element(
        document,
        "p",
        copy("settings.workspaceSettingsModel", {
          configured: String(saved.model_connection.enabled === true),
        }),
      ),
      element(
        document,
        "p",
        copy("settings.workspaceSettingsPacks", {
          count: String(saved.capability_pack_dirs?.length ?? 0),
        }),
      ),
      element(
        document,
        "p",
        copy("settings.workspaceSettingsDiagnostics", {
          paths: String(saved.diagnostics.include_local_paths === true),
          environment: String(saved.diagnostics.include_environment === true),
        }),
      ),
      element(document, "p", copy("settings.workspaceSettingsReadOnly")),
    );
  } else if (workspaceSettings?.state === "loading") {
    hostSettings.append(
      element(document, "p", copy("settings.workspaceSettingsLoading")),
    );
  } else {
    hostSettings.append(
      element(document, "p", copy("settings.workspaceSettingsUnavailable")),
    );
  }

  const ai = addCard("settings.aiTitle", "settings-card-ai");
  if (!localAi?.configured)
    ai.append(element(document, "p", copy("settings.aiNotConnected")));
  if (localAi) {
    ai.append(element(document, "h3", copy("settings.aiLocalTitle")));
    ai.append(element(document, "p", copy("settings.aiScope")));
    const enabled = element(document, "input");
    enabled.type = "checkbox";
    enabled.className = "setting-switch";
    enabled.checked = localAi.enabled === true;
    enabled.setAttribute("aria-label", copy("settings.aiEnable"));
    enabled.addEventListener("change", () =>
      onAiEnabledChange(enabled.checked),
    );
    const enabledLabel = element(document, "label");
    enabledLabel.className = "settings-switch-row";
    enabledLabel.append(
      enabled,
      element(document, "span", copy("settings.aiEnable")),
    );
    const baseUrl = element(document, "input");
    baseUrl.type = "url";
    baseUrl.className = "field";
    baseUrl.value = localAi.baseUrl ?? "";
    baseUrl.placeholder = "http://127.0.0.1:11434/v1";
    baseUrl.setAttribute("aria-label", copy("settings.aiBaseUrl"));
    baseUrl.addEventListener("input", () => onAiBaseUrlChange(baseUrl.value));
    const baseUrlField = element(document, "label");
    baseUrlField.className = "settings-field";
    const baseUrlLabel = element(document, "span", copy("settings.aiBaseUrl"));
    baseUrlLabel.className = "settings-field-label";
    baseUrlField.append(baseUrlLabel, baseUrl);
    const model = element(document, "input");
    model.type = "text";
    model.className = "field";
    model.value = localAi.model ?? "";
    model.setAttribute("aria-label", copy("settings.aiModel"));
    model.addEventListener("input", () => onAiModelChange(model.value));
    const modelField = element(document, "label");
    modelField.className = "settings-field";
    const modelLabel = element(document, "span", copy("settings.aiModel"));
    modelLabel.className = "settings-field-label";
    modelField.append(modelLabel, model);
    const save = element(document, "button", copy("settings.aiSave"));
    save.type = "button";
    save.className = "primary";
    save.addEventListener("click", () => onSaveAi());
    ai.append(enabledLabel, baseUrlField, modelField, save);
    if (localAi.configured) {
      ai.append(
        element(
          document,
          "p",
          copy("settings.aiReady", {
            endpoint: localAi.baseUrl,
            model: localAi.model,
          }),
        ),
      );
    }
    for (const state of [
      "saved",
      "invalid",
      "invalid_saved",
      "storage_failed",
    ]) {
      if (localAi.state === state) {
        ai.append(
          statusMessage(
            document,
            copy(
              `settings.ai${
                state === "invalid_saved"
                  ? "InvalidSaved"
                  : state === "storage_failed"
                    ? "StorageFailed"
                    : state === "saved"
                      ? "Saved"
                      : "Invalid"
              }`,
            ),
          ),
        );
      }
    }
  }
  nodes.push(grid);
  return nodes;
}
