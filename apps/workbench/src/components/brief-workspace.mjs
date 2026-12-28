import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";
import { aspectRatioLabel } from "../presentation.mjs";

function fallbackDraft(goal) {
  const fps = goal?.target_fps;
  return {
    title: goal?.title ?? "",
    description: goal?.description ?? "",
    fps: fps ? String(fps.den ? fps.num / fps.den : fps.num) : "",
    width: goal?.target_width != null ? String(goal.target_width) : "",
    height: goal?.target_height != null ? String(goal.target_height) : "",
    targetDuration: goal?.target_duration
      ? String(durationSeconds(goal.target_duration))
      : "",
    audience: goal?.audience ?? "",
    style: goal?.style ?? "",
    narrationEnabled: goal?.narration_enabled ?? null,
    subtitleEnabled: goal?.subtitle_enabled ?? null,
  };
}

/** Save-state badge for the video goal form; announced via role=status. */
function goalStatusBadge(document, copy, saveState, errorKey, hasGoal) {
  let tone = "ok";
  let key = "briefWorkspace.saved";
  if (saveState === "dirty") {
    tone = "warn";
    key = "briefWorkspace.dirty";
  } else if (saveState === "saving") {
    tone = "info";
    key = "briefWorkspace.saving";
  } else if (saveState === "invalid") {
    tone = "danger";
    key = "briefWorkspace.invalid";
  } else if (saveState === "failed") {
    tone = "danger";
    key = errorKey ?? "briefWorkspace.saveFailed";
  } else if (saveState === "saved") {
    tone = "ok";
    key = "briefWorkspace.saved";
  } else if (!hasGoal) {
    tone = "neutral";
    key = "briefWorkspace.notSet";
  }
  const badge = element(document, "span", copy(key));
  badge.className = `badge brief-save-badge badge-${tone}`;
  badge.setAttribute("role", "status");
  badge.setAttribute("aria-live", "polite");
  badge.setAttribute("data-save-state", saveState);
  return badge;
}

/**
 * Editable creative brief reorganized as grouped "video settings" cards backed
 * by the real Host VideoGoalSpec fields: basic info, video format and
 * audio/subtitles. The save action stays the single primary button; the
 * next-step action is secondary.
 */
export function renderBriefWorkspace({
  document,
  copy,
  markFocusable = () => {},
  goal,
  draft = null,
  saveState = "idle",
  errorKey = null,
  onFieldInput = null,
  onSaveGoal = null,
  onOpenStoryboard = null,
}) {
  const workspace = element(document, "section");
  workspace.className = "creative-surface brief-workspace";
  workspace.setAttribute("aria-label", copy("briefWorkspace.title"));
  const head = element(document, "div");
  head.className = "creative-head";
  const headCopy = element(document, "div");
  headCopy.className = "creative-head-copy";
  headCopy.append(
    element(document, "h2", copy("briefWorkspace.title")),
    element(document, "p", copy("briefWorkspace.hint")),
  );
  head.append(headCopy);

  const values = draft ?? fallbackDraft(goal);
  const canEdit = typeof onFieldInput === "function";

  function addCard(titleKey, hintKey, extra = null) {
    const card = element(document, "section");
    card.className = "brief-card";
    const cardHead = element(document, "div");
    cardHead.className = "brief-card-head";
    const titleRow = element(document, "div");
    titleRow.className = "brief-card-title";
    titleRow.append(element(document, "h3", copy(titleKey)));
    if (extra) titleRow.append(extra);
    cardHead.append(titleRow, element(document, "p", copy(hintKey)));
    card.append(cardHead);
    return card;
  }

  function addField(
    container,
    { labelKey, hintKey = null, control, full = false },
  ) {
    const label = element(document, "label");
    label.className = `brief-field${full ? " brief-field-full" : ""}`;
    const caption = element(document, "span");
    caption.className = "brief-field-label";
    caption.textContent = copy(labelKey);
    label.append(caption, control);
    if (hintKey) {
      const hint = element(document, "span");
      hint.className = "brief-field-hint";
      hint.textContent = copy(hintKey);
      label.append(hint);
    }
    container.append(label);
    return label;
  }

  function textControl(field, tag, ariaKey, focusKey, extraClass = "") {
    const control = element(document, tag);
    if (tag === "input") control.type = "text";
    control.className = `field${extraClass ? ` ${extraClass}` : ""}`;
    control.value = values[field] ?? "";
    control.setAttribute("aria-label", copy(ariaKey));
    markFocusable(control, focusKey);
    if (canEdit)
      control.addEventListener("input", () =>
        onFieldInput(field, control.value),
      );
    return control;
  }

  function numberControl(field, ariaKey, focusKey) {
    const control = element(document, "input");
    control.type = "number";
    control.className = "field";
    control.min = "0";
    control.step = "any";
    control.value = values[field] ?? "";
    control.setAttribute("aria-label", copy(ariaKey));
    markFocusable(control, focusKey);
    if (canEdit)
      control.addEventListener("input", () =>
        onFieldInput(field, control.value),
      );
    return control;
  }

  // Card 1: basic info
  const basicCard = addCard(
    "briefWorkspace.groupBasic",
    "briefWorkspace.groupBasicHint",
  );
  const basicFields = element(document, "div");
  basicFields.className = "brief-fields";
  addField(basicFields, {
    labelKey: "briefWorkspace.titleLabel",
    hintKey: "briefWorkspace.titleHint",
    control: textControl(
      "title",
      "input",
      "briefWorkspace.titleLabel",
      "goal.title",
    ),
    full: true,
  });
  addField(basicFields, {
    labelKey: "briefWorkspace.description",
    hintKey: "briefWorkspace.descriptionHint",
    control: textControl(
      "description",
      "textarea",
      "briefWorkspace.description",
      "goal.description",
      "brief-description",
    ),
    full: true,
  });
  addField(basicFields, {
    labelKey: "briefWorkspace.audience",
    hintKey: "briefWorkspace.audienceHint",
    control: textControl(
      "audience",
      "input",
      "briefWorkspace.audience",
      "goal.audience",
    ),
  });
  addField(basicFields, {
    labelKey: "briefWorkspace.style",
    hintKey: "briefWorkspace.styleHint",
    control: textControl(
      "style",
      "input",
      "briefWorkspace.style",
      "goal.style",
    ),
  });
  basicCard.append(basicFields);

  // Card 2: video format
  const aspect = aspectRatioLabel({
    width: Number(values.width),
    height: Number(values.height),
  });
  const aspectPill = aspect
    ? element(
        document,
        "span",
        copy("briefWorkspace.aspectNote", { ratio: aspect }),
      )
    : null;
  if (aspectPill) aspectPill.className = "stat-pill brief-aspect";
  const formatCard = addCard(
    "briefWorkspace.groupFormat",
    "briefWorkspace.groupFormatHint",
    aspectPill,
  );
  const formatFields = element(document, "div");
  formatFields.className = "brief-fields";
  addField(formatFields, {
    labelKey: "briefWorkspace.fps",
    hintKey: "briefWorkspace.fpsHint",
    control: numberControl("fps", "briefWorkspace.fpsLabel", "goal.fps"),
  });
  addField(formatFields, {
    labelKey: "briefWorkspace.targetDuration",
    hintKey: "briefWorkspace.durationHint",
    control: numberControl(
      "targetDuration",
      "briefWorkspace.durationLabel",
      "goal.targetDuration",
    ),
  });
  addField(formatFields, {
    labelKey: "briefWorkspace.width",
    hintKey: "briefWorkspace.widthHint",
    control: numberControl("width", "briefWorkspace.width", "goal.width"),
  });
  addField(formatFields, {
    labelKey: "briefWorkspace.height",
    hintKey: "briefWorkspace.heightHint",
    control: numberControl("height", "briefWorkspace.height", "goal.height"),
  });
  formatCard.append(formatFields);

  // Card 3: audio & subtitles
  const audioCard = addCard(
    "briefWorkspace.groupAudio",
    "briefWorkspace.groupAudioHint",
  );
  const options = element(document, "div");
  options.className = "brief-options";
  for (const [field, key, hintKey] of [
    [
      "narrationEnabled",
      "briefWorkspace.narration",
      "briefWorkspace.narrationHint",
    ],
    [
      "subtitleEnabled",
      "briefWorkspace.subtitle",
      "briefWorkspace.subtitleHint",
    ],
  ]) {
    const label = element(document, "label");
    label.className = "brief-option";
    const checkbox = element(document, "input");
    checkbox.type = "checkbox";
    checkbox.checked = values[field] === true;
    checkbox.setAttribute("aria-label", copy(key));
    markFocusable(checkbox, `goal.${field}`);
    if (canEdit)
      checkbox.addEventListener("change", () =>
        onFieldInput(field, checkbox.checked),
      );
    const text = element(document, "span");
    text.className = "brief-option-copy";
    text.append(
      element(document, "strong", copy(key)),
      element(document, "span", copy(hintKey)),
    );
    label.append(checkbox, text);
    options.append(label);
  }
  audioCard.append(options);

  const scroll = element(document, "div");
  scroll.className = "brief-scroll";
  scroll.append(basicCard, formatCard, audioCard);

  const footer = element(document, "div");
  footer.className = "brief-footer";
  const status = element(document, "div");
  status.className = "brief-footer-status";
  status.append(
    goalStatusBadge(document, copy, saveState, errorKey, Boolean(goal)),
  );
  footer.append(status);
  const actions = element(document, "div");
  actions.className = "brief-footer-actions";
  if (typeof onOpenStoryboard === "function") {
    const openStoryboard = element(
      document,
      "button",
      copy("briefWorkspace.openStoryboard"),
    );
    openStoryboard.type = "button";
    openStoryboard.className = "secondary";
    markFocusable(openStoryboard, "goal.storyboard");
    openStoryboard.addEventListener("click", () => onOpenStoryboard());
    actions.append(openStoryboard);
  }
  if (typeof onSaveGoal === "function") {
    const save = element(
      document,
      "button",
      copy(
        saveState === "saving"
          ? "briefWorkspace.saving"
          : "briefWorkspace.save",
      ),
    );
    save.type = "button";
    save.className = "primary";
    save.disabled = saveState === "saving" || !canEdit;
    markFocusable(save, "goal.save");
    save.addEventListener("click", () => onSaveGoal());
    actions.append(save);
  }
  footer.append(actions);

  workspace.append(head, scroll, footer);
  return workspace;
}
