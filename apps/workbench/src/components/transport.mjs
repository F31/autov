import { element } from "../dom.mjs";
import { formatTimecode } from "../presentation.mjs";

/**
 * Compact transport bar for the composition timeline: timecode, canvas spec
 * pill, scene step controls, play/pause and scrub slider. Playback timers and
 * playhead truth stay with the workbench; this component updates its own
 * timecode text while scrubbing and forwards intents. Focus keys and aria
 * labels stay stable for keyboard and screen-reader flows.
 */
export function renderTransport({
  document,
  copy,
  markFocusable,
  totalMs,
  playheadMs,
  canvasSpec,
  isPlaying,
  currentSceneIndex,
  sceneCount,
  onTogglePlayback,
  onPreviousScene,
  onNextScene,
  onScrub,
}) {
  const transport = element(document, "div");
  transport.className = "transport";
  const timecode = element(
    document,
    "span",
    `${formatTimecode(playheadMs)} / ${formatTimecode(totalMs)}`,
  );
  timecode.className = "transport-timecode";
  const spec = element(
    document,
    "span",
    copy("stage.canvasSize", {
      width: canvasSpec?.width ?? "—",
      height: canvasSpec?.height ?? "—",
    }),
  );
  spec.className = "stat-pill transport-spec";
  transport.append(timecode, spec);

  let scrub = null;
  const previousScene = element(document, "button", "◀");
  previousScene.type = "button";
  previousScene.className = "transport-button";
  markFocusable(previousScene, "stage.prevScene");
  previousScene.setAttribute("aria-label", copy("stage.prevScene"));
  previousScene.disabled = currentSceneIndex <= 0;
  previousScene.addEventListener("click", () => {
    if (currentSceneIndex > 0) onPreviousScene();
  });
  const playButton = element(document, "button", isPlaying ? "⏸" : "▶");
  playButton.type = "button";
  playButton.className = "transport-button transport-play";
  markFocusable(playButton, "stage.play");
  playButton.setAttribute(
    "aria-label",
    copy(isPlaying ? "stage.pause" : "stage.play"),
  );
  playButton.disabled = totalMs <= 0;
  playButton.addEventListener("click", () => onTogglePlayback());
  const nextScene = element(document, "button", "▶");
  nextScene.type = "button";
  nextScene.className = "transport-button transport-step";
  markFocusable(nextScene, "stage.nextScene");
  nextScene.setAttribute("aria-label", copy("stage.nextScene"));
  nextScene.disabled =
    currentSceneIndex < 0 || currentSceneIndex >= sceneCount - 1;
  nextScene.addEventListener("click", () => {
    if (currentSceneIndex >= 0 && currentSceneIndex < sceneCount - 1)
      onNextScene();
  });
  transport.append(previousScene, playButton, nextScene);

  if (totalMs > 0) {
    scrub = element(document, "input");
    scrub.type = "range";
    scrub.className = "scrub";
    markFocusable(scrub, "stage.scrub");
    scrub.min = "0";
    scrub.max = String(totalMs / 1000);
    scrub.step = "0.1";
    scrub.value = String(playheadMs / 1000);
    scrub.setAttribute("aria-label", copy("stage.playhead"));
    scrub.addEventListener("input", () => {
      const raw = Number(scrub.value);
      if (!Number.isFinite(raw)) return;
      const next = Math.max(0, Math.min(totalMs, raw * 1000));
      timecode.textContent = `${formatTimecode(next)} / ${formatTimecode(totalMs)}`;
      onScrub(next);
    });
    transport.append(scrub);
  }
  return {
    transport,
    playbackRefs: { totalMs, timecode, scrub, playButton },
  };
}
