/** Workspace-level UI switch state: active page, assistant drawer and new layer text input. */
export function createWorkspaceUiController({ render }) {
  let activePage = "workbench";
  let assistantOpen = false;
  let newLayerText = "";
  let toolPanel = null;

  return {
    get activePage() { return activePage; },
    get assistantOpen() { return assistantOpen; },
    get newLayerText() { return newLayerText; },
    get toolPanel() { return toolPanel; },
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
    toggleToolPanel(name) {
      toolPanel = toolPanel === name ? null : name;
      return toolPanel;
    },
    closeToolPanel() {
      toolPanel = null;
    },
    resetForProjectSwitch() {
      assistantOpen = false;
      newLayerText = "";
      toolPanel = null;
    }
  };
}
