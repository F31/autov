import test from "node:test";
import assert from "node:assert/strict";
import {
  createUiPreferences,
  UI_PREFERENCES_KEY,
} from "../src/ui-preferences.mjs";

function memoryStorage(seed = {}) {
  const values = new Map(Object.entries(seed));
  return {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => values.set(key, String(value)),
  };
}

test("UI preferences default to dark standard mode and persist theme/expert locally", () => {
  const storage = memoryStorage();
  const prefs = createUiPreferences({ storage });
  assert.equal(prefs.theme, "dark");
  assert.equal(prefs.expert, false);
  assert.equal(prefs.toggleTheme(), "light");
  assert.equal(prefs.toggleExpert(), true);
  const saved = JSON.parse(storage.getItem(UI_PREFERENCES_KEY));
  assert.deepEqual(saved, { version: 1, theme: "light", expert: true });
  const restored = createUiPreferences({ storage });
  assert.equal(restored.theme, "light");
  assert.equal(restored.expert, true);
  assert.equal(restored.setTheme("dark"), "dark");
  assert.equal(restored.setExpert(false), false);
});

test("corrupt UI preferences fall back to defaults and storage failures do not throw", () => {
  assert.equal(
    createUiPreferences({
      storage: memoryStorage({ [UI_PREFERENCES_KEY]: "{broken" }),
    }).theme,
    "dark",
  );
  assert.equal(
    createUiPreferences({
      storage: memoryStorage({
        [UI_PREFERENCES_KEY]: JSON.stringify({ theme: "neon", expert: "yes" }),
      }),
    }).expert,
    false,
  );
  const throwing = {
    getItem() {
      throw new Error("storage read failed");
    },
    setItem() {
      throw new Error("storage write failed");
    },
  };
  const prefs = createUiPreferences({ storage: throwing });
  assert.equal(prefs.theme, "dark");
  assert.doesNotThrow(() => prefs.toggleTheme());
  assert.equal(prefs.theme, "light");
});
