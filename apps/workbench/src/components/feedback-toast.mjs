import { element } from "../dom.mjs";

/** Transient, dismissible interaction message independent of page content. */
export function renderFeedbackToast({ document, copy, message, onDismiss }) {
  if (!message) return null;
  const toast = element(document, "div");
  toast.className = "feedback-toast";
  toast.setAttribute("role", "status");
  toast.setAttribute("aria-live", "polite");
  toast.setAttribute("aria-atomic", "true");
  toast.append(element(document, "span", copy(message)));
  const dismiss = element(document, "button", "×");
  dismiss.type = "button";
  dismiss.className = "toast-dismiss";
  dismiss.setAttribute("aria-label", copy("feedback.dismiss"));
  dismiss.addEventListener("click", () => onDismiss());
  toast.append(dismiss);
  return toast;
}
