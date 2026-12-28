/**
 * Real preview-frame state slice: consumes the landed PreviewFrame host
 * contract (preview_frame -> PreviewFrameStarted -> GetJobResult ->
 * ArtifactKind::PreviewFrame) and caches the resolved media URL per
 * revision + frame index + fps. Every failure, timeout or missing capability
 * falls back to the approximate editor preview with an explicit reason; no
 * frame, URL or job result is ever fabricated. Host calls and render/context
 * access are injected.
 */
import {
  previewFrameCacheKey,
  requestPreviewFrame,
} from "./preview-requests.mjs";

const MAX_CACHED_FRAMES = 16;
const TERMINAL_FAILURE_STATES = new Set(["failed", "cancelled"]);

function sanitizeKeyPart(value) {
  return String(value).replace(/[^A-Za-z0-9_.:-]/g, "-");
}

export function createPreviewFrameController({
  bridge,
  actorId,
  render = () => {},
  getContext,
  getFonts = () => null,
  requestNonce = () => Math.random().toString(36).slice(2, 10),
  mediaUrl = () => null,
  pollIntervalMs = 250,
  timeoutMs = 30000,
  maxPolls = 240,
  now = () => Date.now(),
  sleep = (ms) => new Promise((resolve) => globalThis.setTimeout(resolve, ms)),
}) {
  const entries = new Map();
  const mediaRetryKeys = new Set();
  let epoch = 0;

  function isCurrent(entry, projectId, myEpoch) {
    return (
      myEpoch === epoch &&
      getContext()?.projectId === projectId &&
      entries.get(entry.key) === entry
    );
  }

  function prune() {
    if (entries.size <= MAX_CACHED_FRAMES) return;
    for (const [key, entry] of entries) {
      if (entries.size <= MAX_CACHED_FRAMES) break;
      if (entry.state !== "loading") entries.delete(key);
    }
  }

  function settle(entry, projectId, myEpoch, patch) {
    if (!isCurrent(entry, projectId, myEpoch)) return false;
    Object.assign(entry, patch, { updatedAt: now() });
    render();
    return true;
  }

  function cancelEntry(entry) {
    if (
      !entry ||
      entry.cancelRequested ||
      typeof entry.jobId !== "string" ||
      entry.jobId === ""
    )
      return;
    if (typeof bridge?.cancelJob !== "function") return;
    entry.cancelRequested = true;
    try {
      const pending = bridge.cancelJob({ jobId: entry.jobId });
      if (pending && typeof pending.catch === "function")
        pending.catch(() => {});
    } catch {
      // Cancellation is best-effort; the job's own lease/terminal state remains authoritative.
    }
  }

  function resolveFonts() {
    try {
      return typeof getFonts === "function" ? getFonts() : getFonts;
    } catch {
      return null;
    }
  }

  async function run(entry, projectId, myEpoch) {
    // Never settle synchronously inside ensure(): a render call may be what
    // created the entry.
    await Promise.resolve();
    if (!isCurrent(entry, projectId, myEpoch)) return;
    if (
      !bridge ||
      typeof bridge.previewFrame !== "function" ||
      typeof bridge.getJobResult !== "function"
    ) {
      settle(entry, projectId, myEpoch, {
        state: "failed",
        reason: "unsupported",
      });
      return;
    }
    const fonts = resolveFonts();
    if (!Array.isArray(fonts) || fonts.length === 0) {
      settle(entry, projectId, myEpoch, { state: "failed", reason: "fonts" });
      return;
    }
    let request;
    try {
      const requestKey = sanitizeKeyPart(
        `preview-${entry.revisionId}-${entry.frameIndex}-${entry.fps.num}x${entry.fps.den}-${requestNonce()}`,
      ).slice(0, 255);
      request = requestPreviewFrame({
        actorId,
        projectId,
        revisionId: entry.revisionId,
        frameIndex: entry.frameIndex,
        fps: entry.fps,
        fonts,
        requestKey,
      });
    } catch {
      settle(entry, projectId, myEpoch, { state: "failed", reason: "invalid" });
      return;
    }
    const startedAt = now();
    let phase = "request";
    let jobId = "";
    try {
      const started = await bridge.previewFrame({
        actorId: request.actorId,
        projectId: request.projectId,
        revisionId: request.revisionId,
        frameIndex: request.frameIndex,
        fps: request.fps,
        fonts: request.fonts,
        requestKey: request.requestKey,
      });
      jobId =
        typeof started?.job?.job_id === "string" ? started.job.job_id : "";
      if (jobId === "") {
        if (isCurrent(entry, projectId, myEpoch)) {
          settle(entry, projectId, myEpoch, {
            state: "failed",
            reason: "request",
          });
        }
        return;
      }
      entry.planId =
        typeof started.plan_id === "string" ? started.plan_id : null;
      entry.jobId = jobId;
      if (!isCurrent(entry, projectId, myEpoch)) {
        cancelEntry(entry);
        return;
      }
      phase = "job";
      let job = started.job;
      for (let poll = 0; ; poll += 1) {
        if (TERMINAL_FAILURE_STATES.has(job?.state)) {
          settle(entry, projectId, myEpoch, {
            state: "failed",
            reason: "job",
            detail: job?.state ?? null,
          });
          return;
        }
        const result = await bridge.getJobResult({ jobId });
        if (!isCurrent(entry, projectId, myEpoch)) {
          cancelEntry(entry);
          return;
        }
        job = result?.job ?? job;
        const artifacts = Array.isArray(result?.artifacts)
          ? result.artifacts
          : [];
        const frame = artifacts.find(
          (view) => view?.artifact?.kind === "preview_frame",
        );
        if (frame) {
          const contentHash = frame.artifact?.content_hash;
          const url =
            typeof mediaUrl === "function" ? mediaUrl(contentHash) : null;
          if (typeof url !== "string" || url === "") {
            settle(entry, projectId, myEpoch, {
              state: "failed",
              reason: "media",
            });
            return;
          }
          settle(entry, projectId, myEpoch, {
            state: "ready",
            reason: null,
            url,
            contentHash,
            artifactId: frame.artifact?.artifact_id ?? null,
            mediaType: frame.artifact?.media_type ?? null,
          });
          return;
        }
        if (TERMINAL_FAILURE_STATES.has(job?.state)) {
          settle(entry, projectId, myEpoch, {
            state: "failed",
            reason: "job",
            detail: job?.state ?? null,
          });
          return;
        }
        if (job?.state === "succeeded") {
          settle(entry, projectId, myEpoch, {
            state: "failed",
            reason: "artifact",
          });
          return;
        }
        if (poll + 1 >= maxPolls || now() - startedAt >= timeoutMs) {
          cancelEntry(entry);
          settle(entry, projectId, myEpoch, {
            state: "timeout",
            reason: "timeout",
          });
          return;
        }
        await sleep(pollIntervalMs);
        if (!isCurrent(entry, projectId, myEpoch)) return;
      }
    } catch (error) {
      if (phase === "job" && jobId !== "") cancelEntry(entry);
      settle(entry, projectId, myEpoch, {
        state: "failed",
        reason: phase === "request" ? "request" : "job",
        detail: typeof error?.code === "string" ? error.code : null,
      });
    }
  }

  function ensure({ projectId, revisionId, frameIndex, fps }) {
    if (
      typeof projectId !== "string" ||
      projectId === "" ||
      typeof revisionId !== "string" ||
      revisionId === ""
    ) {
      return null;
    }
    let key;
    try {
      key = previewFrameCacheKey({ revisionId, frameIndex, fps });
    } catch {
      return null;
    }
    const existing = entries.get(key);
    if (existing) return existing;
    const entry = {
      key,
      revisionId,
      frameIndex,
      fps: { num: Number(fps.num), den: Number(fps.den) },
      state: "loading",
      reason: null,
      url: null,
      contentHash: null,
      artifactId: null,
      mediaType: null,
      planId: null,
      jobId: null,
      detail: null,
      updatedAt: now(),
    };
    entries.set(key, entry);
    prune();
    const myEpoch = epoch;
    void run(entry, projectId, myEpoch);
    return entry;
  }

  function entryFor({ revisionId, frameIndex, fps }) {
    try {
      return (
        entries.get(previewFrameCacheKey({ revisionId, frameIndex, fps })) ??
        null
      );
    } catch {
      return null;
    }
  }

  /** Clears a cached failure/timeout for one frame and requests it again. */
  function retry({ projectId, revisionId, frameIndex, fps }) {
    let key;
    try {
      key = previewFrameCacheKey({ revisionId, frameIndex, fps });
    } catch {
      return null;
    }
    const existing = entries.get(key);
    if (
      existing &&
      (existing.state === "failed" || existing.state === "timeout")
    ) {
      mediaRetryKeys.delete(key);
      entries.delete(key);
    }
    const entry = ensure({ projectId, revisionId, frameIndex, fps });
    if (entry) render();
    return entry;
  }

  /**
   * Called when a ready preview URL fails to load (for example after content
   * GC removed the derived blob while the controller still cached its URL).
   * Re-request the frame once; a second failure becomes a visible media
   * fallback instead of an infinite retry loop.
   */
  function reportMediaError({ projectId, revisionId, frameIndex, fps }) {
    let key;
    try {
      key = previewFrameCacheKey({ revisionId, frameIndex, fps });
    } catch {
      return null;
    }
    const entry = entries.get(key);
    if (!entry || entry.state !== "ready") return null;
    if (mediaRetryKeys.has(key)) {
      Object.assign(entry, {
        state: "failed",
        reason: "media",
        url: null,
        contentHash: null,
        updatedAt: now(),
      });
      render();
      return null;
    }
    mediaRetryKeys.add(key);
    entries.delete(key);
    const next = ensure({ projectId, revisionId, frameIndex, fps });
    render();
    return next;
  }

  function reportMediaLoad({ revisionId, frameIndex, fps }) {
    let key;
    try {
      key = previewFrameCacheKey({ revisionId, frameIndex, fps });
    } catch {
      return false;
    }
    return mediaRetryKeys.delete(key);
  }

  /**
   * Content GC is an external operation (CLI / another window). When the app
   * regains focus, ready URLs may have been removed from the blob store, so
   * drop them and let the normal render path re-request the current frame.
   */
  function invalidateReady() {
    let changed = false;
    for (const [key, entry] of entries) {
      if (entry.state === "ready") {
        entries.delete(key);
        mediaRetryKeys.delete(key);
        changed = true;
      }
    }
    if (changed) render();
    return changed;
  }

  function reset() {
    for (const entry of entries.values()) {
      if (entry.state === "loading") cancelEntry(entry);
    }
    epoch += 1;
    entries.clear();
    mediaRetryKeys.clear();
  }

  return {
    ensure,
    entryFor,
    reportMediaLoad,
    reportMediaError,
    invalidateReady,
    retry,
    reset,
    get size() {
      return entries.size;
    },
  };
}
