import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";

/** Controlled scene fixed-duration editor and preview diff. */
export function appendSceneDurationInspector(
  parent,
  {
    document,
    copy,
    markFocusable,
    selectedScene,
    selectedFixedDuration,
    candidateDuration,
    candidatePreview,
    candidatePreviewKind,
    onDurationInput,
    onPreviewDuration,
  },
) {
  parent.append(element(document, "h3", copy("inspector.sceneDuration")));
  parent.append(element(document, "p", copy("inspector.durationHint")));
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
  parent.append(durationInput);
  const durationPreview = element(
    document,
    "button",
    copy("inspector.previewDuration"),
  );
  durationPreview.className = "primary";
  durationPreview.type = "button";
  markFocusable(durationPreview, "inspector.previewDuration");
  durationPreview.addEventListener("click", () =>
    onPreviewDuration(selectedScene),
  );
  parent.append(durationPreview);
  if (candidatePreview && candidatePreviewKind === "scene-duration") {
    parent.append(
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
}
