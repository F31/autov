import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";
/** Read-only inspector for the real timeline composition tracks/placement. */
export function renderTimelineInspector({
  document,
  copy,
  markFocusable = () => {},
  composition,
  selection = null,
  timing = null,
  candidatePreview = null,
  candidatePreviewKind = null,
  onTimingStartInput = () => {},
  onTimingDurationInput = () => {},
  onPreviewTiming = () => {}
}) {
  const nodes = [element(document, "h3", copy("inspector.timelineTracks"))];
  const selectedTrack = selection?.kind === "clip"
    ? (composition?.tracks ?? []).find((item) => item.id === selection.trackId) ?? null
    : null;
  const selectedClip = selectedTrack && selection.clipId
    ? (selectedTrack.items ?? []).find((item) => item.id === selection.clipId) ?? null
    : null;
  if (selection?.kind === "clip") {
    nodes.push(element(document, "p", copy("inspector.selectedClip", {
      track: selection.trackId ?? "—",
      clip: selection.clipId ?? "—",
      source: selectedClip?.source?.kind === "scene" ? selectedClip.source.scene_id
        : selectedClip?.source?.asset?.asset_id ?? "—"
    })));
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
      startInput.addEventListener("input", () => onTimingStartInput(startInput.value));
      field("inspector.clipStartLabel", startInput);
      const durationInput = element(document, "input");
      durationInput.type = "number";
      durationInput.min = "0.1";
      durationInput.step = "0.1";
      durationInput.className = "field";
      durationInput.value = timing.duration;
      durationInput.setAttribute("aria-label", copy("inspector.clipDurationLabel"));
      markFocusable(durationInput, "clip.duration");
      durationInput.addEventListener("input", () => onTimingDurationInput(durationInput.value));
      field("inspector.clipDurationLabel", durationInput);
      const previewButton = element(document, "button", copy("inspector.previewClipTiming"));
      previewButton.type = "button";
      previewButton.className = "primary";
      markFocusable(previewButton, "clip.previewTiming");
      previewButton.addEventListener("click", () => onPreviewTiming(selectedTrack.id, selectedClip));
      nodes.push(previewButton);
      if (candidatePreview && candidatePreviewKind === "track-timing") {
        nodes.push(element(document, "p", copy("inspector.clipTimingDiff", {
          fromStart: durationSeconds(selectedClip.start),
          fromDuration: durationSeconds(selectedClip.duration),
          toStart: Number(timing.start),
          toDuration: Number(timing.duration)
        })));
      }
    }
  }
  const primary = composition?.primary_scene_track;
  if (primary) {
    nodes.push(element(document, "p", copy("inspector.primaryTrack", { id: primary.id })));
    const placement = primary.placement ?? {};
    if (placement.mode === "sequential") {
      const refs = placement.ordered_refs ?? [];
      nodes.push(element(document, "p", copy("inspector.placement.sequential", {
        count: refs.length,
        scenes: refs.join(", ")
      })));
    } else if (placement.mode === "free") {
      nodes.push(element(document, "p", copy("inspector.placement.free", {
        count: (placement.explicit_placements ?? []).length
      })));
    }
  }
  const tracks = composition?.tracks ?? [];
  if (tracks.length === 0) {
    nodes.push(element(document, "p", copy("inspector.noTracks")));
  } else {
    for (const track of tracks) {
      nodes.push(element(document, "p", copy("inspector.trackItem", {
        id: track.id,
        kind: copy(`inspector.trackKind.${track.kind}`),
        items: (track.items ?? []).length,
        flags: copy("inspector.trackFlags", { muted: track.muted ?? false, locked: track.locked ?? false })
      })));
      for (const item of track.items ?? []) {
        nodes.push(element(document, "p", copy("inspector.trackItemDetail", {
          id: item.id,
          source: item.source?.kind === "scene" ? item.source.scene_id : item.source?.asset?.asset_id ?? "",
          start: durationSeconds(item.start).toFixed(2),
          seconds: durationSeconds(item.duration).toFixed(2)
        })));
      }
    }
  }
  return nodes;
}
