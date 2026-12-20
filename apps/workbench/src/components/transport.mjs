function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/**
 * Transport controls for the real composition timeline. Playback timer and
 * playhead state stay with the workbench; this component only updates its own
 * timecode text while scrubbing and forwards intents.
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
  onScrub
}) {
  const transport = element(document, "div");
  transport.className = "transport";
  const timecode = element(document, "span", copy("stage.timecode", {
    current: (playheadMs / 1000).toFixed(1),
    total: (totalMs / 1000).toFixed(1)
  }));
  transport.append(timecode, element(document, "span", copy("stage.canvasSize", {
    width: canvasSpec.width ?? "—",
    height: canvasSpec.height ?? "—"
  })));
  const playButton = element(document, "button", isPlaying ? "⏸" : "▶");
  playButton.type = "button";
  markFocusable(playButton, "stage.play");
  playButton.setAttribute("aria-label", copy(isPlaying ? "stage.pause" : "stage.play"));
  playButton.disabled = totalMs <= 0;
  playButton.addEventListener("click", () => onTogglePlayback());
  transport.append(playButton);
  let scrub = null;
  const previousScene = element(document, "button", "◀");
  previousScene.type = "button";
  markFocusable(previousScene, "stage.prevScene");
  previousScene.setAttribute("aria-label", copy("stage.prevScene"));
  previousScene.disabled = currentSceneIndex <= 0;
  previousScene.addEventListener("click", () => {
    if (currentSceneIndex > 0) onPreviousScene();
  });
  const nextScene = element(document, "button", "▶");
  nextScene.type = "button";
  markFocusable(nextScene, "stage.nextScene");
  nextScene.setAttribute("aria-label", copy("stage.nextScene"));
  nextScene.disabled = currentSceneIndex < 0 || currentSceneIndex >= sceneCount - 1;
  nextScene.addEventListener("click", () => {
    if (currentSceneIndex >= 0 && currentSceneIndex < sceneCount - 1) onNextScene();
  });
  transport.append(previousScene, nextScene);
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
      timecode.textContent = copy("stage.timecode", {
        current: (next / 1000).toFixed(1),
        total: (totalMs / 1000).toFixed(1)
      });
      onScrub(next);
    });
    transport.append(scrub);
  }
  return {
    transport,
    playbackRefs: { totalMs, timecode, scrub, playButton }
  };
}
