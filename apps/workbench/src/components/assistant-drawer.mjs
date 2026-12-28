import { element } from "../dom.mjs";

const QUICK_ACTIONS = ["rewrite", "concise", "expand", "colloquial"];

function selectionText(selectionLabel, copy) {
  if (typeof selectionLabel === "string") return selectionLabel;
  if (selectionLabel && typeof selectionLabel === "object") {
    return copy(selectionLabel.key, { id: selectionLabel.id });
  }
  return "";
}

/**
 * Honest assistant boundary drawer. Header carries the title, model badge,
 * pin and close controls; the body lists messages (scope, errors, suggestion),
 * then quick chips + composer when a local model is configured. Without a
 * model it states the boundary and offers the manual preview path.
 */
export function renderAssistantDrawer({
  document,
  copy,
  markFocusable = () => {},
  selectionLabel,
  onManual,
  onClose,
  pinned = false,
  onTogglePin = null,
  ai = null,
  instruction = "",
  onInstructionChange = () => {},
  onGenerateCustom = () => {},
  onGenerate = () => {},
  onApply = () => {},
  onDismiss = () => {},
}) {
  const configured = Boolean(ai?.configured);
  const generating = ai?.state === "generating";
  const drawer = element(document, "aside");
  drawer.className = `assistant-drawer${pinned ? " pinned" : ""}`;
  drawer.setAttribute("role", "complementary");
  drawer.setAttribute("aria-label", copy("assistant.title"));

  const head = element(document, "div");
  head.className = "assistant-head";
  const titleWrap = element(document, "div");
  titleWrap.className = "assistant-head-title";
  titleWrap.append(element(document, "h2", copy("assistant.title")));
  const modelBadge = element(
    document,
    "span",
    copy(configured ? "assistant.modelReady" : "assistant.modelOff"),
  );
  modelBadge.className = `badge badge-${configured ? "ok" : "neutral"}`;
  titleWrap.append(modelBadge);
  head.append(titleWrap);
  const headActions = element(document, "div");
  headActions.className = "assistant-head-actions";
  if (typeof onTogglePin === "function") {
    const pin = element(
      document,
      "button",
      copy(pinned ? "assistant.unpin" : "assistant.pin"),
    );
    pin.type = "button";
    pin.className = "quiet assistant-pin";
    pin.setAttribute("aria-pressed", String(pinned));
    markFocusable(pin, "assistant.pin");
    pin.addEventListener("click", () => onTogglePin());
    headActions.append(pin);
  }
  const closeButton = element(document, "button", copy("assistant.close"));
  closeButton.type = "button";
  closeButton.className = "quiet assistant-close";
  markFocusable(closeButton, "assistant.close");
  closeButton.addEventListener("click", () => onClose());
  headActions.append(closeButton);
  head.append(headActions);
  drawer.append(head);

  const body = element(document, "div");
  body.className = "assistant-body";

  const context = element(
    document,
    "p",
    copy("assistant.selection", {
      selection: selectionText(selectionLabel, copy),
    }),
  );
  context.className = "assistant-context";
  body.append(context);

  const messages = element(document, "div");
  messages.className = "assistant-messages";
  messages.setAttribute("role", "log");
  messages.setAttribute("aria-live", "polite");
  if (!configured) {
    const notice = element(document, "div");
    notice.className = "assistant-message assistant-message-info";
    notice.append(
      element(document, "strong", copy("assistant.unavailableTitle")),
    );
    notice.append(element(document, "p", copy("assistant.unavailable")));
    messages.append(notice);
  } else {
    const scope = element(document, "div");
    scope.className = "assistant-message assistant-message-system";
    scope.append(element(document, "p", copy("assistant.scopeNote")));
    scope.append(
      element(
        document,
        "p",
        copy("assistant.localReady", {
          endpoint: ai.baseUrl,
          model: ai.model,
        }),
      ),
    );
    messages.append(scope);
    if (generating) {
      const waiting = element(document, "div");
      waiting.className = "assistant-message assistant-message-info";
      waiting.append(element(document, "p", copy("assistant.generating")));
      messages.append(waiting);
    }
    if (ai.state === "empty") {
      const empty = element(document, "div");
      empty.className = "assistant-message assistant-message-warn";
      empty.append(
        element(document, "p", copy(ai.errorKey ?? "assistant.empty")),
      );
      messages.append(empty);
    }
    if ((ai.state === "failed" || ai.state === "stale") && ai.errorKey) {
      const failure = element(document, "div");
      failure.className = "assistant-message assistant-message-error";
      failure.append(element(document, "p", copy(ai.errorKey)));
      messages.append(failure);
    }
    if (ai.result && ["ready", "applied"].includes(ai.state)) {
      const suggestion = element(document, "div");
      suggestion.className = "assistant-message assistant-message-suggestion";
      suggestion.append(element(document, "h3", copy("assistant.resultTitle")));
      suggestion.append(element(document, "p", ai.result));
      const actions = element(document, "div");
      actions.className = "assistant-result-actions";
      const apply = element(
        document,
        "button",
        copy(ai.state === "applied" ? "assistant.applied" : "assistant.apply"),
      );
      apply.type = "button";
      apply.className = ai.state === "applied" ? "secondary" : "primary";
      apply.disabled = ai.state === "applied";
      markFocusable(apply, "assistant.apply");
      apply.addEventListener("click", () => onApply());
      const dismiss = element(document, "button", copy("assistant.dismiss"));
      dismiss.type = "button";
      dismiss.className = "secondary";
      markFocusable(dismiss, "assistant.dismiss");
      dismiss.addEventListener("click", () => onDismiss());
      actions.append(apply, dismiss);
      suggestion.append(actions);
      messages.append(suggestion);
    }
  }
  body.append(messages);

  const hasResult =
    Boolean(ai?.result) && ["ready", "applied"].includes(ai.state);
  if (configured) {
    const chips = element(document, "div");
    chips.className = "assistant-chips";
    const chipsLabel = element(
      document,
      "span",
      copy("assistant.quickActionsLabel"),
    );
    chipsLabel.className = "section-label assistant-chips-label";
    chips.append(chipsLabel);
    for (const action of QUICK_ACTIONS) {
      const chip = element(
        document,
        "button",
        copy(`assistant.action.${action}`),
      );
      chip.type = "button";
      chip.className = "assistant-chip";
      chip.disabled = generating;
      markFocusable(chip, `assistant.action.${action}`);
      chip.addEventListener("click", () => onGenerate(action));
      chips.append(chip);
    }
    body.append(chips);

    const composer = element(document, "textarea");
    composer.className = "field assistant-composer";
    composer.value = instruction;
    composer.placeholder = copy("assistant.composerPlaceholder");
    composer.setAttribute("aria-label", copy("assistant.composerLabel"));
    composer.disabled = generating;
    markFocusable(composer, "assistant.instruction");
    composer.addEventListener("input", () =>
      onInstructionChange(composer.value),
    );
    body.append(composer);
    const composerActions = element(document, "div");
    composerActions.className = "assistant-composer-actions";
    const compose = element(
      document,
      "button",
      copy(generating ? "assistant.generating" : "assistant.composerGenerate"),
    );
    compose.type = "button";
    compose.className = hasResult ? "secondary" : "primary";
    compose.disabled = generating;
    markFocusable(compose, "assistant.compose");
    compose.addEventListener("click", () => onGenerateCustom());
    composerActions.append(compose);
    body.append(composerActions);
    const hint = element(document, "p", copy("assistant.composerHint"));
    hint.className = "assistant-hint";
    body.append(hint);
  }

  const manual = element(document, "button", copy("assistant.manual"));
  manual.className = configured
    ? "secondary assistant-manual"
    : "primary assistant-manual";
  manual.type = "button";
  markFocusable(manual, "assistant.manual");
  manual.addEventListener("click", () => onManual());
  body.append(manual);
  drawer.append(body);
  return drawer;
}
