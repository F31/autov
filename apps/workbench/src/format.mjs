/** Pure formatting helpers shared by views; no DOM or Host access. */
export function durationSeconds(duration) {
  const ticks = Number(duration?.ticks ?? 0);
  const numerator = Number(duration?.timebase_num ?? 0);
  const denominator = Number(duration?.timebase_den ?? 0);
  if (!Number.isFinite(ticks) || numerator <= 0 || denominator <= 0) return 0;
  return (ticks * numerator) / denominator;
}

export function transformSummary(transform) {
  return `x ${transform.x ?? 0} · y ${transform.y ?? 0} · scale ${transform.scale_x ?? 1}×${transform.scale_y ?? 1} · rotation ${transform.rotation_deg ?? 0}°`;
}

/** Human-readable fps for forms and summaries; never leaks a rational object. */
export function formatFps(fps) {
  if (fps === null || fps === undefined || fps === "") return "";
  let value;
  if (typeof fps === "number") {
    value = fps;
  } else if (typeof fps === "string") {
    value = Number(fps);
  } else if (typeof fps === "object") {
    const numerator = Number(fps.num);
    const denominator = Number(fps.den);
    if (!Number.isFinite(numerator) || numerator <= 0) return "";
    value = denominator > 0 ? numerator / denominator : numerator;
  } else {
    return "";
  }
  if (!Number.isFinite(value) || value <= 0) return "";
  return String(Number(value.toFixed(3)));
}
