import { element } from "../dom.mjs";
import { durationSeconds, transformSummary } from "../format.mjs";
import { layerDisplayLabel } from "../presentation.mjs";

function appendSection(document, parent, className) {
  const section = element(document, "section");
  section.className = `inspector-section ${className}`;
  parent.append(section);
  return section;
}

/**
 * Animation Inspector for real layer opacity/transform and remove layer.
 * Candidate values are controlled by the workbench; this component only
 * renders them and forwards edit/preview intentions.
 */
export function appendAnimationInspector(
  parent,
  {
    document,
    copy,
    markFocusable,
    selectedScene,
    selectedLayer,
    layerIndex = 0,
    candidateOpacity,
    candidateTransform,
    candidateOverlayRole,
    candidateOverlayClip,
    candidatePreview,
    candidatePreviewKind,
    candidateAnimationProperty = "opacity",
    candidateAnimationSeconds = "",
    candidateAnimationValue = "",
    onOpacityInput,
    onPreviewOpacity,
    onTransformInput,
    onPreviewTransform,
    onOverlayRoleInput = () => {},
    onOverlayClipInput = () => {},
    onPreviewOverlayRole = () => {},
    onPreviewOverlayClip = () => {},
    onAnimationPropertyInput = () => {},
    onAnimationSecondsInput = () => {},
    onAnimationValueInput = () => {},
    onPreviewAnimation = () => {},
    onPreviewRemoveAnimation = () => {},
    onRemoveLayer,
  },
) {
  if (!selectedLayer) {
    parent.append(element(document, "p", copy("inspector.noObject")));
    return;
  }
  const transform = selectedLayer.transform ?? {};

  const summary = appendSection(document, parent, "inspector-summary");
  summary.append(
    element(
      document,
      "p",
      copy("inspector.objectLabel", {
        label: layerDisplayLabel(selectedLayer, layerIndex + 1, copy),
      }),
    ),
  );
  summary.append(
    element(
      document,
      "p",
      copy("inspector.objectKind", {
        kind: copy(
          `inspector.layerKind.${selectedLayer.content?.kind ?? "rect"}`,
        ),
      }),
    ),
  );
  summary.append(
    element(
      document,
      "p",
      copy("inspector.objectOpacity", { opacity: selectedLayer.opacity ?? 1 }),
    ),
  );
  summary.append(
    element(
      document,
      "p",
      copy("inspector.objectTransform", {
        x: transform.x ?? 0,
        y: transform.y ?? 0,
        sx: transform.scale_x ?? 1,
        sy: transform.scale_y ?? 1,
        rotation: transform.rotation_deg ?? 0,
      }),
    ),
  );

  const opacitySection = appendSection(document, parent, "inspector-opacity");
  opacitySection.append(
    element(document, "h3", copy("inspector.opacityTitle")),
  );
  const opacityInput = element(document, "input");
  opacityInput.type = "number";
  opacityInput.min = "0";
  opacityInput.max = "1";
  opacityInput.step = "0.05";
  opacityInput.className = "field";
  opacityInput.setAttribute("aria-label", copy("inspector.opacityLabel"));
  markFocusable(opacityInput, "inspector.opacity");
  opacityInput.value = candidateOpacity;
  opacityInput.addEventListener("input", () =>
    onOpacityInput(opacityInput.value),
  );
  opacitySection.append(opacityInput);
  const opacityPreview = element(
    document,
    "button",
    copy("inspector.previewOpacity"),
  );
  opacityPreview.type = "button";
  opacityPreview.addEventListener("click", () =>
    onPreviewOpacity(selectedScene.id, selectedLayer.id),
  );
  opacitySection.append(opacityPreview);
  if (candidatePreview && candidatePreviewKind === "layer-opacity") {
    opacitySection.append(
      element(
        document,
        "p",
        copy("inspector.opacityDiff", {
          from: selectedLayer.opacity ?? 1,
          to: Number(candidateOpacity),
        }),
      ),
    );
  }

  const transformSection = appendSection(
    document,
    parent,
    "inspector-transform",
  );
  transformSection.append(
    element(document, "h3", copy("inspector.transformEdit")),
  );
  const transformFields = element(document, "div");
  transformFields.className = "transform-fields";
  for (const field of ["x", "y", "scaleX", "scaleY", "rotation"]) {
    const label = element(document, "label");
    label.append(
      element(document, "span", copy(`inspector.transformField.${field}`)),
    );
    const fieldInput = element(document, "input");
    fieldInput.type = "number";
    fieldInput.step = field === "rotation" ? "1" : "0.1";
    fieldInput.className = "field";
    fieldInput.setAttribute(
      "aria-label",
      copy(`inspector.transformField.${field}`),
    );
    markFocusable(fieldInput, `inspector.transform.${field}`);
    fieldInput.value = candidateTransform[field];
    fieldInput.addEventListener("input", () =>
      onTransformInput(field, fieldInput.value),
    );
    label.append(fieldInput);
    transformFields.append(label);
  }
  transformSection.append(transformFields);
  const transformPreview = element(
    document,
    "button",
    copy("inspector.previewTransform"),
  );
  transformPreview.type = "button";
  transformPreview.addEventListener("click", () =>
    onPreviewTransform(selectedScene.id, selectedLayer.id),
  );
  transformSection.append(transformPreview);
  if (candidatePreview && candidatePreviewKind === "layer-transform") {
    transformSection.append(
      element(
        document,
        "p",
        copy("inspector.transformDiff", {
          from: transformSummary(selectedLayer.transform ?? {}),
          to: transformSummary({
            x: Number(candidateTransform.x),
            y: Number(candidateTransform.y),
            scale_x: Number(candidateTransform.scaleX),
            scale_y: Number(candidateTransform.scaleY),
            rotation_deg: Number(candidateTransform.rotation),
          }),
        }),
      ),
    );
  }

  const overlayRole = candidateOverlayRole ?? selectedLayer.overlay_role ?? "";
  const storedClip = selectedLayer.clip_rect ?? {};
  const overlayClip = candidateOverlayClip ?? {
    x: storedClip.x === undefined ? "" : String(storedClip.x),
    y: storedClip.y === undefined ? "" : String(storedClip.y),
    width: storedClip.width === undefined ? "" : String(storedClip.width),
    height: storedClip.height === undefined ? "" : String(storedClip.height),
  };
  const overlaySection = appendSection(document, parent, "inspector-overlay");
  overlaySection.append(
    element(document, "h3", copy("inspector.overlayTitle")),
  );
  overlaySection.append(element(document, "p", copy("inspector.overlayNote")));
  const roleSelect = element(document, "select");
  roleSelect.setAttribute("aria-label", copy("inspector.overlayRoleLabel"));
  markFocusable(roleSelect, "inspector.overlay.role");
  for (const role of [
    "",
    "text",
    "image",
    "crop",
    "mask",
    "magnify",
    "highlight",
  ]) {
    const option = element(
      document,
      "option",
      copy(`inspector.overlayRole.${role || "none"}`),
    );
    option.value = role;
    option.selected = role === overlayRole;
    roleSelect.append(option);
  }
  roleSelect.addEventListener("change", () =>
    onOverlayRoleInput(roleSelect.value),
  );
  overlaySection.append(roleSelect);
  const rolePreview = element(
    document,
    "button",
    copy("inspector.previewOverlayRole"),
  );
  rolePreview.type = "button";
  rolePreview.addEventListener("click", () =>
    onPreviewOverlayRole(selectedScene.id, selectedLayer.id),
  );
  overlaySection.append(rolePreview);
  overlaySection.append(
    element(document, "h4", copy("inspector.overlayClipTitle")),
  );
  const clipFields = element(document, "div");
  clipFields.className = "transform-fields";
  for (const field of ["x", "y", "width", "height"]) {
    const label = element(document, "label");
    label.append(
      element(document, "span", copy(`inspector.overlayClipField.${field}`)),
    );
    const fieldInput = element(document, "input");
    fieldInput.type = "number";
    fieldInput.min = "0";
    fieldInput.max = "1";
    fieldInput.step = "0.01";
    fieldInput.className = "field";
    fieldInput.setAttribute(
      "aria-label",
      copy(`inspector.overlayClipField.${field}`),
    );
    markFocusable(fieldInput, `inspector.overlay.clip.${field}`);
    fieldInput.value = overlayClip[field];
    fieldInput.addEventListener("input", () =>
      onOverlayClipInput(field, fieldInput.value),
    );
    label.append(fieldInput);
    clipFields.append(label);
  }
  overlaySection.append(clipFields);
  const clipPreview = element(
    document,
    "button",
    copy("inspector.previewOverlayClip"),
  );
  clipPreview.type = "button";
  clipPreview.addEventListener("click", () =>
    onPreviewOverlayClip(selectedScene.id, selectedLayer.id),
  );
  overlaySection.append(clipPreview);

  const animationSection = appendSection(
    document,
    parent,
    "inspector-animations",
  );
  const animations = (selectedScene?.animations ?? []).filter(
    (animation) => animation.target_id === selectedLayer.id,
  );
  animationSection.append(
    element(document, "h3", copy("inspector.animationsTitle")),
  );
  if (animations.length === 0) {
    animationSection.append(
      element(document, "p", copy("inspector.noAnimations")),
    );
  } else {
    for (const [animationIndex, animation] of animations.entries()) {
      const propertyLabel = [
        "opacity",
        "x",
        "y",
        "scale_x",
        "scale_y",
        "rotation_deg",
      ].includes(animation.property)
        ? copy(`inspector.animationProperty.${animation.property}`)
        : copy("inspector.animationUnknownProperty");
      animationSection.append(
        element(
          document,
          "p",
          copy("inspector.animationItem", {
            id: animationIndex + 1,
            property: propertyLabel,
            count: (animation.keyframes ?? []).length,
          }),
        ),
      );
      for (const keyframe of animation.keyframes ?? []) {
        animationSection.append(
          element(
            document,
            "p",
            copy("inspector.keyframeItem", {
              time: durationSeconds(keyframe.time).toFixed(2),
              value: keyframe.value,
            }),
          ),
        );
      }
      const removeAnimation = element(
        document,
        "button",
        copy("inspector.removeAnimation"),
      );
      removeAnimation.type = "button";
      removeAnimation.addEventListener("click", () =>
        onPreviewRemoveAnimation(selectedScene.id, animation.id),
      );
      animationSection.append(removeAnimation);
    }
    if (candidatePreview && candidatePreviewKind === "remove-animation") {
      animationSection.append(
        element(
          document,
          "p",
          copy("inspector.animationRemoveDiff", {
            id: candidatePreview.changed_objects?.[0]?.id ?? "—",
          }),
        ),
      );
    }
  }
  animationSection.append(
    element(document, "h4", copy("inspector.animationAddTitle")),
  );
  const propertySelect = element(document, "select");
  propertySelect.setAttribute(
    "aria-label",
    copy("inspector.animationPropertyLabel"),
  );
  for (const property of [
    "opacity",
    "x",
    "y",
    "scale_x",
    "scale_y",
    "rotation_deg",
  ]) {
    const option = element(
      document,
      "option",
      copy(`inspector.animationProperty.${property}`),
    );
    option.value = property;
    option.selected = property === candidateAnimationProperty;
    propertySelect.append(option);
  }
  propertySelect.addEventListener("change", () =>
    onAnimationPropertyInput(propertySelect.value),
  );
  animationSection.append(propertySelect);
  const animationSeconds = element(document, "input");
  animationSeconds.type = "number";
  animationSeconds.min = "0.001";
  animationSeconds.step = "0.1";
  animationSeconds.className = "field";
  animationSeconds.setAttribute(
    "aria-label",
    copy("inspector.animationSecondsLabel"),
  );
  animationSeconds.value = candidateAnimationSeconds;
  animationSeconds.addEventListener("input", () =>
    onAnimationSecondsInput(animationSeconds.value),
  );
  animationSection.append(animationSeconds);
  const animationValue = element(document, "input");
  animationValue.type = "number";
  animationValue.step = "0.1";
  animationValue.className = "field";
  animationValue.setAttribute(
    "aria-label",
    copy("inspector.animationValueLabel"),
  );
  animationValue.value = candidateAnimationValue;
  animationValue.addEventListener("input", () =>
    onAnimationValueInput(animationValue.value),
  );
  animationSection.append(animationValue);
  const animationPreview = element(
    document,
    "button",
    copy("inspector.previewAnimation"),
  );
  animationPreview.type = "button";
  animationPreview.className = "primary";
  animationPreview.addEventListener("click", () =>
    onPreviewAnimation(selectedScene.id, selectedLayer),
  );
  animationSection.append(animationPreview);
  if (candidatePreview && candidatePreviewKind === "layer-animation") {
    const current =
      candidateAnimationProperty === "opacity"
        ? (selectedLayer.opacity ?? 1)
        : candidateAnimationProperty === "x"
          ? (transform.x ?? 0)
          : candidateAnimationProperty === "y"
            ? (transform.y ?? 0)
            : candidateAnimationProperty === "scale_x"
              ? (transform.scale_x ?? 1)
              : candidateAnimationProperty === "scale_y"
                ? (transform.scale_y ?? 1)
                : (transform.rotation_deg ?? 0);
    animationSection.append(
      element(
        document,
        "p",
        copy("inspector.animationDiff", {
          property: candidateAnimationProperty,
          from: current,
          to: Number(candidateAnimationValue),
          seconds: candidateAnimationSeconds,
        }),
      ),
    );
  }

  const dangerSection = appendSection(document, parent, "inspector-danger");
  dangerSection.append(element(document, "h3", copy("inspector.dangerZone")));
  dangerSection.append(element(document, "p", copy("inspector.dangerHint")));
  const removeLayer = element(
    document,
    "button",
    copy("inspector.removeLayer"),
  );
  removeLayer.type = "button";
  removeLayer.addEventListener("click", () =>
    onRemoveLayer(selectedScene.id, selectedLayer.id),
  );
  dangerSection.append(removeLayer);
}
