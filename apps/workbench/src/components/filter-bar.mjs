/**
 * Reusable filter bar. The component owns only DOM creation; callers own
 * filter state and pass pressed/onSelect for each option.
 */
export function createFilterBar(document, { label, options }) {
  const bar = document.createElement("div");
  bar.className = "project-filters";
  bar.setAttribute("role", "group");
  bar.setAttribute("aria-label", label);
  for (const option of options) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = option.label;
    button.setAttribute("aria-pressed", String(Boolean(option.pressed)));
    button.addEventListener("click", () => option.onSelect());
    bar.append(button);
  }
  return bar;
}
