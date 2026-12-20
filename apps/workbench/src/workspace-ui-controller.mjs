/** Workspace-level UI switch state: active page, assistant drawer and new layer text input. */
export function createWorkspaceUiController({ render }) {
  let activePage = "workbench";
  let assistantOpen = false;
  let newLayerText = "";

  return {
    get activePage() { return activePage; },
    get assistantOpen() { return assistantOpen; },
    get newLayerText() { return newLayerText; },
    setActivePage(page) {
      activePage = page;
    },
    setAssistantOpen(open) {
      assistantOpen = open;
    },
    toggleAssistant() {
      assistantOpen = !assistantOpen;
      render();
      return assistantOpen;
    },
    setNewLayerText(value) {
      newLayerText = value;
    },
    resetForProjectSwitch() {
      assistantOpen = false;
      newLayerText = "";
    }
  };
}
