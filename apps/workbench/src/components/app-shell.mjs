function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/**
 * Shared shell: brand header (language selector) + rail navigation. Locale and
 * active page are injected; navigation stays a workbench callback.
 */
export function renderAppShell({
  document,
  copy,
  markFocusable,
  supportedLocales,
  locale,
  activePage,
  onLocaleChange,
  onNavigate
}) {
  const header = element(document, "header");
  header.className = "brand";
  const mark = element(document, "span", "映");
  mark.className = "mark";
  const brandCopy = element(document, "div");
  brandCopy.className = "brand-copy";
  brandCopy.append(element(document, "h1", copy("brand.name")), element(document, "p", copy("brand.product")));
  const badge = element(document, "span", copy("app.badge"));
  badge.className = "status-badge";
  const language = element(document, "select");
  language.className = "locale-select";
  markFocusable(language, "locale");
  language.setAttribute("aria-label", copy("language.label"));
  for (const supported of supportedLocales) {
    const option = element(document, "option", supported);
    option.value = supported;
    option.selected = supported === locale;
    language.append(option);
  }
  language.addEventListener("change", () => onLocaleChange(language.value));
  header.append(mark, brandCopy, badge, language);

  const rail = element(document, "nav");
  rail.className = "rail";
  rail.setAttribute("aria-label", copy("rail.label"));
  for (const key of ["home", "projects", "workbench", "materials", "jobs", "delivery", "settings"]) {
    const railButton = element(document, "button", copy(`rail.${key}`));
    railButton.className = "rail-item";
    railButton.type = "button";
    if (key === activePage) {
      railButton.setAttribute("aria-current", "page");
    } else {
      railButton.addEventListener("click", () => onNavigate(key));
    }
    rail.append(railButton);
  }
  return { header, rail };
}
