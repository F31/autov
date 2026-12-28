const SEVERITY_RANK = Object.freeze({ error: 3, warning: 2, info: 1 });

/**
 * Index only adopted-revision issues whose stable target is this scene or a
 * layer inside it. Draft issues and unrelated targets never become scene badges.
 */
export function sceneIssueSummary(sceneId, checks) {
  let count = 0;
  let worstSeverity = null;
  for (const issue of checks?.issues ?? []) {
    const target = issue?.target;
    if (!target || !["scene", "layer"].includes(target.kind)) continue;
    if (target.target?.scene_id !== sceneId) continue;
    count += 1;
    const severity = issue.severity;
    if (
      !worstSeverity ||
      (SEVERITY_RANK[severity] ?? 0) > (SEVERITY_RANK[worstSeverity] ?? 0)
    ) {
      worstSeverity = severity;
    }
  }
  return { count, worstSeverity };
}
