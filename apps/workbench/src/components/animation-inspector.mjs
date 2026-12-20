import { element } from "../dom.mjs";
import { durationSeconds, transformSummary } from "../format.mjs";

/**
 * Animation Inspector for real layer opacity/transform and remove layer.
 * Candidate values are controlled by the workbench; this component only
 * renders them and forwards edit/preview intentions.
 */
export function appendAnimationInspector(parent, {
  document,
  copy,
  markFocusable,
  selectedScene,
  selectedLayer,
  candidateOpacity,
  candidateTransform,
  candidatePreview,
  candidatePreviewKind,
  onOpacityInput,
  onPreviewOpacity,
  onTransformInput,
  onPreviewTransform,
  onRemoveLayer
}) {
  parent.append(element(document, "h3", copy("inspector.objectProperties")));
  if (!selectedLayer) {
    parent.append(element(document, "p", copy("inspector.noObject")));
    return;
  }
  const transform = selectedLayer.transform ?? {};
  parent.append(element(document, "p", copy("inspector.objectId", { id: selectedLayer.id })));
  parent.append(element(document, "p", copy("inspector.objectKind", {
    kind: copy(`inspector.layerKind.${selectedLayer.content?.kind ?? "rect"}`)
  })));
  parent.append(element(document, "p", copy("inspector.objectOpacity", { opacity: selectedLayer.opacity ?? 1 })));
  parent.append(element(document, "p", copy("inspector.objectTransform", {
    x: transform.x ?? 0,
    y: transform.y ?? 0,
    sx: transform.scale_x ?? 1,
    sy: transform.scale_y ?? 1,
    rotation: transform.rotation_deg ?? 0
  })));
  const animations = (selectedScene?.animations ?? []).filter((animation) => animation.target_id === selectedLayer.id);
  parent.append(element(document, "h3", copy("inspector.animationsTitle")));
  if (animations.length === 0) {
    parent.append(element(document, "p", copy("inspector.noAnimations")));
  } else {
    for (const animation of animations) {
      parent.append(element(document, "p", copy("inspector.animationItem", {
        id: animation.id,
        property: animation.property,
        count: (animation.keyframes ?? []).length
      })));
      for (const keyframe of animation.keyframes ?? []) {
        parent.append(element(document, "p", copy("inspector.keyframeItem", {
          time: durationSeconds(keyframe.time).toFixed(2),
          value: keyframe.value
        })));
      }
    }
  }
  const opacityInput = element(document, "input");
  opacityInput.type = "number";
  opacityInput.min = "0";
  opacityInput.max = "1";
  opacityInput.step = "0.05";
  opacityInput.className = "field";
  opacityInput.setAttribute("aria-label", copy("inspector.opacityLabel"));
  markFocusable(opacityInput, "inspector.opacity");
  opacityInput.value = candidateOpacity;
  opacityInput.addEventListener("input", () => onOpacityInput(opacityInput.value));
  parent.append(opacityInput);
  const opacityPreview = element(document, "button", copy("inspector.previewOpacity"));
  opacityPreview.type = "button";
  opacityPreview.addEventListener("click", () => onPreviewOpacity(selectedScene.id, selectedLayer.id));
  parent.append(opacityPreview);
  if (candidatePreview && candidatePreviewKind === "layer-opacity") {
    parent.append(element(document, "p", copy("inspector.opacityDiff", {
      from: selectedLayer.opacity ?? 1,
      to: Number(candidateOpacity)
    })));
  }
  parent.append(element(document, "h3", copy("inspector.transformEdit")));
  const transformFields = element(document, "div");
  transformFields.className = "transform-fields";
  for (const field of ["x", "y", "scaleX", "scaleY", "rotation"]) {
    const label = element(document, "label");
    label.append(element(document, "span", copy(`inspector.transformField.${field}`)));
    const fieldInput = element(document, "input");
    fieldInput.type = "number";
    fieldInput.step = field === "rotation" ? "1" : "0.1";
    fieldInput.className = "field";
    fieldInput.setAttribute("aria-label", copy(`inspector.transformField.${field}`));
    markFocusable(fieldInput, `inspector.transform.${field}`);
    fieldInput.value = candidateTransform[field];
    fieldInput.addEventListener("input", () => onTransformInput(field, fieldInput.value));
    label.append(fieldInput);
    transformFields.append(label);
  }
  parent.append(transformFields);
  const transformPreview = element(document, "button", copy("inspector.previewTransform"));
  transformPreview.type = "button";
  transformPreview.addEventListener("click", () => onPreviewTransform(selectedScene.id, selectedLayer.id));
  parent.append(transformPreview);
  if (candidatePreview && candidatePreviewKind === "layer-transform") {
    parent.append(element(document, "p", copy("inspector.transformDiff", {
      from: transformSummary(selectedLayer.transform ?? {}),
      to: transformSummary({
        x: Number(candidateTransform.x),
        y: Number(candidateTransform.y),
        scale_x: Number(candidateTransform.scaleX),
        scale_y: Number(candidateTransform.scaleY),
        rotation_deg: Number(candidateTransform.rotation)
      })
    })));
  }
  const removeLayer = element(document, "button", copy("inspector.removeLayer"));
  removeLayer.type = "button";
  removeLayer.addEventListener("click", () => onRemoveLayer(selectedScene.id, selectedLayer.id));
  parent.append(removeLayer);
}
