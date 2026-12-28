import { element } from "../dom.mjs";

/** Persistent workspace statusbar shown below every page and the workbench. */
export function renderStatusBar({
  document,
  copy,
  workspaceId,
  actorId,
  projectName = null,
  revisionNumber = null,
  locationLabel = "",
}) {
  const footer = element(document, "footer");
  footer.className = "statusbar";
  footer.setAttribute("role", "contentinfo");
  footer.setAttribute("aria-label", copy("statusbar.label"));
  footer.append(
    element(
      document,
      "span",
      copy("statusbar.workspace", {
        workspace: workspaceId ?? "—",
        actor: actorId ?? "—",
      }),
    ),
  );
  const context = [];
  if (projectName) context.push(projectName);
  if (revisionNumber !== null && revisionNumber !== undefined) {
    context.push(copy("editor.revision", { number: revisionNumber }));
  }
  if (locationLabel) context.push(locationLabel);
  footer.append(element(document, "span", context.join(" · ")));
  return footer;
}
