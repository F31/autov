import { errorMessageKey } from "./errors.mjs";
import { durationSeconds } from "./format.mjs";
import { t } from "./i18n.mjs";

const zhCopy = (key, params) => t("zh-CN", key, params);
const RAW_ID_PATTERN =
  /^(scene|layer|track|clip|job|plan|revision|asset|draft|artifact|proposal|acceptance|delivery|check)[-_]/i;
const TRACK_KINDS = Object.freeze(["scene", "audio", "caption", "overlay"]);
const JOB_KINDS = Object.freeze(["operation", "preparation", "production"]);
const JOB_STATES = Object.freeze([
  "queued",
  "running",
  "verifying",
  "succeeded",
  "input_required",
  "reconciling",
  "retry_wait",
  "failed",
  "cancelling",
  "cancelled",
]);
const SCENE_TITLE_MAX_CHARS = 16;

function copyOf(copy) {
  return typeof copy === "function" ? copy : zhCopy;
}

function textOf(value) {
  return String(value ?? "")
    .replace(/\s+/g, " ")
    .trim();
}

/**
 * True when a value is a machine identifier (scene-…, job-…, plan-…) that must
 * not be used as visible copy. Presentation helpers only use such values for
 * data attributes, aria labels and technical details.
 */
export function looksLikeRawId(value) {
  return RAW_ID_PATTERN.test(String(value ?? "").trim());
}

/** Truncates a machine identifier for the collapsed technical-details area. */
export function rawIdShort(id) {
  const text = String(id ?? "").trim();
  if (!text) return "";
  return text.length > 8 ? `${text.slice(0, 8)}…` : text;
}

/**
 * Human-readable shot title: the first non-empty text layer, otherwise a
 * numbered "镜头 N" label. `index` is the 1-based display position.
 */
export function sceneDisplayTitle(scene, index = 1, copy = zhCopy) {
  const resolve = copyOf(copy);
  const layers = Array.isArray(scene?.layers) ? scene.layers : [];
  const textLayer = layers.find(
    (layer) =>
      layer?.content?.kind === "text" && textOf(layer.content?.text) !== "",
  );
  const text = textOf(textLayer?.content?.text);
  if (text !== "") {
    return text.length > SCENE_TITLE_MAX_CHARS
      ? `${text.slice(0, SCENE_TITLE_MAX_CHARS)}…`
      : text;
  }
  const numeric = Number(index);
  const displayIndex =
    Number.isFinite(numeric) && numeric > 0 ? Math.floor(numeric) : 1;
  return resolve("presentation.shotTitle", { index: displayIndex });
}

/** Formats a duration in seconds for meta lines; unknown values stay honest. */
export function formatDuration(seconds, copy = zhCopy) {
  const resolve = copyOf(copy);
  const numeric = Number(seconds);
  if (!Number.isFinite(numeric) || numeric < 0) {
    return resolve("presentation.durationUnknown");
  }
  return resolve("presentation.duration", { seconds: numeric.toFixed(1) });
}

/** One-line shot meta summary: layer count plus duration when the scene is fixed. */
export function sceneSummary(scene, copy = zhCopy) {
  const resolve = copyOf(copy);
  const layerCount = Array.isArray(scene?.layers) ? scene.layers.length : 0;
  const seconds =
    scene?.duration?.kind === "fixed"
      ? durationSeconds(scene.duration.duration)
      : NaN;
  return resolve("presentation.sceneSummary", {
    layers: layerCount,
    duration: formatDuration(seconds, resolve),
  });
}

/** Localized track name (画面轨 / 旁白轨 / 字幕轨 / 叠加轨) instead of raw ids. */
export function trackDisplayLabel(track, copy = zhCopy) {
  const resolve = copyOf(copy);
  const kind = typeof track === "string" ? track : track?.kind;
  return resolve(
    TRACK_KINDS.includes(kind)
      ? `presentation.track.${kind}`
      : "presentation.track.unknown",
  );
}

const LAYER_KINDS = Object.freeze(["text", "image", "rect"]);

/**
 * Human layer name for scene trees and inspector headers: text content (short)
 * or "<kind> N"; machine layer ids stay on aria-label / focus keys only.
 */
export function layerDisplayLabel(layer, index = 1, copy = zhCopy) {
  const resolve = copyOf(copy);
  const kind = layer?.content?.kind;
  if (kind === "text") {
    const text = textOf(layer.content?.text);
    if (text !== "") {
      return text.length > 12 ? `${text.slice(0, 12)}…` : text;
    }
  }
  const kindLabel = resolve(
    LAYER_KINDS.includes(kind)
      ? `presentation.layerKind.${kind}`
      : "presentation.layerKind.unknown",
  );
  const numeric = Number(index);
  const displayIndex =
    Number.isFinite(numeric) && numeric > 0 ? Math.floor(numeric) : 1;
  return resolve("presentation.layerLabel", {
    kind: kindLabel,
    index: displayIndex,
  });
}

/**
 * Localized clip label: keeps human labels, hides scene/item identifiers behind
 * a numbered "片段 N" label, and names gaps explicitly.
 */
export function clipDisplayLabel(clip, index = 1, copy = zhCopy) {
  const resolve = copyOf(copy);
  if (clip?.kind === "gap") return resolve("presentation.gapClip");
  const label = textOf(clip?.label);
  if (label !== "" && !looksLikeRawId(label)) {
    return label;
  }
  const numeric = Number(index);
  const displayIndex =
    Number.isFinite(numeric) && numeric > 0 ? Math.floor(numeric) : 1;
  return resolve("presentation.clip", { index: displayIndex });
}

/** Zero-padded shot number used on cards and inspector kickers ("02"). */
export function shotNumber(index) {
  const numeric = Number(index);
  const displayIndex =
    Number.isFinite(numeric) && numeric > 0 ? Math.floor(numeric) : 1;
  return String(displayIndex).padStart(2, "0");
}

/**
 * Cumulative start/end time of a scene assuming sequential fixed durations.
 * Returns null when the scene cannot be located; endMs is null when a duration
 * is not fixed and therefore unknown.
 */
export function sceneRangeMs(scenes, sceneId) {
  const list = Array.isArray(scenes) ? scenes : [];
  let cursor = 0;
  for (const scene of list) {
    const fixed =
      scene?.duration?.kind === "fixed"
        ? durationSeconds(scene.duration.duration)
        : null;
    const startMs = cursor;
    const endMs = fixed === null ? null : cursor + fixed * 1000;
    if (scene?.id === sceneId) return { startMs, endMs };
    if (fixed === null) return null;
    cursor += fixed * 1000;
  }
  return null;
}

function greatestCommonDivisor(a, b) {
  let left = Math.abs(Math.floor(a));
  let right = Math.abs(Math.floor(b));
  while (right > 0) {
    const next = left % right;
    left = right;
    right = next;
  }
  return left;
}

/** Aspect ratio label (e.g. "16:9") from a canvas spec, or null when unknown. */
export function aspectRatioLabel(canvasSpec) {
  const width = Number(canvasSpec?.width);
  const height = Number(canvasSpec?.height);
  if (
    !Number.isFinite(width) ||
    !Number.isFinite(height) ||
    width <= 0 ||
    height <= 0
  )
    return null;
  const divisor = greatestCommonDivisor(width, height);
  if (divisor <= 0) return null;
  return `${Math.floor(width) / divisor}:${Math.floor(height) / divisor}`;
}

/** Readable job title from its kind and (optional) project name. */
export function jobDisplayTitle(job, projectName = null, copy = zhCopy) {
  const resolve = copyOf(copy);
  const kindLabel = resolve(
    JOB_KINDS.includes(job?.kind)
      ? `jobs.kind.${job.kind}`
      : "presentation.jobKind",
  );
  const project = textOf(projectName);
  return project === ""
    ? kindLabel
    : resolve("presentation.jobTitle", { project, kind: kindLabel });
}

/** Localized job state label with an honest fallback for unknown states. */
export function jobStateLabel(state, copy = zhCopy) {
  const resolve = copyOf(copy);
  return JOB_STATES.includes(state)
    ? resolve(`jobs.state.${state}`)
    : resolve("presentation.unknownState");
}

/** Formats milliseconds as mm:ss.d for transport and timeline chrome. */
export function formatTimecode(ms) {
  const numeric = Number(ms);
  const total = Number.isFinite(numeric) && numeric > 0 ? numeric : 0;
  const tenths = Math.floor(total / 100);
  const minutes = Math.floor(tenths / 600);
  const seconds = Math.floor((tenths % 600) / 10);
  const fraction = tenths % 10;
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}.${fraction}`;
}

const KNOWN_CODE_KEYS = Object.freeze({
  validation_failed: "errors.validation",
  invalid_input: "errors.validation",
  not_found: "errors.notFound",
  project_not_found: "errors.notFound",
  permission_denied: "errors.permissionDenied",
  forbidden: "errors.permissionDenied",
});

function domainMessageKey(error) {
  if (error && typeof error === "object") {
    const shared = errorMessageKey(error);
    if (shared !== "errors.generic") return shared;
  }
  const code = typeof error?.code === "string" ? error.code : "";
  if (Object.prototype.hasOwnProperty.call(KNOWN_CODE_KEYS, code))
    return KNOWN_CODE_KEYS[code];
  const message = rawErrorText(error);
  if (
    /does not (?:draw|support)[\s\S]*(?:overlay|caption|audio)|M0 2D (?:scene )?renderer/i.test(
      message,
    )
  ) {
    return "errors.rendererTrackUnsupported";
  }
  if (
    /conflict|revision/i.test(message) &&
    /changed|stale|newer/i.test(message)
  ) {
    return "errors.exportHeadChanged";
  }
  return "errors.generic";
}

function rawErrorText(error) {
  if (typeof error === "string") return error.trim();
  if (!error || typeof error !== "object") return "";
  return textOf(error.message ?? error.details?.message ?? "");
}

/**
 * Maps an error (HostRpcError, Error or string) to a localized, actionable
 * message while preserving the raw backend text for the technical-details fold.
 */
export function errorDisplay(error, copy = zhCopy) {
  const resolve = copyOf(copy);
  const key = domainMessageKey(error);
  const detail = rawErrorText(error);
  return {
    key,
    message: resolve(key),
    code: typeof error?.code === "string" ? error.code : null,
    detail: detail === "" ? null : detail,
  };
}
