import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";
import { sceneIssueSummary } from "../check-issue-index.mjs";

/**
 * Left workbench pane: a small contextual header plus two task tabs.
 * Structure shows the real scene/layer tree; drafts keeps the existing draft
 * editor and recovery state. Every mutation is delegated to injected intents.
 */
export function appendWorkbenchLeftPane(parent, {
  document,
  copy,
  markFocusable,
  statusMessage,
  project,
  drafts,
  draftText,
  saveState,
  saveErrorKey = null,
  draftStale,
  recoveredNotice,
  scenes,
  selection,
  newLayerText,
  attachedImage,
  checks = null,
  leftTab = "structure",
  onChangeLeftTab = () => {},
  onCollapseLeftPane = null,
  onSelectLayer = null,
  onDraftInput,
  onSaveDraft,
  onRefreshDrafts = null,
  onDiscardRecovery,
  onSelectScene,
  onNewLayerText,
  onAddScene,
  onAddTextLayer,
  onAddRectLayer,
  onRemoveScene,
  onAddImageLayer
}) {
  const head = element(document, "div");
  head.className = "left-pane-head";
  const tabs = element(document, "div");
  tabs.className = "left-pane-tabs";
  tabs.setAttribute("role", "tablist");
  tabs.setAttribute("aria-label", copy("leftPane.tabsLabel"));
  for (const tab of ["structure", "drafts"]) {
    const button = element(document, "button", copy(tab === "structure" ? "leftPane.structure" : "leftPane.drafts"));
    button.type = "button";
    button.className = `left-pane-tab${leftTab === tab ? " is-active" : ""}`;
    button.setAttribute("role", "tab");
    button.setAttribute("aria-selected", String(leftTab === tab));
    markFocusable(button, `left.tab.${tab}`);
    button.addEventListener("click", () => onChangeLeftTab(tab));
    tabs.append(button);
  }
  head.append(tabs);
  if (typeof onCollapseLeftPane === "function") {
    const collapse = element(document, "button", "");
    collapse.type = "button";
    collapse.className = "iconbtn left-pane-collapse";
    collapse.setAttribute("data-icon", "panel");
    collapse.setAttribute("aria-label", copy("leftPane.hide"));
    collapse.title = copy("leftPane.hide");
    collapse.setAttribute("aria-expanded", "true");
    collapse.setAttribute("aria-controls", "workbench-left-pane");
    markFocusable(collapse, "left.toggle");
    collapse.addEventListener("click", () => onCollapseLeftPane());
    head.append(collapse);
  }
  parent.append(head);

  const structurePanel = element(document, "div");
  structurePanel.className = `left-pane-panel structure-panel${leftTab === "structure" ? "" : " is-inactive"}`;
  structurePanel.setAttribute("role", "tabpanel");
  structurePanel.setAttribute("aria-hidden", String(leftTab !== "structure"));

  const structureHeading = element(document, "h3", copy("sceneList.title"));
  structureHeading.setAttribute("aria-level", "2");
  structurePanel.append(structureHeading);
  if (scenes.length === 0) {
    structurePanel.append(element(document, "p", copy("stage.noScenes")));
  } else {
    const tree = element(document, "div");
    tree.className = "scene-tree";
    const targetScene = scenes.find((scene) => scene.id === selection.sceneId) ?? scenes[0] ?? null;
    for (const scene of scenes) {
      const group = element(document, "div");
      group.className = "scene-tree-group";
      const sceneItem = element(document, "button", scene.id);
      sceneItem.type = "button";
      sceneItem.className = "scene-list-item scene-tree-row";
      markFocusable(sceneItem, `scene.list.${scene.id}`);
      sceneItem.setAttribute("aria-pressed", String(selection.sceneId === scene.id));
      sceneItem.addEventListener("click", () => onSelectScene(scene.id));
      sceneItem.append(element(document, "span", copy("stage.sceneCardMeta", {
        layers: scene.layers?.length ?? 0,
        duration: scene.duration?.kind === "fixed"
          ? durationSeconds(scene.duration.duration).toFixed(1)
          : "—"
      })));
      const issueSummary = sceneIssueSummary(scene.id, checks);
      if (issueSummary.count > 0) {
        const badge = element(document, "span", copy("storyboard.issueBadge", { count: issueSummary.count }));
        badge.className = `scene-issue-badge ${issueSummary.worstSeverity ?? "info"}`;
        sceneItem.append(badge);
      }
      group.append(sceneItem);
      if (scene.id === targetScene?.id) {
        const children = element(document, "div");
        children.className = "scene-tree-children";
        const layers = scene.layers ?? [];
        if (layers.length === 0) {
          children.append(element(document, "p", copy("leftPane.noLayers")));
        } else {
          for (const layer of layers) {
            const kind = layer.content?.kind ?? "rect";
            const selected = selection.kind === "object"
              && selection.sceneId === scene.id && selection.objectId === layer.id;
            const layerButton = element(document, "button", "");
            layerButton.type = "button";
            layerButton.className = `layer-tree-row${selected ? " is-selected" : ""}`;
            layerButton.setAttribute("aria-pressed", String(selected));
            layerButton.setAttribute("aria-label", copy("leftPane.layerRow", {
              kind: copy(`inspector.layerKind.${kind}`),
              id: layer.id
            }));
            markFocusable(layerButton, `left.layer.${scene.id}.${layer.id}`);
            const kindSpan = element(document, "span", copy(`inspector.layerKind.${kind}`));
            kindSpan.className = "layer-tree-kind";
            const idSpan = element(document, "span", layer.id);
            idSpan.className = "layer-tree-name";
            layerButton.append(kindSpan, idSpan);
            layerButton.addEventListener("click", () => {
              if (typeof onSelectLayer === "function") onSelectLayer(scene.id, layer.id);
            });
            children.append(layerButton);
          }
        }
        group.append(children);
      }
      tree.append(group);
    }
    structurePanel.append(tree);
  }

  const addScene = element(document, "button", copy("sceneList.add"));
  addScene.type = "button";
  addScene.addEventListener("click", () => onAddScene());
  structurePanel.append(addScene);
  const targetScene = scenes.find((scene) => scene.id === selection.sceneId) ?? scenes[0] ?? null;
  if (targetScene) {
    const newText = element(document, "input");
    newText.type = "text";
    newText.className = "field";
    newText.placeholder = copy("sceneList.newTextPlaceholder");
    newText.setAttribute("aria-label", copy("sceneList.newTextLabel"));
    newText.value = newLayerText;
    newText.addEventListener("input", () => onNewLayerText(newText.value));
    structurePanel.append(newText);
    const addTextLayer = element(document, "button", copy("sceneList.addTextLayer"));
    addTextLayer.type = "button";
    addTextLayer.addEventListener("click", () => onAddTextLayer(targetScene.id));
    structurePanel.append(addTextLayer);
    const addRectLayer = element(document, "button", copy("sceneList.addRectLayer"));
    addRectLayer.type = "button";
    addRectLayer.addEventListener("click", () => onAddRectLayer(targetScene.id));
    structurePanel.append(addRectLayer);
    const removeScene = element(document, "button", copy("sceneList.remove"));
    removeScene.type = "button";
    removeScene.addEventListener("click", () => onRemoveScene(targetScene.id));
    structurePanel.append(removeScene);
    if (attachedImage) {
      const addImageLayer = element(document, "button", copy("sceneList.addImageLayer"));
      addImageLayer.type = "button";
      addImageLayer.addEventListener("click", () => onAddImageLayer(targetScene.id, attachedImage.reference));
      structurePanel.append(addImageLayer);
    }
  }

  const draftPanel = element(document, "div");
  draftPanel.className = `left-pane-panel draft-panel${leftTab === "drafts" ? "" : " is-inactive"}`;
  draftPanel.setAttribute("role", "tabpanel");
  draftPanel.setAttribute("aria-hidden", String(leftTab !== "drafts"));
  const draftCount = project?.draftSummary?.draft_count;
  const draftHeading = element(document, "h3", copy("drafts.label"));
  draftHeading.setAttribute("aria-level", "2");
  draftPanel.append(draftHeading);
  draftPanel.append(element(document, "p", draftCount === undefined ? copy("drafts.none") : copy("drafts.count", { count: draftCount })));
  if (drafts.length === 0) {
    draftPanel.append(element(document, "p", copy("drafts.none")));
  } else {
    for (const draft of drafts) {
      draftPanel.append(element(document, "p", copy("drafts.item", { id: draft.draft_id, seq: draft.draft_seq })));
    }
  }
  const draftInput = element(document, "textarea");
  draftInput.className = "field";
  markFocusable(draftInput, "draft.input");
  draftInput.setAttribute("aria-label", copy("drafts.inputLabel"));
  draftInput.placeholder = copy("drafts.placeholder");
  draftInput.value = draftText;
  draftInput.addEventListener("input", () => onDraftInput(draftInput.value));
  draftPanel.append(draftInput);
  const saveButton = element(document, "button", copy("drafts.save"));
  saveButton.className = "primary";
  markFocusable(saveButton, "draft.save");
  saveButton.type = "button";
  saveButton.disabled = saveState === "saving" || draftText.trim().length === 0;
  saveButton.addEventListener("click", () => onSaveDraft());
  draftPanel.append(saveButton);
  if (saveState === "saving") draftPanel.append(statusMessage(document, copy("drafts.saving")));
  if (saveState === "saved") {
    draftPanel.append(statusMessage(document, copy("drafts.saved")));
    draftPanel.append(statusMessage(document, copy("drafts.savedUnadopted")));
  }
  if (saveState === "failed") {
    draftPanel.append(statusMessage(document, copy("drafts.saveFailed")));
    if (saveErrorKey) draftPanel.append(statusMessage(document, copy(saveErrorKey)));
    if (saveErrorKey === "drafts.errorConflict" && typeof onRefreshDrafts === "function") {
      const refresh = element(document, "button", copy("drafts.refresh"));
      refresh.type = "button";
      markFocusable(refresh, "draft.refresh");
      refresh.addEventListener("click", () => onRefreshDrafts());
      draftPanel.append(refresh);
    }
  }
  if (draftStale) draftPanel.append(statusMessage(document, copy("drafts.stale")));
  if (recoveredNotice) draftPanel.append(statusMessage(document, copy("drafts.recoveryFound")));
  if (recoveredNotice) {
    const discardRecovery = element(document, "button", copy("drafts.discardRecovery"));
    discardRecovery.type = "button";
    discardRecovery.addEventListener("click", () => onDiscardRecovery());
    draftPanel.append(discardRecovery);
  }

  parent.append(structurePanel, draftPanel);
}
