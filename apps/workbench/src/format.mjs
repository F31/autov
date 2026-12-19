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

export function shortHash(value) {
  return String(value ?? "").slice(0, 12);
}
