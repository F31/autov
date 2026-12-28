import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";

function textOrNull(value) {
  const text = String(value ?? "").trim();
  return text === "" ? null : text;
}

function fpsOf(goal) {
  const fps = goal?.target_fps;
  if (!fps) return null;
  const value = fps.den ? fps.num / fps.den : fps.num;
  if (!Number.isFinite(value) || value <= 0) return null;
  return String(Number(value.toFixed(3)));
}

function summaryRow(
  document,
  copy,
  labelKey,
  value,
  missingText,
  stacked = false,
) {
  const row = element(document, "p");
  row.className = `brief-summary-row${stacked ? " brief-summary-row-stack" : ""}`;
  row.append(element(document, "span", copy(labelKey)));
  if (value === null || value === undefined || value === "") {
    const missing = element(document, "em", missingText);
    missing.className = "brief-summary-missing";
    row.append(missing);
  } else {
    row.append(element(document, "strong", String(value)));
  }
  return row;
}

/**
 * Read-only video settings summary in the brief inspector. It projects the
 * saved Host goal (not the unsaved draft) into grouped rows and reports how
 * many fields are still unset, so the form on the left stays the single place
 * for editing.
 */
export function renderBriefInspector({ document, copy, goal }) {
  const nodes = [];
  const hint = element(document, "p", copy("briefInspector.hint"));
  hint.className = "inspector-hint";
  if (!goal) {
    const empty = element(document, "div");
    empty.className = "inspector-section brief-summary";
    empty.append(
      element(document, "strong", copy("briefInspector.noGoalTitle")),
      element(document, "p", copy("briefInspector.noGoalHint")),
    );
    nodes.push(empty);
    return nodes;
  }

  const unset = copy("briefInspector.unset");
  const title = textOrNull(goal.title);
  const description = textOrNull(goal.description);
  const fps = fpsOf(goal);
  const width = Number(goal.target_width);
  const height = Number(goal.target_height);
  const canvas = width > 0 && height > 0 ? `${width} × ${height}` : null;
  const duration = goal.target_duration
    ? copy("briefInspector.seconds", {
        seconds: Number(durationSeconds(goal.target_duration).toFixed(1)),
      })
    : null;
  const audience = textOrNull(goal.audience);
  const style = textOrNull(goal.style);
  const flag = (value) =>
    value === true
      ? copy("briefInspector.needed")
      : value === false
        ? copy("briefInspector.notNeeded")
        : null;
  const narration = flag(goal.narration_enabled);
  const subtitle = flag(goal.subtitle_enabled);

  const rows = [
    [
      "briefInspector.groupGoal",
      [
        ["briefWorkspace.titleLabel", title],
        ["briefWorkspace.description", description],
      ],
    ],
    [
      "briefInspector.groupPicture",
      [
        ["briefWorkspace.resolution", canvas],
        [
          "briefWorkspace.fps",
          fps ? copy("briefInspector.fpsValue", { fps }) : null,
        ],
        ["briefInspector.duration", duration],
      ],
    ],
    [
      "briefInspector.groupTone",
      [
        ["briefWorkspace.audience", audience],
        ["briefWorkspace.style", style],
      ],
    ],
    [
      "briefInspector.groupSound",
      [
        ["briefInspector.narration", narration],
        ["briefInspector.subtitle", subtitle],
      ],
    ],
  ];
  const missingCount = rows.reduce(
    (count, [, entries]) =>
      count + entries.filter(([, value]) => value === null).length,
    0,
  );

  const head = element(document, "div");
  head.className = "inspector-summary-head";
  head.append(hint);
  if (missingCount > 0) {
    const badge = element(
      document,
      "span",
      copy("briefInspector.missingBadge", { count: missingCount }),
    );
    badge.className = "badge badge-warn";
    head.append(badge);
  }
  nodes.push(head);

  for (const [groupKey, entries] of rows) {
    const section = element(document, "div");
    section.className = "inspector-section brief-summary";
    const heading = element(document, "h3", copy(groupKey));
    heading.className = "section-label";
    section.append(heading);
    for (const [labelKey, value] of entries) {
      section.append(
        summaryRow(
          document,
          copy,
          labelKey,
          value,
          unset,
          labelKey === "briefWorkspace.description",
        ),
      );
    }
    nodes.push(section);
  }
  return nodes;
}
