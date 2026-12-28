/**
 * Default-disabled local OpenAI-compatible provider contract.
 * Only explicit loopback HTTP endpoints are accepted. No built-in destination,
 * model download, credential or automatic call exists in this module.
 */
export function normalizeLocalBaseUrl(input) {
  if (typeof input !== "string" || input.trim().length === 0)
    throw new Error("ai_endpoint_required");
  let url;
  try {
    url = new URL(input.trim());
  } catch {
    throw new Error("ai_endpoint_invalid");
  }
  if (url.protocol !== "http:")
    throw new Error("ai_endpoint_loopback_http_only");
  if (url.hostname !== "127.0.0.1" && url.hostname !== "localhost") {
    throw new Error("ai_endpoint_loopback_http_only");
  }
  if (url.username || url.password || url.hash || url.search)
    throw new Error("ai_endpoint_invalid");
  return url.toString().replace(/\/+$/, "");
}

function localChatCompletionsUrl(baseUrl) {
  const normalized = normalizeLocalBaseUrl(baseUrl);
  return normalized.endsWith("/chat/completions")
    ? normalized
    : `${normalized}/chat/completions`;
}

function messageList(messages) {
  if (!Array.isArray(messages) || messages.length === 0)
    throw new Error("ai_messages_required");
  return messages.map((message) => {
    if (
      !message ||
      typeof message.role !== "string" ||
      typeof message.content !== "string"
    ) {
      throw new Error("ai_message_invalid");
    }
    return { role: message.role, content: message.content };
  });
}

export function createLocalAiProvider({
  fetchImpl = globalThis.fetch,
  timeoutMs = 30000,
  createAbortController = () => new AbortController(),
}) {
  async function complete({
    baseUrl,
    model,
    messages,
    maxTokens = null,
    temperature = null,
  }) {
    if (typeof fetchImpl !== "function")
      throw new Error("ai_fetch_unavailable");
    const url = localChatCompletionsUrl(baseUrl);
    if (typeof model !== "string" || model.trim().length === 0)
      throw new Error("ai_model_required");
    const payload = {
      model: model.trim(),
      messages: messageList(messages),
      stream: false,
    };
    if (Number.isFinite(maxTokens)) payload.max_tokens = maxTokens;
    if (Number.isFinite(temperature)) payload.temperature = temperature;
    const controller = createAbortController();
    const timer = setTimeout(() => controller.abort(), timeoutMs);
    let response;
    try {
      response = await fetchImpl(url, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(payload),
        signal: controller.signal,
      });
    } catch (error) {
      throw new Error(
        error?.name === "AbortError" ? "ai_timeout" : "ai_network_failed",
      );
    } finally {
      clearTimeout(timer);
    }
    if (!response?.ok) throw new Error(`ai_http_${response?.status ?? 0}`);
    let data;
    try {
      data = await response.json();
    } catch {
      throw new Error("ai_invalid_response");
    }
    const text = data?.choices?.[0]?.message?.content;
    if (typeof text !== "string" || text.trim().length === 0)
      throw new Error("ai_empty_response");
    return {
      text,
      model: typeof data.model === "string" ? data.model : model.trim(),
      usage: data.usage ?? null,
    };
  }
  return { complete };
}
