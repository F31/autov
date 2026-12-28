import { durationSeconds } from "./format.mjs";

function seconds(value, digits = 2) {
  if (!value) return "—";
  return `${durationSeconds(value).toFixed(digits)}s`;
}

function transformText(transform) {
  if (!transform) return "—";
  const n = (value) =>
    typeof value === "number" ? Number(value.toFixed(3)) : value;
  return `x ${n(transform.x ?? 0)} · y ${n(transform.y ?? 0)} · scale ${n(transform.scale_x ?? 1)}×${n(transform.scale_y ?? 1)} · rotation ${n(transform.rotation_deg ?? 0)}°`;
}

function sourceRangeText(range) {
  if (!range) return "—";
  return `${seconds(range.start)} – ${seconds(range.end)}`;
}

function flagsText(value) {
  return `muted ${value?.muted ? "true" : "false"} · locked ${value?.locked ? "true" : "false"}`;
}

function placementText(placement) {
  if (!placement) return "—";
  if (placement.mode === "sequential")
    return `sequential · ${(placement.ordered_refs ?? []).length} scenes`;
  return `free · ${(placement.explicit_placements ?? []).length} scenes`;
}

function clipText(item) {
  if (!item) return "—";
  return `start ${seconds(item.start)} · duration ${seconds(item.duration)}`;
}

function jsonText(value) {
  if (value === undefined) return "—";
  let text;
  try {
    text = JSON.stringify(value);
  } catch {
    text = String(value);
  }
  return text.length > 180 ? `${text.slice(0, 177)}…` : text;
}

function findScene(composition, sceneId) {
  return (
    (composition?.scenes ?? []).find((scene) => scene.id === sceneId) ?? null
  );
}

function findLayer(composition, sceneId, layerId) {
  return (
    (findScene(composition, sceneId)?.layers ?? []).find(
      (layer) => layer.id === layerId,
    ) ?? null
  );
}

function findTrack(composition, trackId) {
  return (
    (composition?.tracks ?? []).find((track) => track.id === trackId) ?? null
  );
}

function findTrackItem(composition, trackId, itemId) {
  return (
    (findTrack(composition, trackId)?.items ?? []).find(
      (item) => item.id === itemId,
    ) ?? null
  );
}

function animationText(animation) {
  if (!animation) return "—";
  const keyframes = animation.keyframes ?? [];
  const from = keyframes[0]?.value ?? "—";
  const to = keyframes[keyframes.length - 1]?.value ?? "—";
  return `${animation.property ?? "animation"} ${from} → ${to}`;
}

function targetText(command) {
  if (command.track_id && command.item_id)
    return `${command.track_id} / ${command.item_id}`;
  if (command.track_id) return command.track_id;
  if (command.scene_id && command.layer_id)
    return `${command.scene_id} / ${command.layer_id}`;
  if (command.scene_id && command.animation_id)
    return `${command.scene_id} / ${command.animation_id}`;
  if (command.scene_id) return command.scene_id;
  if (command.placement) return "primary_scene_track";
  return command.layer?.id ?? command.track?.id ?? command.item?.id ?? "—";
}

/**
 * Turn the exact preview request commands plus the currently adopted
 * composition into readable before/after rows. Before values are only read
 * from the composition; unsupported or missing values remain "—".
 */
export function buildPreviewChanges(commands = [], composition = null) {
  return commands.map((command) => {
    const sceneId = command.scene_id;
    const layer = findLayer(composition, sceneId, command.layer_id);
    const scene = findScene(composition, sceneId);
    const track = findTrack(composition, command.track_id);
    const item = findTrackItem(composition, command.track_id, command.item_id);
    const animation =
      (scene?.animations ?? []).find(
        (entry) => entry.id === command.animation_id,
      ) ?? null;
    let before = "—";
    let after = "—";
    switch (command.command) {
      case "set_layer_text":
        before = layer?.content?.kind === "text" ? layer.content.text : "—";
        after = command.text ?? "—";
        break;
      case "set_scene_duration":
        before =
          scene?.duration?.kind === "fixed"
            ? seconds(scene.duration.duration)
            : "—";
        after = seconds(command.duration);
        break;
      case "set_layer_opacity":
        before = layer?.opacity ?? "—";
        after = command.opacity ?? "—";
        break;
      case "set_layer_transform":
        before = transformText(layer?.transform);
        after = transformText(command.transform);
        break;
      case "remove_layer":
        before = layer?.content?.kind
          ? `${layer.content.kind} · ${command.layer_id}`
          : (command.layer_id ?? "—");
        after = "—";
        break;
      case "remove_scene":
        before = sceneId ?? "—";
        after = "—";
        break;
      case "add_scene":
        before = "—";
        after = `${command.scene_id ?? "—"} · ${seconds(command.duration)}`;
        break;
      case "add_layer":
        before = "—";
        after = `${command.layer?.content?.kind ?? "layer"} · ${command.layer?.id ?? "—"}`;
        break;
      case "add_animation":
        before = "—";
        after = animationText(command.animation);
        break;
      case "remove_animation":
        before = animationText(animation);
        after = "—";
        break;
      case "set_primary_placement":
        before = placementText(composition?.primary_scene_track?.placement);
        after = placementText(command.placement);
        break;
      case "set_track_item_timing":
        before = clipText(item);
        after = clipText(command);
        break;
      case "set_track_item_source_range":
        before = sourceRangeText(item?.source_range);
        after = sourceRangeText(command.source_range);
        break;
      case "set_track_flags":
        before = flagsText(track);
        after = flagsText(command);
        break;
      case "add_track":
        before = "—";
        after = `${command.track?.kind ?? "track"} · ${command.track?.id ?? "—"}`;
        break;
      case "remove_track":
        before = `${track?.kind ?? "track"} · ${command.track_id ?? "—"}`;
        after = "—";
        break;
      case "add_track_item":
        before = "—";
        after = command.item?.id ?? "—";
        break;
      case "remove_track_item":
        before = command.item_id ?? "—";
        after = "—";
        break;
      default:
        after = jsonText(command);
        break;
    }
    return {
      labelKey: `candidates.command.${command.command ?? "unknown"}`,
      commandName: command.command ?? "unknown",
      target: targetText(command),
      before: String(before),
      after: String(after),
    };
  });
}
