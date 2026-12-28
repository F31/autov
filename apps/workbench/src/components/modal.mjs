import { element } from "../dom.mjs";

/**
 * Shared confirmation dialog. Focus trap and Escape precedence live in the
 * workbench keyboard handler; this component owns only the labelled dialog
 * shell, its actions and its focus keys.
 */
export function renderConfirmDialog({
  document,
  markFocusable,
  title,
  message,
  confirmLabel,
  cancelLabel,
  onConfirm,
  onCancel,
}) {
  const backdrop = element(document, "div");
  backdrop.className = "modal-backdrop";
  backdrop.setAttribute("data-modal", "confirm");
  const dialog = element(document, "div");
  dialog.className = "modal";
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  dialog.setAttribute("aria-labelledby", "confirm-dialog-title");
  dialog.setAttribute("aria-describedby", "confirm-dialog-message");
  const titleNode = element(document, "h2", title);
  titleNode.id = "confirm-dialog-title";
  const messageNode = element(document, "p", message);
  messageNode.id = "confirm-dialog-message";
  const actions = element(document, "div");
  actions.className = "modal-actions";
  const cancelButton = element(document, "button", cancelLabel);
  cancelButton.type = "button";
  cancelButton.className = "outline";
  markFocusable(cancelButton, "modal.cancel");
  cancelButton.addEventListener("click", () => onCancel());
  const confirmButton = element(document, "button", confirmLabel);
  confirmButton.type = "button";
  confirmButton.className = "primary modal-confirm-danger";
  markFocusable(confirmButton, "modal.confirm");
  confirmButton.addEventListener("click", () => onConfirm());
  actions.append(cancelButton, confirmButton);
  dialog.append(titleNode, messageNode, actions);
  backdrop.append(dialog);
  backdrop.addEventListener("click", (event) => {
    if (event.target === backdrop) onCancel();
  });
  return backdrop;
}
