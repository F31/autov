import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";

/**
 * Left workbench pane: drafts + local recovery notice + scene list + layer
 * creation actions. All state/persistence/Host preview intents are injected.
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
  const draftCount = project?.draftSummary?.draft_count;
  parent.append(element(document, "h3", copy("drafts.label")));
  parent.append(element(document, "p", draftCount === undefined ? copy("drafts.none") : copy("drafts.count", { count: draftCount })));
  if (drafts.length === 0) {
    parent.append(element(document, "p", copy("drafts.none")));
  } else {
    for (const draft of drafts) {
      parent.append(element(document, "p", copy("drafts.item", { id: draft.draft_id, seq: draft.draft_seq })));
    }
  }
  const draftInput = element(document, "textarea");
  draftInput.className = "field";
  markFocusable(draftInput, "draft.input");
  draftInput.setAttribute("aria-label", copy("drafts.inputLabel"));
  draftInput.placeholder = copy("drafts.placeholder");
  draftInput.value = draftText;
  draftInput.addEventListener("input", () => onDraftInput(draftInput.value));
  parent.append(draftInput);
  const saveButton = element(document, "button", copy("drafts.save"));
  saveButton.className = "primary";
  markFocusable(saveButton, "draft.save");
  saveButton.type = "button";
  saveButton.disabled = saveState === "saving" || draftText.trim().length === 0;
  saveButton.addEventListener("click", () => onSaveDraft());
  parent.append(saveButton);
  if (saveState === "saving") parent.append(statusMessage(document, copy("drafts.saving")));
  if (saveState === "saved") {
    parent.append(statusMessage(document, copy("drafts.saved")));
    parent.append(statusMessage(document, copy("drafts.savedUnadopted")));
  }
  if (saveState === "failed") {
    parent.append(statusMessage(document, copy("drafts.saveFailed")));
    if (saveErrorKey) parent.append(statusMessage(document, copy(saveErrorKey)));
    if (saveErrorKey === "drafts.errorConflict" && typeof onRefreshDrafts === "function") {
      const refresh = element(document, "button", copy("drafts.refresh"));
      refresh.type = "button";
      markFocusable(refresh, "draft.refresh");
      refresh.addEventListener("click", () => onRefreshDrafts());
      parent.append(refresh);
    }
  }
  if (draftStale) parent.append(statusMessage(document, copy("drafts.stale")));
  if (recoveredNotice) parent.append(statusMessage(document, copy("drafts.recoveryFound")));
  if (recoveredNotice) {
    const discardRecovery = element(document, "button", copy("drafts.discardRecovery"));
    discardRecovery.type = "button";
    discardRecovery.addEventListener("click", () => onDiscardRecovery());
    parent.append(discardRecovery);
  }
  parent.append(element(document, "h3", copy("sceneList.title")));
  if (scenes.length === 0) {
    parent.append(element(document, "p", copy("stage.noScenes")));
  } else {
    for (const scene of scenes) {
      const sceneItem = element(document, "button", scene.id);
      sceneItem.type = "button";
      sceneItem.className = "scene-list-item";
      markFocusable(sceneItem, `scene.list.${scene.id}`);
      sceneItem.setAttribute("aria-pressed", String(
        selection.kind === "scene" && selection.sceneId === scene.id
      ));
      sceneItem.addEventListener("click", () => onSelectScene(scene.id));
      sceneItem.append(element(document, "span", copy("stage.sceneCardMeta", {
        layers: scene.layers?.length ?? 0,
        duration: scene.duration?.kind === "fixed"
          ? durationSeconds(scene.duration.duration).toFixed(1)
          : "—"
      })));
      parent.append(sceneItem);
    }
  }
  const addScene = element(document, "button", copy("sceneList.add"));
  addScene.type = "button";
  addScene.addEventListener("click", () => onAddScene());
  parent.append(addScene);
  const targetScene = scenes.find((scene) => scene.id === selection.sceneId) ?? scenes[0] ?? null;
  if (targetScene) {
    const newText = element(document, "input");
    newText.type = "text";
    newText.className = "field";
    newText.placeholder = copy("sceneList.newTextPlaceholder");
    newText.setAttribute("aria-label", copy("sceneList.newTextLabel"));
    newText.value = newLayerText;
    newText.addEventListener("input", () => onNewLayerText(newText.value));
    parent.append(newText);
    const addTextLayer = element(document, "button", copy("sceneList.addTextLayer"));
    addTextLayer.type = "button";
    addTextLayer.addEventListener("click", () => onAddTextLayer(targetScene.id));
    parent.append(addTextLayer);
    const addRectLayer = element(document, "button", copy("sceneList.addRectLayer"));
    addRectLayer.type = "button";
    addRectLayer.addEventListener("click", () => onAddRectLayer(targetScene.id));
    parent.append(addRectLayer);
    const removeScene = element(document, "button", copy("sceneList.remove"));
    removeScene.type = "button";
    removeScene.addEventListener("click", () => onRemoveScene(targetScene.id));
    parent.append(removeScene);
    if (attachedImage) {
      const addImageLayer = element(document, "button", copy("sceneList.addImageLayer"));
      addImageLayer.type = "button";
      addImageLayer.addEventListener("click", () => onAddImageLayer(targetScene.id, attachedImage.reference));
      parent.append(addImageLayer);
    }
  }
}
