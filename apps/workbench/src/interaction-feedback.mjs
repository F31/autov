/**
 * Shared transient interaction message (localized i18n key) shown in the
 * workbench center area. No Host access or persistence.
 */
export function createInteractionFeedback({ render }) {
  let message = null;
  return {
    get message() {
      return message;
    },
    set(next) {
      message = next;
      render();
    },
    clear() {
      message = null;
    },
    reset() {
      message = null;
    },
  };
}
