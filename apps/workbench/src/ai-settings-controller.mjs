import { normalizeLocalBaseUrl } from "./local-ai-provider.mjs";

const STORAGE_KEY = "autov.local-ai.v1";

/** User-explicit, default-disabled local AI settings; only loopback HTTP is valid. */
export function createAiSettingsController({
  storage = null,
  render = () => {},
} = {}) {
  let enabled = false;
  let baseUrl = "";
  let model = "";
  let state = "idle";

  try {
    const stored = storage?.getItem?.(STORAGE_KEY);
    const parsed = stored ? JSON.parse(stored) : null;
    if (parsed && typeof parsed === "object") {
      baseUrl = typeof parsed.baseUrl === "string" ? parsed.baseUrl : "";
      model = typeof parsed.model === "string" ? parsed.model : "";
      enabled = parsed.enabled === true;
      if (enabled) {
        normalizeLocalBaseUrl(baseUrl);
        if (!model.trim()) throw new Error("ai_model_required");
      }
    }
  } catch {
    enabled = false;
    state = "invalid_saved";
  }

  function setEnabled(value) {
    enabled = value === true;
  }
  function setBaseUrl(value) {
    baseUrl = String(value ?? "");
  }
  function setModel(value) {
    model = String(value ?? "");
  }

  function save() {
    try {
      const normalized = baseUrl.trim() ? normalizeLocalBaseUrl(baseUrl) : "";
      if (enabled && !normalized) throw new Error("ai_endpoint_required");
      if (enabled && !model.trim()) throw new Error("ai_model_required");
      baseUrl = normalized;
      try {
        storage?.setItem?.(
          STORAGE_KEY,
          JSON.stringify({ enabled, baseUrl, model: model.trim() }),
        );
        state = "saved";
      } catch {
        state = "storage_failed";
      }
    } catch {
      state = "invalid";
    }
    render();
  }

  return {
    get enabled() {
      return enabled;
    },
    get baseUrl() {
      return baseUrl;
    },
    get model() {
      return model;
    },
    get state() {
      return state;
    },
    get configured() {
      if (!enabled || !model.trim()) return false;
      try {
        normalizeLocalBaseUrl(baseUrl);
        return true;
      } catch {
        return false;
      }
    },
    setEnabled,
    setBaseUrl,
    setModel,
    save,
  };
}
