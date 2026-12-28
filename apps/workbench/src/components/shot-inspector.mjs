import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";
import { sceneSummary } from "../presentation.mjs";
import { renderShotPreview } from "./script-workspace.mjs";

function section(document, title) {
  const wrapper = element(document, "div");
  wrapper.className = "inspector-section shot-section";
  const heading = element(document, "h3", title);
  wrapper.append(heading);
  return wrapper;
}

function hint(document, text) {
  const node = element(document, "p", text);
  node.className = "inspector-hint";
  return node;
}

/**
 * Shot editing inspector for the storyboard view: narration editing (existing
 * candidate text + selection-replace flow), fixed shot duration, sequential
 * reorder and a visual-plan preview that opens animation editing. Everything
 * here maps to an existing Host candidate preview; no stand-in buttons.
 */
export function appendShotInspector(
  parent,
  {
    document,
    copy,
    markFocusable,
    scenes = [],
    selectedScene = null,
    placementMode = null,
    canvasSpec = null,
    textLayers = [],
    activeTextLayer = null,
    candidateText = "",
    replacement = "",
    candidateDuration = "",
    selectedFixedDuration = null,
    candidatePreview = null,
    candidatePreviewKind = null,
    onTextInput = () => {},
    onTextSelectionChange = () => {},
    onReplacementInput = () => {},
    onReplaceSelection = () => {},
    onPreviewText = () => {},
    onSelectTextLayer = () => {},
    onDurationInput = () => {},
    onPreviewDuration = () => {},
    onMoveScene = () => {},
    onOpenAnimation = () => {},
  },
) {
  if (!selectedScene) {
    parent.append(element(document, "p", copy("scriptWorkspace.selectShot")));
    return;
  }

  // 1. Narration script
  const narration = section(document, copy("scriptWorkspace.narrationLabel"));
  narration.append(hint(document, copy("scriptWorkspace.narrationHint")));
  const hasTextLayer = textLayers.length > 0;
  if (!hasTextLayer) {
    narration.append(element(document, "p", copy("storyboard.noScriptRows")));
  } else {
    const textInput = element(document, "textarea");
    textInput.className = "field inspector-text";
    textInput.placeholder = copy("scriptWorkspace.narrationPlaceholder");
    markFocusable(textInput, "inspector.text");
    textInput.setAttribute("aria-label", copy("inspector.textLabel"));
    textInput.value = candidateText;
    textInput.addEventListener("input", () => onTextInput(textInput.value));
    const reportSelection = () =>
      onTextSelectionChange(textInput.selectionStart, textInput.selectionEnd);
    textInput.addEventListener("select", reportSelection);
    textInput.addEventListener("keyup", reportSelection);
    textInput.addEventListener("mouseup", reportSelection);
    narration.append(textInput);

    const layersLabel = element(
      document,
      "h4",
      copy("scriptWorkspace.narrationLayers"),
    );
    layersLabel.className = "section-label";
    narration.append(layersLabel);
    const layerList = element(document, "div");
    layerList.className = "script-list";
    for (const layer of textLayers) {
      const layerText = String(layer.content?.text ?? "").trim();
      const row = element(
        document,
        "button",
        layerText || copy("storyboard.noNarration"),
      );
      row.type = "button";
      row.className = "script-row";
      markFocusable(row, `script.row.${selectedScene.id}.${layer.id}`);
      row.setAttribute(
        "aria-label",
        copy("storyboard.scriptRow", {
          scene: selectedScene.id,
          text: layerText || copy("storyboard.noNarration"),
        }),
      );
      row.setAttribute(
        "aria-pressed",
        String(activeTextLayer?.id === layer.id),
      );
      row.addEventListener("click", () =>
        onSelectTextLayer(selectedScene.id, layer.id),
      );
      layerList.append(row);
    }
    narration.append(layerList);

    const replaceRow = element(document, "div");
    replaceRow.className = "shot-replace";
    const replacementInput = element(document, "textarea");
    replacementInput.className = "field inspector-text shot-replace-input";
    replacementInput.setAttribute(
      "aria-label",
      copy("inspector.replacementLabel"),
    );
    replacementInput.placeholder = copy("inspector.replacementPlaceholder");
    replacementInput.value = replacement;
    replacementInput.addEventListener("input", () =>
      onReplacementInput(replacementInput.value),
    );
    replaceRow.append(replacementInput);
    const replaceSelectionButton = element(
      document,
      "button",
      copy("inspector.replaceSelection"),
    );
    replaceSelectionButton.type = "button";
    replaceSelectionButton.className = "secondary shot-replace-action";
    replaceSelectionButton.addEventListener("click", () =>
      onReplaceSelection(textInput),
    );
    replaceRow.append(replaceSelectionButton);
    replaceRow.append(hint(document, copy("inspector.selectionHint")));
    narration.append(replaceRow);

    const previewButton = element(
      document,
      "button",
      copy("inspector.previewText"),
    );
    previewButton.type = "button";
    previewButton.className = "primary shot-preview-action";
    markFocusable(previewButton, "inspector.previewText");
    previewButton.addEventListener("click", () => onPreviewText());
    narration.append(previewButton);

    if (candidatePreview && candidatePreviewKind === "text") {
      const diff = element(document, "div");
      diff.className = "diff-panel";
      diff.append(element(document, "h4", copy("inspector.diffTitle")));
      const original = element(
        document,
        "del",
        activeTextLayer?.content?.text ?? "",
      );
      const proposed = element(document, "ins", candidateText);
      diff.append(element(document, "p", copy("inspector.original")), original);
      diff.append(element(document, "p", copy("inspector.proposed")), proposed);
      narration.append(diff);
    }
  }
  parent.append(narration);

  // 2. Fixed shot duration
  if (selectedScene.duration?.kind === "fixed" && selectedFixedDuration) {
    const duration = section(document, copy("scriptWorkspace.durationLabel"));
    const durationInput = element(document, "input");
    durationInput.type = "number";
    durationInput.min = "0.1";
    durationInput.step = "0.1";
    durationInput.className = "field";
    durationInput.setAttribute("aria-label", copy("inspector.durationLabel"));
    markFocusable(durationInput, "inspector.duration");
    durationInput.value = candidateDuration;
    durationInput.addEventListener("input", () =>
      onDurationInput(durationInput.value),
    );
    duration.append(durationInput);
    const durationPreview = element(
      document,
      "button",
      copy("inspector.previewDuration"),
    );
    durationPreview.className = "secondary";
    durationPreview.type = "button";
    markFocusable(durationPreview, "inspector.previewDuration");
    durationPreview.addEventListener("click", () =>
      onPreviewDuration(selectedScene),
    );
    duration.append(durationPreview);
    if (candidatePreview && candidatePreviewKind === "scene-duration") {
      duration.append(
        element(
          document,
          "p",
          copy("inspector.durationDiff", {
            from: durationSeconds(selectedFixedDuration),
            to: Number(candidateDuration),
          }),
        ),
      );
    }
    parent.append(duration);
  }

  // 3. Sequential order
  if (scenes.length > 1 && placementMode === "sequential") {
    const order = section(document, copy("scriptWorkspace.orderLabel"));
    const orderActions = element(document, "div");
    orderActions.className = "storyboard-order-actions";
    const selectedIndex = scenes.findIndex(
      (scene) => scene.id === selectedScene.id,
    );
    const earlier = element(
      document,
      "button",
      copy("scriptWorkspace.moveEarlierShort"),
    );
    earlier.type = "button";
    earlier.className = "scene-order-action secondary";
    earlier.setAttribute(
      "aria-label",
      copy("storyboard.moveEarlier", { scene: selectedScene.id }),
    );
    earlier.disabled = selectedIndex <= 0;
    earlier.addEventListener("click", () =>
      onMoveScene(selectedScene.id, "earlier"),
    );
    const later = element(
      document,
      "button",
      copy("scriptWorkspace.moveLaterShort"),
    );
    later.type = "button";
    later.className = "scene-order-action secondary";
    later.setAttribute(
      "aria-label",
      copy("storyboard.moveLater", { scene: selectedScene.id }),
    );
    later.disabled = selectedIndex === scenes.length - 1;
    later.addEventListener("click", () =>
      onMoveScene(selectedScene.id, "later"),
    );
    orderActions.append(earlier, later);
    order.append(orderActions);
    parent.append(order);
  }

  // 4. Visual plan preview
  const visual = section(document, copy("scriptWorkspace.visualPlan"));
  const planCard = element(document, "div");
  planCard.className = "shot-visual-card";
  planCard.append(renderShotPreview(document, copy, selectedScene, canvasSpec));
  const caption = element(document, "p");
  caption.className = "shot-visual-caption";
  const animationCount = selectedScene.animations?.length ?? 0;
  const summary = sceneSummary(selectedScene, copy);
  caption.textContent =
    animationCount > 0
      ? `${summary} · ${copy("storyboard.animationCount", { count: animationCount })}`
      : summary;
  planCard.append(caption);
  visual.append(planCard);
  const openVisual = element(
    document,
    "button",
    copy("scriptWorkspace.openVisual"),
  );
  openVisual.type = "button";
  openVisual.className = "secondary scene-animation-action shot-open-visual";
  openVisual.setAttribute(
    "aria-label",
    copy("storyboard.openAnimation", { scene: selectedScene.id }),
  );
  markFocusable(openVisual, "script.openVisual");
  openVisual.addEventListener("click", () => onOpenAnimation(selectedScene.id));
  visual.append(openVisual);
  parent.append(visual);
}
