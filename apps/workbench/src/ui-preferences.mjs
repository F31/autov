/**
 * UI-only display preferences stored in the caller's local storage. These
 * preferences never enter EditorContext, a Revision or any Host request.
 */
export const UI_PREFERENCES_KEY = "autov.workbench.ui-preferences.v1";

export function createUiPreferences({ storage = null } = {}) {
  let theme = "dark";
  let expert = false;
  if (storage && typeof storage.getItem === "function") {
    try {
      const parsed = JSON.parse(storage.getItem(UI_PREFERENCES_KEY) ?? "null");
      if (parsed?.theme === "light" || parsed?.theme === "dark")
        theme = parsed.theme;
      if (typeof parsed?.expert === "boolean") expert = parsed.expert;
    } catch {
      // Corrupt UI preferences never affect project data; fall back to defaults.
    }
  }
  function persist() {
    if (!storage || typeof storage.setItem !== "function") return;
    try {
      storage.setItem(
        UI_PREFERENCES_KEY,
        JSON.stringify({ version: 1, theme, expert }),
      );
    } catch {
      // Storage failure is non-fatal for local display preferences.
    }
  }
  function setTheme(next) {
    if (next !== "light" && next !== "dark") return theme;
    if (theme !== next) {
      theme = next;
      persist();
    }
    return theme;
  }
  function setExpert(next) {
    if (expert !== Boolean(next)) {
      expert = Boolean(next);
      persist();
    }
    return expert;
  }
  return {
    get theme() {
      return theme;
    },
    get expert() {
      return expert;
    },
    setTheme,
    toggleTheme() {
      return setTheme(theme === "light" ? "dark" : "light");
    },
    setExpert,
    toggleExpert() {
      return setExpert(!expert);
    },
  };
}
