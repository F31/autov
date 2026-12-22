/**
 * Playback state machine for the local transport preview. The controller owns
 * timer/isPlaying refs only; playhead truth and rendering are injected from
 * the workbench. No Host calls or project facts live here.
 */
export function createPlaybackController({
  getPlayheadMs,
  setPlayheadMs,
  copy,
  render,
  setIntervalImpl = globalThis.setInterval,
  clearIntervalImpl = globalThis.clearInterval,
  intervalMs = 250
}) {
  let timer = null;
  let refs = null;
  let playing = false;

  function stop() {
    if (timer !== null) {
      clearIntervalImpl(timer);
      timer = null;
    }
    if (!playing) return;
    playing = false;
    render();
  }

  function toggle() {
    if (playing) {
      stop();
      return;
    }
    if (!refs || refs.totalMs <= 0) return;
    if (getPlayheadMs() >= refs.totalMs) setPlayheadMs(0);
    playing = true;
    render();
    if (timer !== null) clearIntervalImpl(timer);
    timer = setIntervalImpl(() => {
      const current = refs;
      if (!playing || !current || current.totalMs <= 0) {
        stop();
        return;
      }
      const next = Math.min(current.totalMs, getPlayheadMs() + 250);
      setPlayheadMs(next);
      if (current.timecode) {
        current.timecode.textContent = copy("stage.timecode", {
          current: (next / 1000).toFixed(1),
          total: (current.totalMs / 1000).toFixed(1)
        });
      }
      if (current.scrub) current.scrub.value = String(next / 1000);
      const playheadSpanMs = current.playheadSpanMs > 0 ? current.playheadSpanMs : current.totalMs;
      if (Array.isArray(current.playheads) && playheadSpanMs > 0) {
        const left = `${(Math.min(1, next / playheadSpanMs) * 100).toFixed(3)}%`;
        for (const playhead of current.playheads) {
          if (playhead && typeof playhead.setAttribute === "function") {
            playhead.setAttribute("style", `left:${left};width:2px`);
          }
        }
      }
      if (next >= current.totalMs) stop();
    }, intervalMs);
  }

  function reset() {
    if (timer !== null) {
      clearIntervalImpl(timer);
      timer = null;
    }
    playing = false;
    refs = null;
  }

  function destroy() {
    if (timer !== null) {
      clearIntervalImpl(timer);
      timer = null;
    }
    playing = false;
  }

  return {
    get isPlaying() {
      return playing;
    },
    setRefs(nextRefs) {
      refs = nextRefs;
    },
    toggle,
    stop,
    reset,
    destroy
  };
}
