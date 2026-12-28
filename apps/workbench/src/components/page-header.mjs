import { element } from "../dom.mjs";

/**
 * Shared secondary-page header: page title, optional subtitle, optional
 * current-project context line and an optional action group. Action nodes are
 * built by the page so callbacks and focus keys stay with the caller.
 */
export function renderPageHeader({
  document,
  copy,
  titleKey,
  subtitleKey = null,
  project = null,
  actions = [],
}) {
  const header = element(document, "header");
  header.className = "page-head";
  const text = element(document, "div");
  text.className = "page-head-text";
  text.append(element(document, "h1", copy(titleKey)));
  if (subtitleKey) text.append(element(document, "p", copy(subtitleKey)));
  if (project)
    text.append(
      element(
        document,
        "p",
        copy("projects.currentName", { name: project.name }),
      ),
    );
  header.append(text);
  if (actions.length > 0) {
    const group = element(document, "div");
    group.className = "page-head-actions";
    group.append(...actions);
    header.append(group);
  }
  return header;
}
