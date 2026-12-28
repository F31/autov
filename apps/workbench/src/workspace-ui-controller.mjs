/** Workspace-level UI switch state: active page, assistant drawer and new layer text input. */
export function createWorkspaceUiController({ render }) {
  let activePage = "workbench";
  let assistantOpen = false;
  let assistantPinned = false;
  let newLayerText = "";
  let toolPanel = null;
  let closedLeftViews = new Set(["storyboard"]);
  let leftTab = "structure";
  let timelineCollapsed = false;

  return {
    get activePage() {
      return activePage;
    },
    get assistantOpen() {
      return assistantOpen;
    },
    get assistantPinned() {
      return assistantPinned;
    },
    get newLayerText() {
      return newLayerText;
    },
    get toolPanel() {
      return toolPanel;
    },
    get leftTab() {
      return leftTab;
    },
    get timelineCollapsed() {
      return timelineCollapsed;
    },
    toggleTimelineCollapsed() {
      timelineCollapsed = !timelineCollapsed;
      return timelineCollapsed;
    },
    setLeftTab(tab) {
      if (tab === "structure" || tab === "drafts") leftTab = tab;
    },
    isLeftPaneOpen(view) {
      return !closedLeftViews.has(view);
    },
    setActivePage(page) {
      activePage = page;
    },
    setAssistantOpen(open) {
      assistantOpen = open;
      if (!open) assistantPinned = false;
    },
    toggleAssistant() {
      assistantOpen = !assistantOpen;
      if (!assistantOpen) assistantPinned = false;
      render();
      return assistantOpen;
    },
    toggleAssistantPinned() {
      if (!assistantOpen) {
        assistantPinned = false;
      } else {
        assistantPinned = !assistantPinned;
      }
      return assistantPinned;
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
    toggleLeftPane(view) {
      if (closedLeftViews.has(view)) closedLeftViews.delete(view);
      else closedLeftViews.add(view);
      return !closedLeftViews.has(view);
    },
    resetForProjectSwitch() {
      assistantOpen = false;
      assistantPinned = false;
      newLayerText = "";
      toolPanel = null;
      closedLeftViews = new Set(["storyboard"]);
      leftTab = "structure";
      timelineCollapsed = false;
    },
  };
}
