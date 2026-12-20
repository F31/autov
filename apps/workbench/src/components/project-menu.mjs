function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/**
 * Project menu: versions, deliveries summary, backup and close. All state and
 * Host writes are injected by the workbench through callbacks.
 */
export function renderProjectMenu({
  document,
  copy,
  markFocusable,
  statusMessage,
  revisionText,
  drafts,
  namedVersions,
  versionLabel,
  versionActionState,
  deliveriesState,
  deliveries,
  backupState,
  backupJson,
  onRestoreVersion,
  onVersionLabelChange,
  onSaveVersion,
  onCreateBackup,
  onBackupJsonChange,
  onRestoreBackup,
  onClose
}) {
  const menu = element(document, "section");
  menu.className = "menu-panel";
  menu.append(element(document, "h3", copy("menu.title")));
  menu.append(element(document, "p", revisionText));
  menu.append(element(document, "h4", copy("drafts.label")));
  menu.append(element(document, "p", drafts.length === 0
    ? copy("drafts.none")
    : copy("drafts.count", { count: drafts.length })));
  menu.append(element(document, "h4", copy("menu.versions")));
  if (namedVersions.length === 0) {
    menu.append(element(document, "p", copy("menu.noVersions")));
  } else {
    for (const version of namedVersions) {
      const versionRow = element(document, "p");
      versionRow.append(element(document, "span", copy("menu.versionItem", {
        label: version.label,
        revision: version.revision_id
      })));
      const restoreButton = element(document, "button", copy("menu.restoreCopy"));
      restoreButton.type = "button";
      restoreButton.addEventListener("click", () => onRestoreVersion(version));
      versionRow.append(restoreButton);
      menu.append(versionRow);
    }
  }
  const versionInput = element(document, "input");
  versionInput.type = "text";
  versionInput.className = "version-label-input";
  versionInput.placeholder = copy("menu.versionPlaceholder");
  versionInput.setAttribute("aria-label", copy("menu.versionLabel"));
  versionInput.value = versionLabel;
  versionInput.addEventListener("input", () => onVersionLabelChange(versionInput.value));
  menu.append(versionInput);
  const saveVersion = element(document, "button", copy("menu.saveVersion"));
  saveVersion.className = "primary";
  saveVersion.type = "button";
  saveVersion.addEventListener("click", () => onSaveVersion());
  menu.append(saveVersion);
  const versionStateKey = versionActionState === "saved" ? "menu.versionSaved"
    : versionActionState === "restored" ? "menu.versionRestored"
      : versionActionState === "empty" ? "menu.versionEmpty"
        : versionActionState === "failed" ? "menu.versionFailed"
          : null;
  if (versionStateKey) menu.append(statusMessage(document, copy(versionStateKey)));
  menu.append(element(document, "h4", copy("menu.deliveries")));
  if (deliveriesState === "loading") {
    menu.append(statusMessage(document, copy("menu.deliveriesLoading")));
  } else if (deliveriesState === "failed") {
    menu.append(statusMessage(document, copy("menu.deliveriesUnavailable")));
  } else if (Array.isArray(deliveries)) {
    if (deliveries.length === 0) {
      menu.append(element(document, "p", copy("menu.noDeliveries")));
    } else {
      for (const report of deliveries) {
        menu.append(element(document, "p", copy("menu.deliveryItem", {
          id: report.acceptance_id,
          status: copy(`menu.deliveryStatus.${report.delivery_status}`)
        })));
      }
    }
  }
  menu.append(element(document, "h4", copy("menu.backup")));
  menu.append(element(document, "p", copy("menu.backupHint")));
  const backupButton = element(document, "button", copy("menu.backupCreate"));
  backupButton.type = "button";
  backupButton.addEventListener("click", () => onCreateBackup());
  menu.append(backupButton);
  const backupInput = element(document, "textarea");
  backupInput.className = "field code-field backup-json";
  backupInput.setAttribute("aria-label", copy("menu.backupLabel"));
  backupInput.value = backupJson;
  backupInput.addEventListener("input", () => onBackupJsonChange(backupInput.value));
  menu.append(backupInput);
  const restoreBackupButton = element(document, "button", copy("menu.backupRestore"));
  restoreBackupButton.type = "button";
  restoreBackupButton.addEventListener("click", () => onRestoreBackup());
  menu.append(restoreBackupButton);
  const backupStateKey = backupState === "exported" ? "menu.backupExported"
    : backupState === "restored" ? "menu.backupRestored"
      : backupState === "invalid" ? "menu.backupInvalid"
        : backupState === "failed" ? "menu.backupFailed"
          : null;
  if (backupStateKey) menu.append(statusMessage(document, copy(backupStateKey)));
  const closeMenu = element(document, "button", copy("menu.close"));
  closeMenu.type = "button";
  markFocusable(closeMenu, "project.menu.close");
  closeMenu.addEventListener("click", () => onClose());
  menu.append(closeMenu);
  return menu;
}
