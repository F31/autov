import { element } from "../dom.mjs";
/**
 * Shared shell: brand header (environment badge, preference group and language
 * selector) + rail navigation. Locale and active page are injected; navigation
 * stays a workbench callback. The footer preferences stay grouped on the right,
 * and the rail settings entry anchors to the bottom through CSS.
 */
export function renderAppShell({
  document,
  copy,
  markFocusable,
  supportedLocales,
  locale,
  activePage,
  theme = "dark",
  expert = false,
  onToggleTheme = () => {},
  onToggleExpert = () => {},
  onLocaleChange,
  onNavigate,
}) {
  const header = element(document, "header");
  header.className = "brand";
  const mark = element(document, "span", "映");
  mark.className = "mark";
  mark.setAttribute("aria-hidden", "true");
  const brandCopy = element(document, "div");
  brandCopy.className = "brand-copy";
  brandCopy.append(
    element(document, "h1", copy("brand.name")),
    element(document, "p", copy("brand.product")),
  );
  const controls = element(document, "div");
  controls.className = "header-controls";
  const badge = element(document, "span", copy("app.badge"));
  badge.className = "status-badge badge badge-ok";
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
  const prefs = element(document, "div");
  prefs.className = "header-prefs";
  const themeButton = element(
    document,
    "button",
    copy(theme === "light" ? "theme.light" : "theme.dark"),
  );
  themeButton.type = "button";
  themeButton.className = "header-toggle theme-toggle";
  themeButton.setAttribute("aria-label", copy("theme.toggle"));
  themeButton.title = copy("theme.toggle");
  markFocusable(themeButton, "theme.toggle");
  themeButton.addEventListener("click", () => onToggleTheme());
  const expertButton = element(
    document,
    "button",
    copy(expert ? "mode.expert" : "mode.ordinary"),
  );
  expertButton.type = "button";
  expertButton.className = "header-toggle expert-toggle";
  expertButton.setAttribute("aria-label", copy("expert.toggle"));
  expertButton.setAttribute("aria-pressed", String(expert));
  expertButton.title = copy("expert.toggle");
  markFocusable(expertButton, "expert.toggle");
  expertButton.addEventListener("click", () => onToggleExpert());
  prefs.append(themeButton, expertButton);
  controls.append(badge, prefs, language);
  header.append(mark, brandCopy, controls);

  const rail = element(document, "nav");
  rail.className = "rail";
  rail.setAttribute("aria-label", copy("rail.label"));
  for (const key of [
    "home",
    "projects",
    "workbench",
    "materials",
    "jobs",
    "delivery",
    "settings",
  ]) {
    const railButton = element(document, "button", copy(`rail.${key}`));
    railButton.className = `rail-item rail-item-${key}`;
    railButton.setAttribute("data-icon", key);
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
