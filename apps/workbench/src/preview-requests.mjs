/**
 * Pure builders for Host preview_change requests and real preview-frame
 * lookups. They validate UI input and translate intent to command shapes;
 * they never call Host or mutate state.
 */
import { durationSeconds } from "./format.mjs";

const TARGETS = [{ kind: "project_root" }];
const DEFAULT_TRANSFORM = {
  x: 0,
  y: 0,
  scale_x: 1,
  scale_y: 1,
  rotation_deg: 0,
};

/** Preview sampling rate used when the video goal does not declare one. */
export const DEFAULT_PREVIEW_FPS = Object.freeze({ num: 30, den: 1 });

function base({
  actorId,
  projectId,
  baseRevisionId,
  commands,
  targets = TARGETS,
}) {
  return {
    actorId,
    projectId,
    baseRevisionId,
    targets,
    inputDrafts: [],
    commands,
  };
}

export function requestCommandsPreview({
  actorId,
  projectId,
  baseRevisionId,
  commands,
}) {
  if (!Array.isArray(commands) || commands.length === 0) {
    throw new TypeError("candidate commands must be a non-empty array");
  }
  return base({ actorId, projectId, baseRevisionId, commands });
}

export function requestSetLayerText({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  layerId,
  text,
}) {
  if (text.trim().length === 0)
    throw new TypeError("candidate text must not be empty");
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      { command: "set_layer_text", scene_id: sceneId, layer_id: layerId, text },
    ],
  });
}

export function requestSceneDuration({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  seconds,
  previous,
}) {
  const value = Number(seconds);
  if (!Number.isFinite(value) || value <= 0)
    throw new TypeError("scene duration must be positive");
  const ticks = Math.max(
    1,
    Math.round((value * previous.timebase_den) / previous.timebase_num),
  );
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "set_scene_duration",
        scene_id: sceneId,
        duration: {
          ticks,
          timebase_num: previous.timebase_num,
          timebase_den: previous.timebase_den,
        },
      },
    ],
  });
}

export function requestAddScene({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  placement = null,
}) {
  const commands = [
    {
      command: "add_scene",
      scene_id: sceneId,
      duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
    },
  ];
  if (placement) {
    if (
      placement.mode !== "sequential" ||
      !Array.isArray(placement.ordered_refs)
    ) {
      throw new TypeError(
        "add_scene placement must be sequential ordered_refs",
      );
    }
    commands.push({ command: "set_primary_placement", placement });
  }
  return base({
    actorId,
    projectId,
    baseRevisionId,
    commands,
  });
}

export function requestAddTextLayer({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  layerId,
  text,
}) {
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "add_layer",
        scene_id: sceneId,
        layer: {
          id: layerId,
          parent: null,
          transform: { ...DEFAULT_TRANSFORM },
          opacity: 1,
          content: {
            kind: "text",
            text,
            font_family: "Microsoft YaHei",
            font_fallbacks: ["Segoe UI Emoji", "Segoe UI Symbol"],
            font_size: 42,
            color: { r: 237, g: 240, b: 246, a: 255 },
            max_width: null,
            line_height: null,
          },
        },
      },
    ],
  });
}

export function requestAddRectLayer({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  layerId,
}) {
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "add_layer",
        scene_id: sceneId,
        layer: {
          id: layerId,
          parent: null,
          transform: { ...DEFAULT_TRANSFORM },
          opacity: 1,
          content: {
            kind: "rect",
            width: 480,
            height: 270,
            color: { r: 90, g: 120, b: 180, a: 255 },
            corner_radius: 12,
          },
        },
      },
    ],
  });
}

export function requestAddImageLayer({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  layerId,
  reference,
}) {
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "add_layer",
        scene_id: sceneId,
        layer: {
          id: layerId,
          parent: null,
          transform: { ...DEFAULT_TRANSFORM },
          opacity: 1,
          content: {
            kind: "image",
            asset: {
              asset_id: reference.asset_id,
              content_hash: reference.content_hash,
            },
            width: 640,
            height: 360,
          },
        },
      },
    ],
  });
}

export function requestRemoveLayer({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  layerId,
}) {
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      { command: "remove_layer", scene_id: sceneId, layer_id: layerId },
    ],
  });
}

export function requestRemoveScene({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
}) {
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [{ command: "remove_scene", scene_id: sceneId }],
  });
}

export function requestLayerOpacity({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  layerId,
  opacity,
}) {
  const value = Number(opacity);
  if (!Number.isFinite(value) || value < 0 || value > 1) {
    throw new RangeError("layer opacity must be between 0 and 1");
  }
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "set_layer_opacity",
        scene_id: sceneId,
        layer_id: layerId,
        opacity: value,
      },
    ],
  });
}

export function requestLayerTransform({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  layerId,
  candidate,
}) {
  const transform = {
    x: Number(candidate.x),
    y: Number(candidate.y),
    scale_x: Number(candidate.scaleX),
    scale_y: Number(candidate.scaleY),
    rotation_deg: Number(candidate.rotation),
  };
  if (
    !Object.values(transform).every(Number.isFinite) ||
    transform.scale_x <= 0 ||
    transform.scale_y <= 0
  ) {
    throw new RangeError("layer transform is invalid");
  }
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "set_layer_transform",
        scene_id: sceneId,
        layer_id: layerId,
        transform,
      },
    ],
  });
}

const OVERLAY_ROLES = ["text", "image", "crop", "mask", "magnify", "highlight"];

export function requestSetLayerOverlayRole({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  layerId,
  overlayRole,
}) {
  const role = overlayRole === "" ? null : overlayRole;
  if (role !== null && !OVERLAY_ROLES.includes(role)) {
    throw new TypeError("unsupported overlay role");
  }
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "set_layer_overlay_role",
        scene_id: sceneId,
        layer_id: layerId,
        overlay_role: role,
      },
    ],
  });
}

export function requestSetLayerClipRect({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  layerId,
  clip,
}) {
  let clipRect = null;
  if (clip !== null) {
    const values = {
      x: Number(clip.x),
      y: Number(clip.y),
      width: Number(clip.width),
      height: Number(clip.height),
    };
    if (
      !Object.values(values).every(Number.isFinite) ||
      values.x < 0 ||
      values.y < 0 ||
      values.width <= 0 ||
      values.height <= 0 ||
      values.x + values.width > 1 ||
      values.y + values.height > 1
    ) {
      throw new RangeError(
        "overlay clip must be inside the unit canvas with positive size",
      );
    }
    clipRect = values;
  }
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "set_layer_clip_rect",
        scene_id: sceneId,
        layer_id: layerId,
        clip_rect: clipRect,
      },
    ],
  });
}

const ANIMATION_PROPERTIES = [
  "x",
  "y",
  "opacity",
  "scale_x",
  "scale_y",
  "rotation_deg",
];

export function requestAddAnimation({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  layerId,
  animationId,
  property,
  seconds,
  value,
  startValue,
}) {
  if (typeof animationId !== "string" || animationId.trim().length === 0) {
    throw new TypeError("animation id must not be empty");
  }
  if (!ANIMATION_PROPERTIES.includes(property))
    throw new TypeError("unsupported animation property");
  const durationSeconds = Number(seconds);
  const to = Number(value);
  const from = Number(startValue);
  if (!Number.isFinite(durationSeconds) || durationSeconds <= 0)
    throw new RangeError("animation time must be positive");
  if (!Number.isFinite(to) || !Number.isFinite(from))
    throw new TypeError("animation values must be numeric");
  if (property === "opacity" && (to < 0 || to > 1 || from < 0 || from > 1)) {
    throw new RangeError("opacity animation values must be between 0 and 1");
  }
  if (
    (property === "scale_x" || property === "scale_y") &&
    (to <= 0 || from <= 0)
  ) {
    throw new RangeError("scale animation values must be positive");
  }
  const endTicks = Math.round(durationSeconds * 1000);
  if (endTicks <= 0)
    throw new RangeError("animation time must be at least 1ms");
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "add_animation",
        scene_id: sceneId,
        animation: {
          id: animationId.trim(),
          target_id: layerId,
          property,
          keyframes: [
            {
              time: { ticks: 0, timebase_num: 1, timebase_den: 1000 },
              value: from,
            },
            {
              time: { ticks: endTicks, timebase_num: 1, timebase_den: 1000 },
              value: to,
            },
          ],
        },
      },
    ],
  });
}

export function requestRemoveAnimation({
  actorId,
  projectId,
  baseRevisionId,
  sceneId,
  animationId,
}) {
  if (typeof animationId !== "string" || animationId.trim().length === 0) {
    throw new TypeError("animation id must not be empty");
  }
  return base({
    targets: [{ kind: "scene", scene_id: sceneId }],
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "remove_animation",
        scene_id: sceneId,
        animation_id: animationId.trim(),
      },
    ],
  });
}

export function requestSetPrimaryPlacement({
  actorId,
  projectId,
  baseRevisionId,
  placement,
}) {
  if (!placement || !["sequential", "free"].includes(placement.mode)) {
    throw new TypeError("primary placement requires sequential or free mode");
  }
  if (
    placement.mode === "sequential" &&
    !Array.isArray(placement.ordered_refs)
  ) {
    throw new TypeError("sequential placement requires ordered_refs");
  }
  if (
    placement.mode === "free" &&
    !Array.isArray(placement.explicit_placements)
  ) {
    throw new TypeError("free placement requires explicit_placements");
  }
  return base({
    actorId,
    projectId,
    baseRevisionId,
    commands: [{ command: "set_primary_placement", placement }],
  });
}

export function requestSetTrackItemTiming({
  actorId,
  projectId,
  baseRevisionId,
  trackId,
  itemId,
  startSeconds,
  durationSeconds,
}) {
  if (typeof trackId !== "string" || trackId.trim().length === 0) {
    throw new TypeError("track id must not be empty");
  }
  if (typeof itemId !== "string" || itemId.trim().length === 0) {
    throw new TypeError("track item id must not be empty");
  }
  const startValue = Number(startSeconds);
  if (!Number.isFinite(startValue) || startValue < 0) {
    throw new TypeError("track item start must be non-negative");
  }
  const durationValue = Number(durationSeconds);
  if (!Number.isFinite(durationValue) || durationValue <= 0) {
    throw new TypeError("track item duration must be positive");
  }
  const toTime = (value, allowZero) => ({
    ticks: allowZero
      ? Math.max(0, Math.round(value * 1000))
      : Math.max(1, Math.round(value * 1000)),
    timebase_num: 1,
    timebase_den: 1000,
  });
  return base({
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "set_track_item_timing",
        track_id: trackId.trim(),
        item_id: itemId.trim(),
        start: toTime(startValue, true),
        duration: toTime(durationValue, false),
      },
    ],
  });
}

export function requestSetTrackItemSourceRange({
  actorId,
  projectId,
  baseRevisionId,
  trackId,
  itemId,
  startSeconds,
  endSeconds,
}) {
  if (typeof trackId !== "string" || trackId.trim().length === 0) {
    throw new TypeError("track id must not be empty");
  }
  if (typeof itemId !== "string" || itemId.trim().length === 0) {
    throw new TypeError("track item id must not be empty");
  }
  const startRaw = String(startSeconds ?? "").trim();
  const endRaw = String(endSeconds ?? "").trim();
  let sourceRange = null;
  if (startRaw !== "" || endRaw !== "") {
    if (startRaw === "" || endRaw === "") {
      throw new TypeError("source range requires both start and end seconds");
    }
    const start = Number(startRaw);
    const end = Number(endRaw);
    if (
      !Number.isFinite(start) ||
      start < 0 ||
      !Number.isFinite(end) ||
      end < 0
    ) {
      throw new TypeError("source range bounds must be non-negative");
    }
    const startTicks = Math.round(start * 1000);
    const endTicks = Math.round(end * 1000);
    if (endTicks <= startTicks) {
      throw new TypeError("source range end must be after start");
    }
    sourceRange = {
      start: { ticks: startTicks, timebase_num: 1, timebase_den: 1000 },
      end: { ticks: endTicks, timebase_num: 1, timebase_den: 1000 },
    };
  }
  return base({
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "set_track_item_source_range",
        track_id: trackId.trim(),
        item_id: itemId.trim(),
        source_range: sourceRange,
      },
    ],
  });
}

export function requestSetTrackFlags({
  actorId,
  projectId,
  baseRevisionId,
  trackId,
  muted,
  locked,
}) {
  if (typeof trackId !== "string" || trackId.trim().length === 0) {
    throw new TypeError("track id must not be empty");
  }
  if (typeof muted !== "boolean" || typeof locked !== "boolean") {
    throw new TypeError("track flags require boolean muted and locked values");
  }
  return base({
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "set_track_flags",
        track_id: trackId.trim(),
        muted,
        locked,
      },
    ],
  });
}

export function requestAddTrack({ actorId, projectId, baseRevisionId, track }) {
  if (
    !track ||
    typeof track !== "object" ||
    typeof track.id !== "string" ||
    track.id.trim().length === 0
  ) {
    throw new TypeError("new track requires a non-empty id");
  }
  if (!["audio", "caption"].includes(track.kind)) {
    throw new TypeError("new track kind must be audio or caption");
  }
  if (!Array.isArray(track.items) || track.items.length !== 0) {
    throw new TypeError("new timeline track starts empty");
  }
  if (
    typeof track.muted !== "boolean" ||
    typeof track.locked !== "boolean" ||
    !Number.isInteger(track.z_order)
  ) {
    throw new TypeError("new track requires boolean flags and integer z_order");
  }
  return base({
    actorId,
    projectId,
    baseRevisionId,
    commands: [{ command: "add_track", track }],
  });
}

export function requestRemoveTrack({
  actorId,
  projectId,
  baseRevisionId,
  trackId,
}) {
  if (typeof trackId !== "string" || trackId.trim().length === 0) {
    throw new TypeError("track id must not be empty");
  }
  return base({
    actorId,
    projectId,
    baseRevisionId,
    commands: [{ command: "remove_track", track_id: trackId.trim() }],
  });
}

export function requestAddTrackItem({
  actorId,
  projectId,
  baseRevisionId,
  trackId,
  item,
}) {
  if (typeof trackId !== "string" || trackId.trim().length === 0) {
    throw new TypeError("track id must not be empty");
  }
  if (
    !item ||
    typeof item !== "object" ||
    typeof item.id !== "string" ||
    item.id.trim().length === 0
  ) {
    throw new TypeError("track item requires a non-empty id");
  }
  if (item.source?.kind === "asset") {
    if (
      typeof item.source.asset?.asset_id !== "string" ||
      typeof item.source.asset?.content_hash !== "string"
    ) {
      throw new TypeError(
        "asset track item requires asset_id and content_hash",
      );
    }
  } else if (item.source?.kind === "scene") {
    if (
      typeof item.source.scene_id !== "string" ||
      item.source.scene_id.trim().length === 0
    ) {
      throw new TypeError("scene track item requires scene_id");
    }
  } else {
    throw new TypeError("track item source must be asset or scene");
  }
  const validTime = (value) =>
    value &&
    Number.isInteger(value.ticks) &&
    value.ticks >= 0 &&
    Number.isInteger(value.timebase_num) &&
    value.timebase_num > 0 &&
    Number.isInteger(value.timebase_den) &&
    value.timebase_den > 0;
  if (
    !validTime(item.start) ||
    !validTime(item.duration) ||
    item.duration.ticks <= 0
  ) {
    throw new TypeError(
      "track item requires valid start and positive duration",
    );
  }
  return base({
    actorId,
    projectId,
    baseRevisionId,
    commands: [{ command: "add_track_item", track_id: trackId.trim(), item }],
  });
}

export function requestRemoveTrackItem({
  actorId,
  projectId,
  baseRevisionId,
  trackId,
  itemId,
}) {
  if (typeof trackId !== "string" || trackId.trim().length === 0) {
    throw new TypeError("track id must not be empty");
  }
  if (typeof itemId !== "string" || itemId.trim().length === 0) {
    throw new TypeError("track item id must not be empty");
  }
  return base({
    actorId,
    projectId,
    baseRevisionId,
    commands: [
      {
        command: "remove_track_item",
        track_id: trackId.trim(),
        item_id: itemId.trim(),
      },
    ],
  });
}

function normalizePreviewFps(fps) {
  const num = Number(fps?.num);
  const den = Number(fps?.den);
  if (
    !Number.isInteger(num) ||
    !Number.isInteger(den) ||
    num <= 0 ||
    den <= 0
  ) {
    throw new RangeError(
      "preview frame fps must be a positive rational num/den",
    );
  }
  return { num, den };
}

function normalizePreviewFonts(fonts) {
  if (!Array.isArray(fonts) || fonts.length === 0) {
    throw new TypeError("preview frame requires at least one font resource");
  }
  return fonts.map((font) => {
    const family = typeof font?.family === "string" ? font.family.trim() : "";
    const path = typeof font?.path === "string" ? font.path.trim() : "";
    const sha256 = typeof font?.sha256 === "string" ? font.sha256 : "";
    if (family === "" || path === "") {
      throw new TypeError("preview frame font requires family and path");
    }
    if (!/^[0-9a-f]{64}$/.test(sha256)) {
      throw new TypeError(
        "preview frame font requires a lowercase sha256 content hash",
      );
    }
    return { family, path, sha256 };
  });
}

/**
 * Builds the PreviewFrame host request payload. The Host rejects unknown
 * fields and validates actor and idempotency key, so this builder mirrors
 * those rules before any call is made.
 */
export function requestPreviewFrame({
  actorId,
  projectId,
  revisionId,
  frameIndex,
  fps,
  fonts,
  requestKey,
}) {
  if (typeof projectId !== "string" || projectId.trim() === "") {
    throw new TypeError("preview frame project id must not be empty");
  }
  if (typeof revisionId !== "string" || revisionId.trim() === "") {
    throw new TypeError("preview frame revision id must not be empty");
  }
  if (typeof actorId !== "string" || actorId.trim() === "") {
    throw new TypeError("preview frame actor must not be empty");
  }
  if (
    typeof requestKey !== "string" ||
    !/^[A-Za-z0-9_.:-]{1,255}$/.test(requestKey)
  ) {
    throw new TypeError(
      "preview frame request key must use 1..255 idempotency characters",
    );
  }
  if (!Number.isInteger(frameIndex) || frameIndex < 0) {
    throw new RangeError("preview frame index must be a non-negative integer");
  }
  return {
    actorId,
    projectId,
    revisionId,
    frameIndex,
    fps: normalizePreviewFps(fps),
    fonts: normalizePreviewFonts(fonts),
    requestKey,
  };
}

/** Cache key for one rendered frame of one adopted revision at one fps. */
export function previewFrameCacheKey({ revisionId, frameIndex, fps }) {
  if (typeof revisionId !== "string" || revisionId.trim() === "") {
    throw new TypeError("preview frame cache key requires revision id");
  }
  if (!Number.isInteger(frameIndex) || frameIndex < 0) {
    throw new RangeError(
      "preview frame cache key requires a non-negative frame index",
    );
  }
  const normalized = normalizePreviewFps(fps);
  return `${revisionId}:${frameIndex}@${normalized.num}/${normalized.den}`;
}

/** Video goal fps for preview sampling, falling back to 30/1 when unset. */
export function previewFpsFromGoal(goal) {
  const candidate = goal?.target_fps;
  if (
    candidate &&
    Number.isInteger(candidate.num) &&
    Number.isInteger(candidate.den) &&
    candidate.num > 0 &&
    candidate.den > 0
  ) {
    return { num: candidate.num, den: candidate.den };
  }
  return { ...DEFAULT_PREVIEW_FPS };
}

function placementStartSeconds(placement, sceneById, sceneOrder, sceneId) {
  if (placement?.mode === "free") {
    const placements = Array.isArray(placement.explicit_placements)
      ? placement.explicit_placements
      : [];
    const entry = placements.find((item) => item?.scene_id === sceneId);
    return entry ? durationSeconds(entry.start) : null;
  }
  if (placement && placement.mode !== "sequential") return null;
  const orderedRefs =
    Array.isArray(placement?.ordered_refs) && placement.ordered_refs.length > 0
      ? placement.ordered_refs
      : sceneOrder;
  if (!orderedRefs.includes(sceneId)) return null;
  const gaps = Array.isArray(placement?.constraints)
    ? placement.constraints
    : [];
  let total = 0;
  for (const ref of orderedRefs) {
    if (ref === sceneId) return total;
    const scene = sceneById.get(ref);
    if (!scene || scene.duration?.kind !== "fixed") return null;
    total += durationSeconds(scene.duration.duration);
    for (const constraint of gaps) {
      if (constraint?.kind !== "gap" || constraint.after_scene !== ref)
        continue;
      total += durationSeconds(constraint.duration);
    }
  }
  return null;
}

/**
 * Resolves the primary-timeline frame index at the start of a scene. Only
 * placements whose start time is fully derivable (sequential fixed durations
 * with explicit gaps, or free explicit placements) produce a target; anything
 * else returns null so the caller keeps the approximate editor preview.
 */
export function scenePreviewFrameTarget({ composition, sceneId, fps }) {
  if (!composition || typeof sceneId !== "string" || sceneId === "")
    return null;
  const scenes = Array.isArray(composition.scenes) ? composition.scenes : [];
  const sceneById = new Map(scenes.map((scene) => [scene?.id, scene]));
  if (!sceneById.has(sceneId)) return null;
  const placement = composition.primary_scene_track?.placement ?? null;
  const startSeconds = placementStartSeconds(
    placement,
    sceneById,
    scenes.map((scene) => scene.id),
    sceneId,
  );
  if (
    startSeconds === null ||
    !Number.isFinite(startSeconds) ||
    startSeconds < 0
  )
    return null;
  const normalized = normalizePreviewFps(fps);
  const exact = (startSeconds * normalized.num) / normalized.den;
  const frameIndex = Math.max(0, Math.ceil(exact - 1e-9));
  return { frameIndex, fps: normalized };
}

/**
 * Resolves the primary-timeline scene and global frame index at a playhead
 * position using the Host-resolved placements (authoritative start/end).
 * Returns null in gaps, without a resolved timeline, or for invalid times so
 * callers can keep the explicit approximate/shot-start fallback.
 */
export function playheadPreviewFrameTarget({
  resolvedTimeline,
  playheadMs,
  fps,
}) {
  if (!resolvedTimeline || !Number.isFinite(playheadMs) || playheadMs < 0)
    return null;
  const placements = resolvedTimeline.primary_scene_track?.placements;
  if (!Array.isArray(placements) || placements.length === 0) return null;
  const normalized = normalizePreviewFps(fps);
  for (const placement of placements) {
    if (typeof placement?.scene_id !== "string" || placement.scene_id === "")
      continue;
    const start = durationSeconds(placement.start) * 1000;
    const end = durationSeconds(placement.end) * 1000;
    if (!Number.isFinite(start) || !Number.isFinite(end) || end <= start)
      continue;
    if (playheadMs < start || playheadMs >= end) continue;
    const frameAt = (seconds) => (seconds * normalized.num) / normalized.den;
    const startFrame = Math.max(0, Math.ceil(frameAt(start / 1000) - 1e-9));
    const endExclusive = Math.max(
      startFrame + 1,
      Math.ceil(frameAt(end / 1000) - 1e-9),
    );
    const frameIndex = Math.min(
      endExclusive - 1,
      Math.max(startFrame, Math.floor(frameAt(playheadMs / 1000) + 1e-9)),
    );
    return { sceneId: placement.scene_id, frameIndex, fps: normalized };
  }
  return null;
}
