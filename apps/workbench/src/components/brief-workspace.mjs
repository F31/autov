import { element } from "../dom.mjs";
import { durationSeconds } from "../format.mjs";

function fallbackDraft(goal) {
  const fps = goal?.target_fps;
  return {
    title: goal?.title ?? "",
    description: goal?.description ?? "",
    fps: fps ? String(fps.den ? fps.num / fps.den : fps.num) : "",
    width: goal?.target_width != null ? String(goal.target_width) : "",
    height: goal?.target_height != null ? String(goal.target_height) : "",
    targetDuration: goal?.target_duration ? String(durationSeconds(goal.target_duration)) : "",
    audience: goal?.audience ?? "",
    style: goal?.style ?? "",
    narrationEnabled: goal?.narration_enabled ?? null,
    subtitleEnabled: goal?.subtitle_enabled ?? null
  };
}

/** Editable creative brief backed by the real Host VideoGoalSpec fields. */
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
  onOpenStoryboard = null
}) {
  const workspace = element(document, "section");
  workspace.className = "creative-surface brief-workspace";
  workspace.setAttribute("aria-label", copy("briefWorkspace.title"));
  const head = element(document, "div");
  head.className = "creative-head";
  const headCopy = element(document, "div");
  headCopy.append(
    element(document, "h2", copy("briefWorkspace.title")),
    element(document, "p", copy("briefWorkspace.hint"))
  );
  head.append(headCopy);

  const goalCard = element(document, "div");
  goalCard.className = "creative-form";
  goalCard.append(element(document, "h3", copy("briefWorkspace.goal")));
  const values = draft ?? fallbackDraft(goal);
  const canEdit = typeof onFieldInput === "function";
  const fields = element(document, "div");
  fields.className = "brief-fields";

  function addField(labelKey, control) {
    const label = element(document, "label");
    label.className = "brief-field";
    label.append(element(document, "span", copy(labelKey)), control);
    fields.append(label);
  }

  const title = element(document, "input");
  title.type = "text";
  title.className = "field";
  title.value = values.title ?? "";
  title.setAttribute("aria-label", copy("briefWorkspace.titleLabel"));
  markFocusable(title, "goal.title");
  if (canEdit) title.addEventListener("input", () => onFieldInput("title", title.value));
  addField("briefWorkspace.titleLabel", title);

  const description = element(document, "textarea");
  description.className = "field brief-description";
  description.value = values.description ?? "";
  description.setAttribute("aria-label", copy("briefWorkspace.description"));
  markFocusable(description, "goal.description");
  if (canEdit) description.addEventListener("input", () => onFieldInput("description", description.value));
  addField("briefWorkspace.description", description);

  for (const [field, key, labelKey] of [
    ["fps", "briefWorkspace.fps", "briefWorkspace.fpsLabel"],
    ["width", "briefWorkspace.width", "briefWorkspace.width"],
    ["height", "briefWorkspace.height", "briefWorkspace.height"],
    ["targetDuration", "briefWorkspace.targetDuration", "briefWorkspace.durationLabel"]
  ]) {
    const input = element(document, "input");
    input.type = "number";
    input.className = "field";
    input.min = "0";
    input.step = "any";
    input.value = values[field] ?? "";
    input.setAttribute("aria-label", copy(labelKey));
    markFocusable(input, `goal.${field}`);
    if (canEdit) input.addEventListener("input", () => onFieldInput(field, input.value));
    addField(key, input);
  }

  const audience = element(document, "input");
  audience.type = "text";
  audience.className = "field";
  audience.value = values.audience ?? "";
  audience.setAttribute("aria-label", copy("briefWorkspace.audience"));
  markFocusable(audience, "goal.audience");
  if (canEdit) audience.addEventListener("input", () => onFieldInput("audience", audience.value));
  addField("briefWorkspace.audience", audience);

  const style = element(document, "input");
  style.type = "text";
  style.className = "field";
  style.value = values.style ?? "";
  style.setAttribute("aria-label", copy("briefWorkspace.style"));
  markFocusable(style, "goal.style");
  if (canEdit) style.addEventListener("input", () => onFieldInput("style", style.value));
  addField("briefWorkspace.style", style);

  const toggles = element(document, "div");
  toggles.className = "brief-toggles";
  for (const [field, key] of [
    ["narrationEnabled", "briefWorkspace.narration"],
    ["subtitleEnabled", "briefWorkspace.subtitle"]
  ]) {
    const label = element(document, "label");
    label.className = "brief-toggle";
    const checkbox = element(document, "input");
    checkbox.type = "checkbox";
    checkbox.checked = values[field] === true;
    checkbox.setAttribute("aria-label", copy(key));
    markFocusable(checkbox, `goal.${field}`);
    if (canEdit) checkbox.addEventListener("change", () => onFieldInput(field, checkbox.checked));
    label.append(checkbox, element(document, "span", copy(key)));
    toggles.append(label);
  }
  goalCard.append(fields, toggles);

  if (saveState === "dirty") goalCard.append(element(document, "p", copy("briefWorkspace.dirty")));
  if (saveState === "saving") goalCard.append(element(document, "p", copy("briefWorkspace.saving")));
  if (saveState === "saved") goalCard.append(element(document, "p", copy("briefWorkspace.saved")));
  if (saveState === "invalid") goalCard.append(element(document, "p", copy("briefWorkspace.invalid")));
  if (saveState === "failed") {
    goalCard.append(element(document, "p", copy(errorKey ?? "briefWorkspace.saveFailed")));
  }
  if (typeof onSaveGoal === "function") {
    const save = element(document, "button", copy(saveState === "saving" ? "briefWorkspace.saving" : "briefWorkspace.save"));
    save.type = "button";
    save.className = "primary";
    save.disabled = saveState === "saving" || !canEdit;
    markFocusable(save, "goal.save");
    save.addEventListener("click", () => onSaveGoal());
    goalCard.append(save);
  }

  const next = element(document, "div");
  next.className = "creative-form creative-gap";
  next.append(element(document, "h3", copy("briefWorkspace.nextTitle")));
  if (typeof onOpenStoryboard === "function") {
    const openStoryboard = element(document, "button", copy("briefWorkspace.openStoryboard"));
    openStoryboard.type = "button";
    openStoryboard.className = "primary";
    markFocusable(openStoryboard, "goal.storyboard");
    openStoryboard.addEventListener("click", () => onOpenStoryboard());
    next.append(openStoryboard);
  }
  workspace.append(head, goalCard, next);
  return workspace;
}
