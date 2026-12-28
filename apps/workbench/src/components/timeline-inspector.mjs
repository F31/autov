import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";
import {
  clipDisplayLabel,
  sceneDisplayTitle,
  trackDisplayLabel,
} from "../presentation.mjs";
/** Read-only inspector for the real timeline composition tracks/placement. */
export function renderTimelineInspector({
  document,
  copy,
  markFocusable = () => {},
  composition,
  scenes = [],
  selection = null,
  timing = null,
  candidatePreview = null,
  candidatePreviewKind = null,
  onTimingStartInput = () => {},
  onTimingDurationInput = () => {},
  onPreviewTiming = () => {},
  onTimingSourceStartInput = () => {},
  onTimingSourceEndInput = () => {},
  onPreviewSourceRange = () => {},
  onTimingTrackMutedInput = () => {},
  onTimingTrackLockedInput = () => {},
  onPreviewTrackFlags = () => {},
  onAddTrack = null,
  onRemoveTrack = null,
  bindableAssets = null,
  onBindAsset = null,
  onRemoveTrackItem = null,
}) {
  const nodes = [element(document, "h3", copy("inspector.timelineTracks"))];
  const sceneTitle = (sceneId) => {
    const index = scenes.findIndex((scene) => scene.id === sceneId);
    return index >= 0
      ? sceneDisplayTitle(scenes[index], index + 1, copy)
      : null;
  };
  const sourceLabel = (clip) => {
    if (clip?.source?.kind === "scene")
      return sceneTitle(clip.source.scene_id) ?? copy("inspector.sourceAsset");
    if (clip?.source?.kind === "asset") return copy("inspector.sourceAsset");
    return "—";
  };
  const selectedTrack =
    selection?.kind === "clip"
      ? ((composition?.tracks ?? []).find(
          (item) => item.id === selection.trackId,
        ) ?? null)
      : null;
  const selectedClip =
    selectedTrack && selection.clipId
      ? ((selectedTrack.items ?? []).find(
          (item) => item.id === selection.clipId,
        ) ?? null)
      : null;
  if (selection?.kind === "clip") {
    nodes.push(
      element(
        document,
        "p",
        copy("inspector.selectedClip", {
          track: selectedTrack ? trackDisplayLabel(selectedTrack, copy) : "—",
          clip: clipDisplayLabel(selectedClip, 1, copy),
          source: sourceLabel(selectedClip),
        }),
      ),
    );
    if (selectedTrack && selectedClip && timing) {
      nodes.push(element(document, "h3", copy("inspector.clipTiming")));
      const field = (labelKey, input) => {
        const label = element(document, "label");
        label.className = "inspector-clip-field";
        label.append(element(document, "span", copy(labelKey)), input);
        nodes.push(label);
      };
      const startInput = element(document, "input");
      startInput.type = "number";
      startInput.min = "0";
      startInput.step = "0.1";
      startInput.className = "field";
      startInput.value = timing.start;
      startInput.setAttribute("aria-label", copy("inspector.clipStartLabel"));
      markFocusable(startInput, "clip.start");
      startInput.addEventListener("input", () =>
        onTimingStartInput(startInput.value),
      );
      field("inspector.clipStartLabel", startInput);
      const durationInput = element(document, "input");
      durationInput.type = "number";
      durationInput.min = "0.1";
      durationInput.step = "0.1";
      durationInput.className = "field";
      durationInput.value = timing.duration;
      durationInput.setAttribute(
        "aria-label",
        copy("inspector.clipDurationLabel"),
      );
      markFocusable(durationInput, "clip.duration");
      durationInput.addEventListener("input", () =>
        onTimingDurationInput(durationInput.value),
      );
      field("inspector.clipDurationLabel", durationInput);
      const previewButton = element(
        document,
        "button",
        copy("inspector.previewClipTiming"),
      );
      previewButton.type = "button";
      previewButton.className = "primary";
      markFocusable(previewButton, "clip.previewTiming");
      previewButton.addEventListener("click", () =>
        onPreviewTiming(selectedTrack.id, selectedClip),
      );
      nodes.push(previewButton);
      if (candidatePreview && candidatePreviewKind === "track-timing") {
        nodes.push(
          element(
            document,
            "p",
            copy("inspector.clipTimingDiff", {
              fromStart: durationSeconds(selectedClip.start),
              fromDuration: durationSeconds(selectedClip.duration),
              toStart: Number(timing.start),
              toDuration: Number(timing.duration),
            }),
          ),
        );
      }
      nodes.push(element(document, "h3", copy("inspector.clipSourceRange")));
      nodes.push(element(document, "p", copy("inspector.clipSourceRangeHint")));
      const sourceStartInput = element(document, "input");
      sourceStartInput.type = "number";
      sourceStartInput.min = "0";
      sourceStartInput.step = "0.1";
      sourceStartInput.className = "field";
      sourceStartInput.value = timing.sourceStart ?? "";
      sourceStartInput.setAttribute(
        "aria-label",
        copy("inspector.clipSourceStartLabel"),
      );
      markFocusable(sourceStartInput, "clip.sourceStart");
      sourceStartInput.addEventListener("input", () =>
        onTimingSourceStartInput(sourceStartInput.value),
      );
      field("inspector.clipSourceStartLabel", sourceStartInput);
      const sourceEndInput = element(document, "input");
      sourceEndInput.type = "number";
      sourceEndInput.min = "0";
      sourceEndInput.step = "0.1";
      sourceEndInput.className = "field";
      sourceEndInput.value = timing.sourceEnd ?? "";
      sourceEndInput.setAttribute(
        "aria-label",
        copy("inspector.clipSourceEndLabel"),
      );
      markFocusable(sourceEndInput, "clip.sourceEnd");
      sourceEndInput.addEventListener("input", () =>
        onTimingSourceEndInput(sourceEndInput.value),
      );
      field("inspector.clipSourceEndLabel", sourceEndInput);
      const previewRangeButton = element(
        document,
        "button",
        copy("inspector.previewClipSourceRange"),
      );
      previewRangeButton.type = "button";
      previewRangeButton.className = "primary";
      markFocusable(previewRangeButton, "clip.previewSourceRange");
      previewRangeButton.addEventListener("click", () =>
        onPreviewSourceRange(selectedTrack.id, selectedClip),
      );
      nodes.push(previewRangeButton);
      if (candidatePreview && candidatePreviewKind === "track-source-range") {
        nodes.push(
          element(
            document,
            "p",
            copy("inspector.clipSourceRangeDiff", {
              fromStart: selectedClip.source_range
                ? String(durationSeconds(selectedClip.source_range.start))
                : "—",
              fromEnd: selectedClip.source_range
                ? String(durationSeconds(selectedClip.source_range.end))
                : "—",
              toStart: String(timing.sourceStart ?? "").trim() || "—",
              toEnd: String(timing.sourceEnd ?? "").trim() || "—",
            }),
          ),
        );
      }
      nodes.push(element(document, "h3", copy("inspector.clipTrackFlags")));
      const mutedLabel = element(document, "label");
      mutedLabel.className = "inspector-clip-toggle";
      const mutedInput = element(document, "input");
      mutedInput.type = "checkbox";
      mutedInput.checked = timing.trackMuted === true;
      mutedInput.setAttribute("aria-label", copy("inspector.clipTrackMuted"));
      markFocusable(mutedInput, "clip.trackMuted");
      mutedInput.addEventListener("change", () =>
        onTimingTrackMutedInput(mutedInput.checked),
      );
      mutedLabel.append(
        mutedInput,
        element(document, "span", copy("inspector.clipTrackMuted")),
      );
      nodes.push(mutedLabel);
      const lockedLabel = element(document, "label");
      lockedLabel.className = "inspector-clip-toggle";
      const lockedInput = element(document, "input");
      lockedInput.type = "checkbox";
      lockedInput.checked = timing.trackLocked === true;
      lockedInput.setAttribute("aria-label", copy("inspector.clipTrackLocked"));
      markFocusable(lockedInput, "clip.trackLocked");
      lockedInput.addEventListener("change", () =>
        onTimingTrackLockedInput(lockedInput.checked),
      );
      lockedLabel.append(
        lockedInput,
        element(document, "span", copy("inspector.clipTrackLocked")),
      );
      nodes.push(lockedLabel);
      const flagsPreview = element(
        document,
        "button",
        copy("inspector.previewClipTrackFlags"),
      );
      flagsPreview.type = "button";
      flagsPreview.className = "primary";
      markFocusable(flagsPreview, "clip.previewTrackFlags");
      flagsPreview.addEventListener("click", () =>
        onPreviewTrackFlags(selectedTrack.id),
      );
      nodes.push(flagsPreview);
      if (candidatePreview && candidatePreviewKind === "track-flags") {
        const flagText = (value) =>
          copy(value ? "inspector.trackFlagOn" : "inspector.trackFlagOff");
        nodes.push(
          element(
            document,
            "p",
            copy("inspector.clipTrackFlagsDiff", {
              fromMuted: flagText(selectedTrack.muted === true),
              toMuted: flagText(timing.trackMuted === true),
              fromLocked: flagText(selectedTrack.locked === true),
              toLocked: flagText(timing.trackLocked === true),
            }),
          ),
        );
      }
      if (typeof onRemoveTrackItem === "function") {
        const removeItem = element(
          document,
          "button",
          copy("inspector.removeTrackItem"),
        );
        removeItem.type = "button";
        markFocusable(removeItem, "clip.remove");
        removeItem.addEventListener("click", () =>
          onRemoveTrackItem(selectedTrack.id, selectedClip.id),
        );
        nodes.push(removeItem);
      }
    }
  }
  const primary = composition?.primary_scene_track;
  if (primary) {
    nodes.push(element(document, "p", copy("inspector.primaryTrack")));
    const placement = primary.placement ?? {};
    if (placement.mode === "sequential") {
      const refs = placement.ordered_refs ?? [];
      nodes.push(
        element(
          document,
          "p",
          copy("inspector.placement.sequential", {
            count: refs.length,
            scenes: refs
              .map(
                (ref) =>
                  sceneTitle(ref) ?? clipDisplayLabel({ label: ref }, 1, copy),
              )
              .join(" · "),
          }),
        ),
      );
    } else if (placement.mode === "free") {
      nodes.push(
        element(
          document,
          "p",
          copy("inspector.placement.free", {
            count: (placement.explicit_placements ?? []).length,
          }),
        ),
      );
    }
  }
  const tracks = composition?.tracks ?? [];
  if (tracks.length === 0) {
    nodes.push(element(document, "p", copy("inspector.noTracks")));
  } else {
    for (const track of tracks) {
      nodes.push(
        element(
          document,
          "p",
          copy("inspector.trackItem", {
            id: trackDisplayLabel(track, copy),
            items: (track.items ?? []).length,
            flags: copy("inspector.trackFlags", {
              muted: track.muted ?? false,
              locked: track.locked ?? false,
            }),
          }),
        ),
      );
      for (const [itemIndex, item] of (track.items ?? []).entries()) {
        nodes.push(
          element(
            document,
            "p",
            copy("inspector.trackItemDetail", {
              id: clipDisplayLabel(item, itemIndex + 1, copy),
              source: sourceLabel(item),
              start: durationSeconds(item.start).toFixed(2),
              seconds: durationSeconds(item.duration).toFixed(2),
            }),
          ),
        );
      }
      if (typeof onRemoveTrack === "function") {
        const removeTrack = element(
          document,
          "button",
          copy("inspector.removeTrack", { id: trackDisplayLabel(track, copy) }),
        );
        removeTrack.type = "button";
        removeTrack.disabled = track.locked === true;
        markFocusable(removeTrack, `track.remove.${track.id}`);
        removeTrack.addEventListener("click", () => onRemoveTrack(track.id));
        nodes.push(removeTrack);
      }
    }
  }
  if (typeof onAddTrack === "function") {
    for (const kind of ["audio", "caption"]) {
      if (tracks.some((track) => track.kind === kind)) continue;
      const addTrack = element(
        document,
        "button",
        copy(`inspector.addTrack.${kind}`),
      );
      addTrack.type = "button";
      markFocusable(addTrack, `track.add.${kind}`);
      addTrack.addEventListener("click", () => onAddTrack(kind));
      nodes.push(addTrack);
    }
  }
  if (typeof onBindAsset === "function" && bindableAssets) {
    for (const kind of ["audio", "caption"]) {
      const track = tracks.find((candidate) => candidate.kind === kind);
      if (!track) continue;
      nodes.push(element(document, "h3", copy(`inspector.bindAsset.${kind}`)));
      nodes.push(element(document, "p", copy("inspector.bindAsset.hint")));
      const candidates = bindableAssets[kind] ?? [];
      if (candidates.length === 0) {
        nodes.push(
          element(
            document,
            "p",
            copy("inspector.bindAsset.empty", {
              kind: copy(`inspector.trackKind.${kind}`),
            }),
          ),
        );
        continue;
      }
      for (const [candidateIndex, entry] of candidates.entries()) {
        const rawName = String(entry.asset.original_name ?? "").trim();
        const label = clipDisplayLabel(
          { label: rawName === "" ? copy("inspector.untitledAsset") : rawName },
          candidateIndex + 1,
          copy,
        );
        const button = element(
          document,
          "button",
          copy("inspector.bindAsset.use", { name: label }),
        );
        button.type = "button";
        markFocusable(
          button,
          `track.bindAsset.${kind}.${entry.asset.asset_id}`,
        );
        button.addEventListener("click", () =>
          onBindAsset(track.id, entry.asset),
        );
        nodes.push(button);
      }
    }
  }
  return nodes;
}
