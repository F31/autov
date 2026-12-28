import { element } from "../dom.mjs";
import { layerDisplayLabel, sceneDisplayTitle } from "../presentation.mjs";
import { targetIdentity } from "../locate.mjs";

const SEVERITY_ORDER = ["error", "warning", "info"];
const SEVERITY_TONE = { error: "danger", warning: "warn", info: "info" };
const STATUS_TONE = {
  neutral: "neutral",
  ok: "ok",
  warn: "warn",
  danger: "danger",
};
const SUMMARY_ITEMS = [
  { count: "error", tone: "danger", labelKey: "checks.summary.error" },
  { count: "warning", tone: "warn", labelKey: "checks.summary.warning" },
  { count: "info", tone: "info", labelKey: "checks.summary.info" },
  { count: "blocking", tone: "danger", labelKey: "checks.summary.blocking" },
];

function statusFor(checks) {
  if (!checks) {
    return {
      tone: "neutral",
      badgeKey: "checks.badge.notRun",
      detailKey: "checks.notRun",
    };
  }
  if (checks.stale) {
    return {
      tone: "warn",
      badgeKey: "checks.badge.stale",
      detailKey: "checks.stale",
    };
  }
  if (checks.passed) {
    return {
      tone: "ok",
      badgeKey: "checks.badge.passed",
      detailKey: "checks.passed",
    };
  }
  if ((checks.counts?.blocking ?? 0) > 0) {
    return {
      tone: "danger",
      badgeKey: "checks.badge.blocked",
      detailKey: "checks.blocked",
    };
  }
  if (checks.complete === false) {
    return {
      tone: "warn",
      badgeKey: "checks.badge.incomplete",
      detailKey: "checks.incompleteStatus",
    };
  }
  return {
    tone: "warn",
    badgeKey: "checks.badge.issues",
    detailKey: "checks.issuesFound",
  };
}

/** Localized rule name; unknown rule ids return null so the raw id stays visible. */
function localizedRule(ruleId, copy) {
  const id = typeof ruleId === "string" ? ruleId.trim() : "";
  if (id === "") return null;
  const key = `checks.rule.${id}`;
  const resolved = copy(key);
  return resolved === key || resolved === "" ? null : resolved;
}

function issueMessage(issue, copy) {
  const key = typeof issue?.message_key === "string" ? issue.message_key : "";
  if (key !== "") {
    const resolved = copy(key);
    if (resolved !== key) return resolved;
  }
  const message = String(issue?.message ?? "").trim();
  return message !== "" ? message : copy("checks.issueFallback");
}

function targetValues(target) {
  if (
    target &&
    typeof target === "object" &&
    target.target &&
    typeof target.target === "object"
  ) {
    return target.target;
  }
  return target && typeof target === "object" ? target : {};
}

/** Human-readable target (shot title / layer name / asset name); ids stay out of the copy. */
function humanTarget(issue, { copy, composition, assets }) {
  const identity = targetIdentity(issue?.target);
  const values = targetValues(issue?.target);
  const scenes = Array.isArray(composition?.scenes) ? composition.scenes : [];
  if (identity.kind === "project") return copy("checks.targetWhole");
  if (identity.kind === "scene") {
    const sceneId = values.scene_id ?? identity.id;
    const index = scenes.findIndex((scene) => scene?.id === sceneId);
    if (index >= 0) return sceneDisplayTitle(scenes[index], index + 1, copy);
    return copy("checks.target.scene");
  }
  if (identity.kind === "layer") {
    const sceneIndex = scenes.findIndex(
      (scene) => scene?.id === (values.scene_id ?? ""),
    );
    if (sceneIndex >= 0) {
      const scene = scenes[sceneIndex];
      const layers = Array.isArray(scene.layers) ? scene.layers : [];
      const layerIndex = layers.findIndex(
        (layer) => layer?.id === (values.layer_id ?? ""),
      );
      if (layerIndex >= 0) {
        return copy("checks.targetSceneLayer", {
          scene: sceneDisplayTitle(scene, sceneIndex + 1, copy),
          layer: layerDisplayLabel(layers[layerIndex], layerIndex + 1, copy),
        });
      }
      return sceneDisplayTitle(scene, sceneIndex + 1, copy);
    }
    return copy("checks.target.layer");
  }
  if (identity.kind === "asset") {
    const assetId = values.asset_id ?? identity.id;
    const list = Array.isArray(assets) ? assets : [];
    const entry = list.find(
      (item) =>
        item?.asset?.asset_id === assetId ||
        item?.reference?.asset_id === assetId,
    );
    const name = String(entry?.asset?.original_name ?? "").trim();
    return name !== "" ? name : copy("checks.target.asset");
  }
  const key = `checks.target.${identity.kind}`;
  const resolved = copy(key);
  return resolved !== key ? resolved : copy("checks.targetUnknown");
}

function renderIssueCard(entry, ctx) {
  const {
    document,
    copy,
    markFocusable,
    onLocate,
    onRevalidate,
    composition,
    assets,
  } = ctx;
  const issue = entry.issue ?? {};
  const severity = SEVERITY_ORDER.includes(issue.severity)
    ? issue.severity
    : "info";
  const card = element(document, "article");
  card.className = "issue-card";
  card.setAttribute("data-severity", severity);
  card.setAttribute("data-rule", String(issue.rule_id ?? ""));

  const head = element(document, "div");
  head.className = "issue-card-head";
  const localized = localizedRule(issue.rule_id, copy);
  const rawRule = String(issue.rule_id ?? "").trim();
  const title = element(
    document,
    "strong",
    localized ?? (rawRule !== "" ? rawRule : copy("checks.issueFallback")),
  );
  title.className = "issue-rule";
  head.append(title);
  if (localized && rawRule !== "") {
    const ruleId = element(document, "span", rawRule);
    ruleId.className = "issue-rule-id";
    head.append(ruleId);
  }
  if (entry.draft) {
    const draft = element(document, "span", copy("checks.draftTag"));
    draft.className = "badge badge-info issue-draft-tag";
    head.append(draft);
  }
  card.append(head);

  const target = element(
    document,
    "p",
    copy("checks.targetLabel", {
      target: humanTarget(issue, { copy, composition, assets }),
    }),
  );
  target.className = "issue-target";
  card.append(target);

  card.append(
    Object.assign(element(document, "p", issueMessage(issue, copy)), {
      className: "issue-message",
    }),
  );
  if (issue.suggestion) {
    card.append(
      Object.assign(
        element(
          document,
          "p",
          copy("checks.suggestion", { text: issue.suggestion }),
        ),
        { className: "issue-suggestion" },
      ),
    );
  }

  const evidenceRefs = Array.isArray(issue.evidence_refs)
    ? issue.evidence_refs
    : [];
  const flags = element(document, "div");
  flags.className = "issue-tags";
  if (issue.missing_evidence) {
    const missing = element(document, "span", copy("checks.missingEvidence"));
    missing.className = "badge badge-warn";
    flags.append(missing);
  }
  if (evidenceRefs.length > 0) {
    const evidence = element(
      document,
      "span",
      copy("checks.evidenceCount", { count: evidenceRefs.length }),
    );
    evidence.className = "badge badge-neutral";
    flags.append(evidence);
  }
  if ((flags.children?.length ?? 0) > 0) card.append(flags);

  const actions = element(document, "div");
  actions.className = "issue-actions";
  const locateButton = element(document, "button", copy("checks.locate"));
  locateButton.className = "secondary";
  locateButton.type = "button";
  markFocusable(locateButton, `check.locate.${issue.issue_id}`);
  locateButton.addEventListener("click", () => onLocate(issue));
  const recheckButton = element(document, "button", copy("checks.recheck"));
  recheckButton.className = "secondary";
  recheckButton.type = "button";
  markFocusable(recheckButton, `check.recheck.${issue.issue_id}`);
  recheckButton.addEventListener("click", () => onRevalidate(issue));
  actions.append(locateButton, recheckButton);
  card.append(actions);

  if (evidenceRefs.length > 0) {
    const details = element(document, "details");
    details.className = "checks-tech issue-tech";
    details.append(element(document, "summary", copy("checks.techDetails")));
    details.append(
      element(
        document,
        "p",
        copy("checks.evidenceList", {
          refs: evidenceRefs
            .slice(0, 3)
            .map((ref) => String(ref).slice(0, 12))
            .join(", "),
        }),
      ),
    );
    card.append(details);
  }
  return card;
}

/**
 * Video checks drawer body. Header: status badge + refresh button; summary
 * counts as badges; issues grouped by severity into cards with localized rule
 * names and human-readable targets; snapshot meta, coverage and evidence refs
 * fold into technical details. Empty, stale and blocking states stay truthful.
 */
export function appendChecksInspector(
  parent,
  {
    document,
    copy,
    markFocusable,
    statusMessage,
    checks,
    checkDetail,
    composition = null,
    assets = [],
    onRefresh,
    onLocate,
    onRevalidate,
  },
) {
  const status = statusFor(checks);
  const toolbar = element(document, "div");
  toolbar.className = "checks-toolbar";
  const statusBadge = element(document, "span", copy(status.badgeKey));
  statusBadge.className = `badge badge-${STATUS_TONE[status.tone]}`;
  statusBadge.setAttribute("role", "status");
  const refreshButton = element(document, "button", copy("checks.refresh"));
  refreshButton.className = "primary";
  refreshButton.type = "button";
  markFocusable(refreshButton, "checks.refresh");
  refreshButton.addEventListener("click", () => onRefresh());
  toolbar.append(statusBadge, refreshButton);
  parent.append(toolbar);
  parent.append(statusMessage(document, copy(status.detailKey)));

  if (checks && !checks.stale) {
    const summary = element(document, "div");
    summary.className = "checks-summary";
    for (const item of SUMMARY_ITEMS) {
      const badge = element(
        document,
        "span",
        copy(item.labelKey, { count: checks.counts?.[item.count] ?? 0 }),
      );
      badge.className = `badge badge-${item.tone} checks-count`;
      badge.setAttribute("data-count", item.count);
      summary.append(badge);
    }
    parent.append(summary);
    if ((checks.draft_counts?.total ?? 0) > 0) {
      const draftNote = element(
        document,
        "p",
        copy("checks.draftCount", { count: checks.draft_counts.total }),
      );
      draftNote.className = "checks-draft-note";
      parent.append(draftNote);
    }
  }

  const issueEntries = checks
    ? [
        ...(checks.issues ?? []).map((issue) => ({ issue, draft: false })),
        ...(checks.draft_issues ?? []).map((issue) => ({ issue, draft: true })),
      ]
    : [];
  if (checks && !checks.stale && issueEntries.length === 0) {
    const empty = element(document, "div");
    empty.className = "checks-empty";
    empty.append(element(document, "strong", copy("checks.emptyTitle")));
    const hintKey =
      checks.complete === false
        ? "checks.emptyHintIncomplete"
        : "checks.emptyHint";
    empty.append(element(document, "p", copy(hintKey)));
    parent.append(empty);
  }
  if (issueEntries.length > 0) {
    const grouped = new Map(SEVERITY_ORDER.map((severity) => [severity, []]));
    for (const entry of issueEntries) {
      const severity = SEVERITY_ORDER.includes(entry.issue?.severity)
        ? entry.issue.severity
        : "info";
      grouped.get(severity).push(entry);
    }
    for (const severity of SEVERITY_ORDER) {
      const group = grouped.get(severity);
      if (group.length === 0) continue;
      const section = element(document, "section");
      section.className = "checks-group";
      section.setAttribute("data-severity", severity);
      const head = element(document, "div");
      head.className = "checks-group-head";
      const severityBadge = element(
        document,
        "span",
        copy(`checks.severity.${severity}`),
      );
      severityBadge.className = `badge badge-${SEVERITY_TONE[severity]}`;
      const count = element(
        document,
        "span",
        copy("checks.groupCount", { count: group.length }),
      );
      count.className = "checks-group-count";
      head.append(severityBadge, count);
      section.append(head);
      for (const entry of group) {
        section.append(
          renderIssueCard(entry, {
            document,
            copy,
            markFocusable,
            onLocate,
            onRevalidate,
            composition,
            assets,
          }),
        );
      }
      parent.append(section);
    }
  }

  if (checks) {
    const tech = element(document, "details");
    tech.className = "checks-tech checks-snapshot-tech";
    tech.append(element(document, "summary", copy("checks.techDetails")));
    tech.append(
      element(
        document,
        "p",
        copy("checks.meta", {
          version: checks.rule_set_version ?? "—",
          digest: String(checks.input_digest ?? "").slice(0, 12) || "—",
          complete: copy(
            checks.complete ? "checks.complete" : "checks.incomplete",
          ),
        }),
      ),
    );
    const scopes = checks.scopes ?? [];
    if (scopes.length > 0) {
      const coverageTitle = element(
        document,
        "h3",
        copy("checks.coverageLabel"),
      );
      coverageTitle.className = "section-label";
      tech.append(coverageTitle);
      for (const scope of scopes) {
        tech.append(
          element(
            document,
            "p",
            copy("checks.coverageItem", {
              scope: copy(`checks.scope.${scope.scope}`),
              coverage: copy(`checks.coverage.${scope.coverage}`),
              count: scope.issue_count ?? 0,
            }),
          ),
        );
      }
    }
    if (checks.stale && checks.stale_reason) {
      tech.append(
        statusMessage(
          document,
          copy("checks.staleReason", { reason: checks.stale_reason }),
        ),
      );
    }
    parent.append(tech);
  }

  if (checkDetail) {
    parent.append(
      statusMessage(
        document,
        copy("checks.detail", {
          disposition: copy(`checks.disposition.${checkDetail.disposition}`),
        }),
      ),
    );
  }
}
