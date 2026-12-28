import { element } from "../dom.mjs";

/** Compact page-level counters. All values are injected from Host-backed rows. */
export function renderPageSummary(document, copy, entries) {
  const summary = element(document, "div");
  summary.className = "page-summary";
  for (const { key, count } of entries) {
    const stat = element(document, "div");
    stat.className = "page-summary-stat";
    stat.append(
      element(document, "strong", String(count)),
      element(document, "span", copy(key)),
    );
    summary.append(stat);
  }
  return summary;
}
