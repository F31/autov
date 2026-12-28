import { element } from "../dom.mjs";
import { rawIdShort } from "../presentation.mjs";

const DELIVERY_TONES = {
  accepted: "ok",
  ready_for_review: "warn",
  blocked: "danger",
};
const DELIVERY_STATUSES = Object.freeze([
  "accepted",
  "ready_for_review",
  "blocked",
]);

function formatSavedTime(ms) {
  const value = Number(ms);
  if (!Number.isFinite(value) || value <= 0) return null;
  const date = new Date(value);
  const pad = (part) => String(part).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

function appendSection(menu, document, copy, headingKey) {
  const section = element(document, "div");
  section.className = "menu-section";
  const heading = element(document, "h4", copy(headingKey));
  heading.setAttribute("aria-level", "3");
  heading.className = "menu-section-heading";
  section.append(heading);
  menu.append(section);
  return section;
}

/**
 * Project menu: save state + drafts, named versions (with saved time), delivery
 * summary (localized status badge, muted identifier) and a folded backup JSON
 * area. All state and Host writes are injected by the workbench.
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
  onClose,
}) {
  const menu = element(document, "section");
  menu.className = "menu-panel";
  const head = element(document, "div");
  head.className = "menu-panel-head";
  const menuHeading = element(document, "h3", copy("menu.title"));
  menuHeading.setAttribute("aria-level", "2");
  const closeMenu = element(document, "button", copy("menu.close"));
  closeMenu.type = "button";
  closeMenu.className = "quiet menu-close";
  markFocusable(closeMenu, "project.menu.close");
  closeMenu.addEventListener("click", () => onClose());
  head.append(menuHeading, closeMenu);
  menu.append(head);

  // Save state + unadopted drafts summary
  const statusSection = element(document, "div");
  statusSection.className = "menu-section menu-status";
  const draftCount = Array.isArray(drafts) ? drafts.length : 0;
  const revisionBadge = element(document, "span", revisionText);
  revisionBadge.className = "badge badge-neutral";
  const draftBadge = element(
    document,
    "span",
    copy(draftCount === 0 ? "drafts.none" : "drafts.count", {
      count: draftCount,
    }),
  );
  draftBadge.className = `badge badge-${draftCount === 0 ? "ok" : "warn"}`;
  statusSection.append(revisionBadge, draftBadge);
  menu.append(statusSection);

  // Named versions
  const versionsSection = appendSection(menu, document, copy, "menu.versions");
  const versions = Array.isArray(namedVersions) ? namedVersions : [];
  if (versions.length === 0) {
    const empty = element(document, "p", copy("menu.noVersions"));
    empty.className = "menu-empty";
    versionsSection.append(empty);
  } else {
    const list = element(document, "div");
    list.className = "menu-version-list";
    for (const version of versions) {
      const card = element(document, "div");
      card.className = "menu-version-card";
      const info = element(document, "div");
      info.className = "menu-version-info";
      info.append(element(document, "strong", version.label));
      const metaParts = [];
      const savedAt = formatSavedTime(version.created_at_ms);
      if (savedAt) metaParts.push(copy("menu.versionTime", { time: savedAt }));
      const shortRevision = rawIdShort(version.revision_id);
      if (shortRevision) metaParts.push(shortRevision);
      const meta = element(document, "span", metaParts.join(" · "));
      meta.className = "menu-version-meta";
      info.append(meta);
      const restoreButton = element(
        document,
        "button",
        copy("menu.restoreCopy"),
      );
      restoreButton.type = "button";
      restoreButton.className = "secondary";
      markFocusable(
        restoreButton,
        `project.menu.restore.${version.version_id ?? version.revision_id}`,
      );
      restoreButton.addEventListener("click", () => onRestoreVersion(version));
      card.append(info, restoreButton);
      list.append(card);
    }
    versionsSection.append(list);
  }
  const versionInput = element(document, "input");
  versionInput.type = "text";
  versionInput.className = "version-label-input";
  versionInput.placeholder = copy("menu.versionPlaceholder");
  versionInput.setAttribute("aria-label", copy("menu.versionLabel"));
  versionInput.value = versionLabel;
  versionInput.addEventListener("input", () =>
    onVersionLabelChange(versionInput.value),
  );
  versionsSection.append(versionInput);
  const saveVersion = element(document, "button", copy("menu.saveVersion"));
  saveVersion.className = "primary";
  saveVersion.type = "button";
  markFocusable(saveVersion, "project.menu.saveVersion");
  saveVersion.addEventListener("click", () => onSaveVersion());
  versionsSection.append(saveVersion);
  const versionStateKey =
    versionActionState === "saved"
      ? "menu.versionSaved"
      : versionActionState === "restored"
        ? "menu.versionRestored"
        : versionActionState === "empty"
          ? "menu.versionEmpty"
          : versionActionState === "failed"
            ? "menu.versionFailed"
            : null;
  if (versionStateKey)
    versionsSection.append(statusMessage(document, copy(versionStateKey)));

  // Delivery summary
  const deliveriesSection = appendSection(
    menu,
    document,
    copy,
    "menu.deliveries",
  );
  if (deliveriesState === "loading") {
    deliveriesSection.append(
      statusMessage(document, copy("menu.deliveriesLoading")),
    );
  } else if (deliveriesState === "failed") {
    deliveriesSection.append(
      statusMessage(document, copy("menu.deliveriesUnavailable")),
    );
  } else if (Array.isArray(deliveries)) {
    if (deliveries.length === 0) {
      const empty = element(document, "p", copy("menu.noDeliveries"));
      empty.className = "menu-empty";
      deliveriesSection.append(empty);
    } else {
      for (const report of deliveries) {
        const status = String(report.delivery_status ?? "");
        const row = element(document, "div");
        row.className = "menu-delivery-row";
        const known = DELIVERY_STATUSES.includes(status);
        const badge = element(
          document,
          "span",
          known
            ? copy(`menu.deliveryStatus.${status}`)
            : copy("menu.deliveryStatus.unknown"),
        );
        badge.className = `badge badge-${DELIVERY_TONES[status] ?? "neutral"}`;
        const id = element(document, "span", rawIdShort(report.acceptance_id));
        id.className = "menu-delivery-id";
        row.append(badge, id);
        deliveriesSection.append(row);
      }
    }
  }

  // Project backup
  const backupSection = appendSection(menu, document, copy, "menu.backup");
  const backupHint = element(document, "p", copy("menu.backupHint"));
  backupHint.className = "menu-hint";
  backupSection.append(backupHint);
  const backupButton = element(document, "button", copy("menu.backupCreate"));
  backupButton.type = "button";
  backupButton.className = "secondary";
  markFocusable(backupButton, "project.menu.backupCreate");
  backupButton.addEventListener("click", () => onCreateBackup());
  backupSection.append(backupButton);
  const backupDetails = element(document, "details");
  backupDetails.className = "menu-backup-details";
  backupDetails.append(
    element(document, "summary", copy("menu.backupDetails")),
  );
  const backupInput = element(document, "textarea");
  backupInput.className = "field code-field backup-json";
  backupInput.setAttribute("aria-label", copy("menu.backupLabel"));
  backupInput.value = backupJson;
  backupInput.addEventListener("input", () =>
    onBackupJsonChange(backupInput.value),
  );
  backupDetails.append(backupInput);
  const restoreBackupButton = element(
    document,
    "button",
    copy("menu.backupRestore"),
  );
  restoreBackupButton.type = "button";
  restoreBackupButton.className = "secondary";
  markFocusable(restoreBackupButton, "project.menu.backupRestore");
  restoreBackupButton.addEventListener("click", () => onRestoreBackup());
  backupDetails.append(restoreBackupButton);
  backupSection.append(backupDetails);
  const backupStateKey =
    backupState === "exported"
      ? "menu.backupExported"
      : backupState === "restored"
        ? "menu.backupRestored"
        : backupState === "invalid"
          ? "menu.backupInvalid"
          : backupState === "failed"
            ? "menu.backupFailed"
            : null;
  if (backupStateKey)
    backupSection.append(statusMessage(document, copy(backupStateKey)));

  return menu;
}
