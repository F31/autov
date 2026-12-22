import { element } from "../dom.mjs";
/**
 * Honest assistant boundary drawer. Model integration is not claimed; the
 * manual action returns to the existing text Inspector entry.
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
  onDismiss = () => {}
}) {
  const drawer = element(document, "aside");
  drawer.className = `assistant-drawer${pinned ? " pinned" : ""}`;
  drawer.append(element(document, "h2", copy("assistant.title")));
  if (typeof onTogglePin === "function") {
    const pin = element(document, "button", copy(pinned ? "assistant.unpin" : "assistant.pin"));
    pin.type = "button";
    pin.className = "assistant-pin";
    pin.setAttribute("aria-pressed", String(pinned));
    markFocusable(pin, "assistant.pin");
    pin.addEventListener("click", () => onTogglePin());
    drawer.append(pin);
  }
  if (ai?.configured) {
    drawer.append(element(document, "p", copy("assistant.localReady", { endpoint: ai.baseUrl, model: ai.model })));
    drawer.append(element(document, "p", copy("assistant.localScope")));
  } else {
    drawer.append(element(document, "p", copy("assistant.unavailable")));
  }
  drawer.append(element(document, "p", copy("assistant.selection", {
    selection: copy(selectionLabel.key, { id: selectionLabel.id })
  })));
  if (ai?.configured) {
    const composer = element(document, "textarea");
    composer.className = "field assistant-composer";
    composer.value = instruction;
    composer.placeholder = copy("assistant.composerPlaceholder");
    composer.setAttribute("aria-label", copy("assistant.composerLabel"));
    composer.disabled = ai.state === "generating";
    markFocusable(composer, "assistant.instruction");
    composer.addEventListener("input", () => onInstructionChange(composer.value));
    drawer.append(composer);
    const compose = element(document, "button", copy(ai.state === "generating" ? "assistant.generating" : "assistant.composerGenerate"));
    compose.type = "button";
    compose.disabled = ai.state === "generating";
    compose.addEventListener("click", () => onGenerateCustom());
    drawer.append(compose, element(document, "p", copy("assistant.composerHint")));
    const generate = element(document, "button", copy(ai.state === "generating" ? "assistant.generating" : "assistant.generate"));
    generate.type = "button";
    generate.disabled = ai.state === "generating";
    generate.addEventListener("click", () => onGenerate("rewrite"));
    drawer.append(generate);
    drawer.append(element(document, "p", copy("assistant.quickActionsLabel")));
    for (const action of ["colloquial", "concise", "expand"]) {
      const quick = element(document, "button", copy(`assistant.action.${action}`));
      quick.type = "button";
      quick.disabled = ai.state === "generating";
      quick.addEventListener("click", () => onGenerate(action));
      drawer.append(quick);
    }
    if (ai.state === "generating") drawer.append(element(document, "p", copy("assistant.generating")));
    if (ai.state === "empty") drawer.append(element(document, "p", copy(ai.errorKey ?? "assistant.empty")));
    if ((ai.state === "failed" || ai.state === "stale") && ai.errorKey) {
      drawer.append(element(document, "p", copy(ai.errorKey)));
    }
    if (ai.result && ["ready", "applied"].includes(ai.state)) {
      drawer.append(element(document, "h3", copy("assistant.resultTitle")));
      drawer.append(element(document, "p", ai.result));
      const apply = element(document, "button", copy(ai.state === "applied" ? "assistant.applied" : "assistant.apply"));
      apply.type = "button";
      apply.disabled = ai.state === "applied";
      apply.addEventListener("click", () => onApply());
      const dismiss = element(document, "button", copy("assistant.dismiss"));
      dismiss.type = "button";
      dismiss.addEventListener("click", () => onDismiss());
      drawer.append(apply, dismiss);
    }
  }
  const manual = element(document, "button", copy("assistant.manual"));
  manual.className = "primary";
  manual.type = "button";
  manual.addEventListener("click", () => onManual());
  const closeAssistant = element(document, "button", copy("assistant.close"));
  closeAssistant.type = "button";
  closeAssistant.addEventListener("click", () => onClose());
  drawer.append(manual, closeAssistant);
  return drawer;
}
