import { element } from "../dom.mjs";
import {
  clipDisplayLabel,
  layerDisplayLabel,
  sceneDisplayTitle,
  trackDisplayLabel,
} from "../presentation.mjs";
import { buildPreviewChanges } from "../preview-summary.mjs";

const LIFECYCLE = {
  adopting: { tone: "info", key: "candidates.adopting" },
  adopted: { tone: "ok", key: "candidates.adopted" },
  dismissed: { tone: "neutral", key: "candidates.dismissed" },
  failed: { tone: "danger", key: "candidates.failed" },
};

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

/** Human candidate target: shot title or layer name instead of raw ids. */
function targetText(target, { copy, composition }) {
  const kind = target?.kind;
  if (kind === "project_root") return copy("candidates.targetProject");
  const values = targetValues(target);
  if (kind === "scene") {
    const scenes = Array.isArray(composition?.scenes) ? composition.scenes : [];
    const sceneId = values.scene_id ?? "";
    const index = scenes.findIndex((scene) => scene?.id === sceneId);
    if (index >= 0) return sceneDisplayTitle(scenes[index], index + 1, copy);
    return copy("candidates.targetSceneFallback");
  }
  if (kind === "layer") {
    const scenes = Array.isArray(composition?.scenes) ? composition.scenes : [];
    const sceneIndex = scenes.findIndex(
      (scene) => scene?.id === (values.scene_id ?? ""),
    );
    const scene = sceneIndex >= 0 ? scenes[sceneIndex] : null;
    const layers = Array.isArray(scene?.layers) ? scene.layers : [];
    const layerIndex = layers.findIndex(
      (layer) => layer?.id === (values.layer_id ?? ""),
    );
    const sceneTitle = scene
      ? sceneDisplayTitle(scene, sceneIndex + 1, copy)
      : copy("candidates.targetSceneFallback");
    if (layerIndex >= 0) {
      return copy("candidates.targetSceneLayer", {
        scene: sceneTitle,
        layer: layerDisplayLabel(layers[layerIndex], layerIndex + 1, copy),
      });
    }
    return sceneTitle;
  }
  if (kind === "instance")
    return copy("candidates.targetInstance", { id: values.instance_id ?? "—" });
  if (kind === "script_segment")
    return copy("candidates.targetSegment", { id: values.segment_id ?? "—" });
  return copy("candidates.targetUnknown", { kind: kind ?? "unknown" });
}

/** Human target for one previewed command (scenes, layers, tracks, clips). */
function changeTarget(command, { copy, composition }) {
  const scenes = Array.isArray(composition?.scenes) ? composition.scenes : [];
  if (command?.track_id) {
    const tracks = Array.isArray(composition?.tracks) ? composition.tracks : [];
    const track =
      tracks.find((entry) => entry?.id === command.track_id) ??
      (command.track?.kind ? command.track : null);
    const trackLabel = trackDisplayLabel(track, copy);
    if (command.item_id) {
      const items = Array.isArray(track?.items)
        ? track.items
        : Array.isArray(track?.clips)
          ? track.clips
          : [];
      const itemIndex = items.findIndex((item) => item?.id === command.item_id);
      const item = {
        kind: command.item?.kind ?? command.item_kind,
        label: command.item?.label ?? command.label,
      };
      return copy("candidates.targetTrackClip", {
        track: trackLabel,
        clip: clipDisplayLabel(item, itemIndex >= 0 ? itemIndex + 1 : 1, copy),
      });
    }
    return trackLabel;
  }
  if (command?.scene_id) {
    const sceneIndex = scenes.findIndex(
      (scene) => scene?.id === command.scene_id,
    );
    const scene = sceneIndex >= 0 ? scenes[sceneIndex] : null;
    const sceneTitle = scene
      ? sceneDisplayTitle(scene, sceneIndex + 1, copy)
      : copy("candidates.targetSceneFallback");
    if (command.layer_id) {
      const layers = Array.isArray(scene?.layers) ? scene.layers : [];
      const layerIndex = layers.findIndex(
        (layer) => layer?.id === command.layer_id,
      );
      const layerLabel =
        layerIndex >= 0
          ? layerDisplayLabel(layers[layerIndex], layerIndex + 1, copy)
          : copy("candidates.targetLayerFallback");
      return copy("candidates.targetSceneLayer", {
        scene: sceneTitle,
        layer: layerLabel,
      });
    }
    return sceneTitle;
  }
  if (command?.placement) return copy("candidates.targetPlacement");
  if (command?.layer) return layerDisplayLabel(command.layer, 1, copy);
  if (command?.track) return trackDisplayLabel(command.track, copy);
  if (command?.item) {
    return clipDisplayLabel(
      { kind: command.item.kind, label: command.item.label },
      1,
      copy,
    );
  }
  return copy("candidates.targetObject");
}

function changeLabel(change, copy) {
  const resolved = copy(change.labelKey, { command: change.commandName });
  return resolved === change.labelKey
    ? copy("candidates.command.unknown", { command: change.commandName })
    : resolved;
}

function appendList(parent, document, className, heading, items) {
  if (!Array.isArray(items) || items.length === 0) return;
  const section = element(document, "div");
  section.className = className;
  section.append(element(document, "h4", heading));
  const list = element(document, "ul");
  for (const item of items) list.append(element(document, "li", String(item)));
  section.append(list);
  parent.append(section);
}

function renderChangeRow(document, copy, change, command, context) {
  const row = element(document, "div");
  row.className = "candidate-change";
  row.setAttribute("data-command", change.commandName);
  const label = element(document, "strong", changeLabel(change, copy));
  row.append(label);
  row.append(
    element(
      document,
      "p",
      copy("candidates.changeTarget", {
        target: changeTarget(command, {
          copy,
          composition: context.composition,
        }),
      }),
    ),
  );
  const values = element(document, "div");
  values.className = "candidate-change-values";
  const before = element(document, "span", copy("candidates.before"));
  before.className = "candidate-change-before";
  const arrow = element(document, "span", "→");
  arrow.className = "candidate-change-arrow";
  arrow.setAttribute("aria-hidden", "true");
  const after = element(document, "span", copy("candidates.after"));
  after.className = "candidate-change-after";
  const beforeValue = element(document, "code", change.before);
  const afterValue = element(document, "code", change.after);
  values.append(before, beforeValue, arrow, after, afterValue);
  row.append(values);
  return row;
}

function renderPreviewCard(
  parent,
  { document, copy, preview, previewCommands, composition },
) {
  const card = element(document, "section");
  card.className = "candidate-preview-card";
  card.setAttribute("aria-label", copy("candidates.previewTitle"));
  const cardHead = element(document, "div");
  cardHead.className = "candidate-preview-head";
  const title = element(document, "h3", copy("candidates.previewTitle"));
  title.setAttribute("aria-level", "3");
  const pending = element(document, "span", copy("candidates.unadopted"));
  pending.className = "badge badge-warn candidate-preview-state";
  cardHead.append(title, pending);
  card.append(cardHead);
  if (preview.base_revision_id) {
    card.append(
      Object.assign(element(document, "p", copy("candidates.baseRevision")), {
        className: "candidate-base",
      }),
    );
  }
  for (const target of preview.targets ?? []) {
    card.append(
      Object.assign(
        element(
          document,
          "p",
          copy("candidates.target", {
            target: targetText(target, { copy, composition }),
          }),
        ),
        { className: "candidate-target" },
      ),
    );
  }
  const changes = buildPreviewChanges(previewCommands, composition);
  if (changes.length > 0) {
    const changeSection = element(document, "div");
    changeSection.className = "candidate-change-section";
    changeSection.append(
      element(document, "h4", copy("candidates.changesTitle")),
    );
    changes.forEach((change, index) => {
      changeSection.append(
        renderChangeRow(document, copy, change, previewCommands[index] ?? {}, {
          composition,
        }),
      );
    });
    card.append(changeSection);
  } else {
    card.append(element(document, "p", copy("candidates.noFieldDetails")));
  }
  card.append(
    Object.assign(
      element(
        document,
        "p",
        copy("candidates.impact", {
          objects: preview.changed_objects?.length ?? 0,
          scenes: preview.affected_scene_ids?.length ?? 0,
          warnings: preview.warnings?.length ?? 0,
        }),
      ),
      { className: "candidate-impact" },
    ),
  );
  appendList(
    card,
    document,
    "candidate-warning-list",
    copy("candidates.warningsTitle"),
    preview.warnings,
  );
  appendList(
    card,
    document,
    "candidate-missing-list",
    copy("candidates.missingTitle"),
    preview.missing_requirements,
  );
  card.append(
    Object.assign(element(document, "p", copy("candidates.pendingNote")), {
      className: "candidate-pending-note",
    }),
  );
  parent.append(card);
}

function renderLifecycle(
  parent,
  { document, copy, state, errorKey, errorText },
) {
  const info = LIFECYCLE[state];
  if (!info) return;
  const status = element(document, "div");
  status.className = "candidate-status";
  const badge = element(document, "span", copy(info.key));
  badge.className = `badge badge-${info.tone}`;
  badge.setAttribute("role", "status");
  status.append(badge);
  if (state === "failed") {
    status.append(
      element(document, "p", copy(errorKey ?? "candidates.failed")),
    );
    if (typeof errorText === "string" && errorText !== "") {
      const details = element(document, "details");
      details.className = "checks-tech candidate-error-tech";
      details.append(
        element(document, "summary", copy("candidates.errorDetails")),
      );
      details.append(element(document, "p", errorText));
      status.append(details);
    }
  }
  parent.append(status);
}

/**
 * Change candidate drawer body. Default view: human target, before/after diff
 * per command, impact summary and Adopt / Cancel / Later actions. The raw
 * command JSON editor lives in a collapsed "Advanced" fold at the bottom.
 */
export function appendCandidatePanel(
  parent,
  {
    document,
    copy,
    markFocusable,
    commandsJson,
    preview,
    previewCommands = [],
    composition = null,
    state,
    errorKey = null,
    errorText = null,
    onCommandsChange,
    onPreview,
    onAdopt,
    onCancel,
    onLater = null,
  },
) {
  renderLifecycle(parent, { document, copy, state, errorKey, errorText });

  if (preview) {
    renderPreviewCard(parent, {
      document,
      copy,
      preview,
      previewCommands,
      composition,
    });
    const actions = element(document, "div");
    actions.className = "candidate-preview-actions";
    const adoptButton = element(document, "button", copy("candidates.adopt"));
    adoptButton.className = "primary";
    markFocusable(adoptButton, "candidate.adopt");
    adoptButton.type = "button";
    adoptButton.addEventListener("click", () => onAdopt());
    const cancelButton = element(document, "button", copy("candidates.cancel"));
    cancelButton.className = "secondary";
    markFocusable(cancelButton, "candidate.cancel");
    cancelButton.type = "button";
    cancelButton.addEventListener("click", () => onCancel());
    actions.append(adoptButton, cancelButton);
    if (typeof onLater === "function") {
      const laterButton = element(document, "button", copy("candidates.later"));
      laterButton.type = "button";
      laterButton.className = "quiet";
      markFocusable(laterButton, "candidate.later");
      laterButton.addEventListener("click", () => onLater());
      actions.append(laterButton);
    }
    parent.append(actions);
  } else if (
    !state ||
    state === "idle" ||
    state === "dismissed" ||
    state === "adopted"
  ) {
    const empty = element(document, "div");
    empty.className = "candidate-empty";
    empty.append(element(document, "strong", copy("candidates.emptyTitle")));
    empty.append(element(document, "p", copy("candidates.emptyHint")));
    parent.append(empty);
  }

  const advanced = element(document, "details");
  advanced.className = "candidate-advanced";
  advanced.append(element(document, "summary", copy("candidates.advanced")));
  const candidateInput = element(document, "textarea");
  candidateInput.className = "field code-field";
  markFocusable(candidateInput, "candidate.input");
  candidateInput.setAttribute("aria-label", copy("candidates.commandsLabel"));
  candidateInput.placeholder = copy("candidates.commandsLabel");
  candidateInput.value = commandsJson;
  candidateInput.addEventListener("input", () =>
    onCommandsChange(candidateInput.value),
  );
  advanced.append(candidateInput);
  const previewButton = element(document, "button", copy("candidates.preview"));
  previewButton.className = "secondary";
  previewButton.type = "button";
  markFocusable(previewButton, "candidate.preview");
  previewButton.addEventListener("click", () => onPreview());
  advanced.append(previewButton);
  parent.append(advanced);
}
