export function createWorkspaceSettingsController({
  bridge = null,
  render = () => {},
} = {}) {
  let state = "idle";
  let settings = null;

  async function load() {
    if (!bridge || typeof bridge.getWorkspaceSettings !== "function") {
      settings = null;
      state = "unavailable";
      render();
      return;
    }
    state = "loading";
    render();
    try {
      settings = await bridge.getWorkspaceSettings();
      state = "ready";
    } catch {
      settings = null;
      state = "failed";
    }
    render();
  }

  return {
    get state() {
      return state;
    },
    get settings() {
      return settings;
    },
    load,
  };
}
