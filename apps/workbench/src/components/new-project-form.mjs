function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/**
 * New project form. State and Host creation belong to the workbench; this
 * component only renders controlled values and forwards user intents.
 */
export function renderNewProjectForm({
  document,
  copy,
  markFocusable,
  statusMessage,
  name,
  state,
  onNameChange,
  onCreate
}) {
  const section = element(document, "div");
  section.className = "new-project-panel";
  section.append(element(document, "h2", copy("projects.new")));
  const input = element(document, "input");
  input.type = "text";
  input.className = "project-search";
  input.placeholder = copy("projects.newPlaceholder");
  input.setAttribute("aria-label", copy("projects.newLabel"));
  markFocusable(input, "projects.newName");
  input.value = name;
  input.addEventListener("input", () => onNameChange(input.value));
  const create = element(document, "button", copy("projects.create"));
  create.className = "primary";
  create.type = "button";
  create.disabled = state === "creating";
  create.addEventListener("click", () => onCreate());
  section.append(input, create);
  for (const key of ["creating", "created", "failed", "empty"]) {
    if (state !== key) continue;
    const messageKey = key === "empty" ? "projects.nameRequired"
      : key === "creating" ? "projects.creating"
        : key === "created" ? "projects.created"
          : "projects.createFailed";
    section.append(statusMessage(document, copy(messageKey)));
  }
  return section;
}
