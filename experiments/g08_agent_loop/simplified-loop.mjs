// G08 实验：最小 Agent Loop，仅用于 1.8 Runtime 选型。
// - Node.js 内置 fetch，无第三方 npm 依赖。
// - 只连接本机 OpenAI 兼容端点，不读取/保存 API Key。
// - 不是生产 Agent Runtime；生产集成必须另行评审。

import { promises as fs } from "node:fs";
import path from "node:path";

export const SESSION_SCHEMA_VERSION = 1;
const LOOPBACK_HOSTS = new Set(["127.0.0.1", "localhost", "::1", "[::1]"]);
const RESUMABLE_STATES = new Set(["paused", "cancelled", "ready"]);

export class AgentLoopError extends Error {
  constructor(message, code) {
    super(message);
    this.name = "AgentLoopError";
    this.code = code;
  }
}

function cloneJson(value) {
  return JSON.parse(JSON.stringify(value));
}

function nowIso() {
  return new Date().toISOString();
}

function requirePositiveInteger(value, name) {
  if (!Number.isInteger(value) || value <= 0) {
    throw new AgentLoopError(`${name} must be a positive integer`, "INVALID_OPTIONS");
  }
}

function resolveChatUrl(endpoint) {
  let url;
  try {
    url = new URL(endpoint);
  } catch {
    throw new AgentLoopError("endpoint must be a valid URL", "INVALID_OPTIONS");
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    throw new AgentLoopError("endpoint must use http or https", "INVALID_OPTIONS");
  }
  if (!LOOPBACK_HOSTS.has(url.hostname)) {
    throw new AgentLoopError(
      "minimal-loop is restricted to loopback endpoints",
      "NON_LOOPBACK_ENDPOINT",
    );
  }
  if (url.username || url.password) {
    throw new AgentLoopError("endpoint must not contain credentials", "INVALID_OPTIONS");
  }
  const base = endpoint.replace(/\/+$/, "");
  return base.endsWith("/v1") ? `${base}/chat/completions` : `${base}/v1/chat/completions`;
}

function createSession(options) {
  const created = nowIso();
  return {
    schemaVersion: SESSION_SCHEMA_VERSION,
    provider: {
      kind: "openai-compatible",
      endpoint: options.endpoint,
      model: options.model,
    },
    messages: cloneJson(options.messages ?? []),
    audit: [],
    usage: {
      requests: 0,
      promptTokens: 0,
      completionTokens: 0,
      totalTokens: 0,
    },
    steps: 0,
    state: "ready",
    stopReason: null,
    finalText: null,
    lastError: null,
    createdAt: created,
    updatedAt: created,
  };
}

export function validateSession(session) {
  if (!session || typeof session !== "object") {
    throw new AgentLoopError("session must be an object", "INVALID_SESSION");
  }
  if (session.schemaVersion !== SESSION_SCHEMA_VERSION) {
    throw new AgentLoopError("unsupported session schema version", "INVALID_SESSION");
  }
  if (!Array.isArray(session.messages) || !Array.isArray(session.audit)) {
    throw new AgentLoopError("session messages/audit must be arrays", "INVALID_SESSION");
  }
  if (!session.usage || typeof session.usage !== "object") {
    throw new AgentLoopError("session usage is required", "INVALID_SESSION");
  }
  if (!Number.isInteger(session.steps) || session.steps < 0) {
    throw new AgentLoopError("session steps must be a non-negative integer", "INVALID_SESSION");
  }
  for (const field of ["requests", "promptTokens", "completionTokens", "totalTokens"]) {
    const value = session.usage[field];
    if (!Number.isFinite(value) || value < 0) {
      throw new AgentLoopError(`session usage.${field} is invalid`, "INVALID_SESSION");
    }
  }
  return session;
}

export async function loadSession(sessionFile) {
  let text;
  try {
    text = await fs.readFile(sessionFile, "utf8");
  } catch (error) {
    throw new AgentLoopError(`cannot read session: ${error.message}`, "SESSION_READ_FAILED");
  }
  let session;
  try {
    session = JSON.parse(text);
  } catch (error) {
    throw new AgentLoopError(`session is not valid JSON: ${error.message}`, "INVALID_SESSION");
  }
  return validateSession(session);
}

export async function saveSession(sessionFile, session) {
  session.updatedAt = nowIso();
  await fs.mkdir(path.dirname(sessionFile), { recursive: true });
  const text = `${JSON.stringify(session, null, 2)}\n`;
  const temporary = `${sessionFile}.tmp`;
  await fs.writeFile(temporary, text, "utf8");
  try {
    await fs.rename(temporary, sessionFile);
  } catch (error) {
    if (error.code !== "EEXIST" && error.code !== "EPERM" && error.code !== "EACCES") {
      throw error;
    }
    await fs.rm(sessionFile, { force: true });
    await fs.rename(temporary, sessionFile);
  }
}

function extractUsage(data) {
  const usage = data?.usage ?? {};
  const promptTokens = Number.isFinite(usage.prompt_tokens) ? usage.prompt_tokens : 0;
  const completionTokens = Number.isFinite(usage.completion_tokens)
    ? usage.completion_tokens
    : 0;
  const totalTokens = Number.isFinite(usage.total_tokens)
    ? usage.total_tokens
    : promptTokens + completionTokens;
  return { promptTokens, completionTokens, totalTokens };
}

function serialiseResult(result) {
  try {
    const text = JSON.stringify(result ?? null);
    if (typeof text !== "string") {
      throw new Error("result is not JSON serialisable");
    }
    return text;
  } catch {
    return JSON.stringify({ ok: false, error: "tool_result_not_serialisable" });
  }
}

function errorMessage(error) {
  return error instanceof Error ? error.message : String(error);
}

async function performRequest({ options, url, body, timeoutMs, externalSignal, fetchImpl }) {
  const timeoutSignal = AbortSignal.timeout(timeoutMs);
  const signal = externalSignal
    ? AbortSignal.any([externalSignal, timeoutSignal])
    : timeoutSignal;
  let response;
  try {
    response = await fetchImpl(url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body),
      signal,
    });
  } catch (error) {
    if (externalSignal?.aborted) {
      return { cancelled: true };
    }
    if (timeoutSignal.aborted) {
      throw new AgentLoopError("inference request timed out", "REQUEST_TIMEOUT");
    }
    throw new AgentLoopError(
      `inference request failed: ${errorMessage(error)}`,
      "REQUEST_FAILED",
    );
  }

  if (!response.ok) {
    let detail = "";
    try {
      detail = (await response.text()).slice(0, 1000);
    } catch {
      detail = "";
    }
    throw new AgentLoopError(
      `inference returned HTTP ${response.status}${detail ? `: ${detail}` : ""}`,
      "HTTP_ERROR",
    );
  }
  let data;
  try {
    data = await response.json();
  } catch (error) {
    if (externalSignal?.aborted) {
      return { cancelled: true };
    }
    throw new AgentLoopError(
      `inference response is not valid JSON: ${errorMessage(error)}`,
      "INVALID_RESPONSE",
    );
  }
  return { data };
}

/**
 * 运行（或继续）一个 Agent 会话。
 * 截止条件：
 * - 模型不再请求工具：completed；
 * - 达到 maxSteps 或 maxTotalTokens：paused，可从会话 JSON 恢复；
 * - 外部 signal 取消：cancelled；
 * - 请求/协议错误：state=failed 并抛出 AgentLoopError。
 *
 * maxTotalTokens 在每轮工具结果写入后才检查，避免丢弃已经请求的工具调用；
 * 预算耗尽后不会发起下一次推理。
 */
export async function runAgent(options) {
  if (!options || typeof options !== "object") {
    throw new AgentLoopError("options are required", "INVALID_OPTIONS");
  }
  if (!options.endpoint) {
    throw new AgentLoopError("endpoint is required", "INVALID_OPTIONS");
  }
  if (!options.model) {
    throw new AgentLoopError("model is required", "INVALID_OPTIONS");
  }
  const url = resolveChatUrl(options.endpoint);
  if (typeof options.fetchImpl !== "function" && typeof globalThis.fetch !== "function") {
    throw new AgentLoopError("fetch is unavailable", "FETCH_UNAVAILABLE");
  }
  const fetchImpl = options.fetchImpl ?? globalThis.fetch;
  const maxSteps = options.maxSteps ?? 8;
  const maxTotalTokens = options.maxTotalTokens ?? 32768;
  const requestTimeoutMs = options.requestTimeoutMs ?? 120_000;
  requirePositiveInteger(maxSteps, "maxSteps");
  requirePositiveInteger(maxTotalTokens, "maxTotalTokens");
  requirePositiveInteger(requestTimeoutMs, "requestTimeoutMs");
  if (options.temperature !== undefined && !Number.isFinite(options.temperature)) {
    throw new AgentLoopError("temperature must be a finite number", "INVALID_OPTIONS");
  }

  const tools = Array.isArray(options.tools) ? cloneJson(options.tools) : [];
  const exposedNames = new Set();
  for (const tool of tools) {
    const name = tool?.function?.name;
    if (typeof name === "string" && name.length > 0) {
      exposedNames.add(name);
    }
  }
  const allowedTools = new Set(
    Array.isArray(options.allowedTools) ? options.allowedTools : options.allowedTools ?? [],
  );
  const handlers = options.handlers ?? {};
  const sessionFile = options.sessionFile ? path.resolve(options.sessionFile) : null;
  const externalSignal = options.signal;

  let session;
  if (options.session) {
    session = validateSession(cloneJson(options.session));
    if (!RESUMABLE_STATES.has(session.state)) {
      throw new AgentLoopError(
        `session state ${String(session.state)} cannot be resumed`,
        "SESSION_NOT_RESUMABLE",
      );
    }
  } else {
    session = createSession(options);
  }
  session.provider = {
    kind: "openai-compatible",
    endpoint: options.endpoint,
    model: options.model,
  };

  const persist = async () => {
    if (sessionFile) {
      await saveSession(sessionFile, session);
    }
  };
  const stop = async (state, stopReason) => {
    session.state = state;
    session.stopReason = stopReason;
    await persist();
    return session;
  };
  const cancel = async () => stop("cancelled", "cancelled");

  session.state = "running";
  session.stopReason = null;
  session.lastError = null;

  try {
    while (true) {
      if (externalSignal?.aborted) {
        return await cancel();
      }
      if (session.steps >= maxSteps) {
        return await stop("paused", "max_steps");
      }
      if (session.usage.totalTokens >= maxTotalTokens) {
        return await stop("paused", "max_total_tokens");
      }

      const forceTool = session.steps === 0 && options.forceInitialToolCall === true;
      const body = {
        model: options.model,
        messages: session.messages,
        temperature: options.temperature ?? 0,
      };
      if (tools.length > 0) {
        body.tools = tools;
        body.tool_choice = forceTool ? "required" : "auto";
      }
      if (Number.isInteger(options.maxResponseTokens) && options.maxResponseTokens > 0) {
        body.max_tokens = options.maxResponseTokens;
      }

      let inference;
      try {
        inference = await performRequest({
          options,
          url,
          body,
          timeoutMs: requestTimeoutMs,
          externalSignal,
          fetchImpl,
        });
      } catch (error) {
        session.state = "failed";
        session.stopReason = error.code ?? "error";
        session.lastError = error.message;
        await persist();
        throw error;
      }
      if (inference.cancelled) {
        return await cancel();
      }
      const data = inference.data;
      const message = data?.choices?.[0]?.message;
      if (!message || typeof message !== "object") {
        throw new AgentLoopError(
          "inference response does not contain choices[0].message",
          "INVALID_RESPONSE",
        );
      }

      const usage = extractUsage(data);
      session.usage.requests += 1;
      session.usage.promptTokens += usage.promptTokens;
      session.usage.completionTokens += usage.completionTokens;
      session.usage.totalTokens += usage.totalTokens;
      session.steps += 1;

      const assistant = { role: "assistant", content: message.content ?? "" };
      if (Array.isArray(message.tool_calls) && message.tool_calls.length > 0) {
        assistant.tool_calls = message.tool_calls;
      }
      session.messages.push(assistant);
      await persist();

      if (!assistant.tool_calls) {
        session.finalText = typeof assistant.content === "string" ? assistant.content : "";
        return await stop("completed", "completed");
      }

      for (const toolCall of assistant.tool_calls) {
        const name = toolCall?.function?.name;
        const rawArguments = toolCall?.function?.arguments;
        const entry = {
          step: session.steps,
          name: typeof name === "string" ? name : null,
          arguments: rawArguments ?? null,
          parsedArguments: null,
          allowed: false,
          executed: false,
          reason: null,
          durationMs: 0,
          result: null,
        };

        if (externalSignal?.aborted) {
          entry.reason = "cancelled";
          session.audit.push(entry);
          session.messages.push({
            role: "tool",
            tool_call_id: toolCall.id,
            content: JSON.stringify({ ok: false, error: "cancelled" }),
          });
          continue;
        }

        let parsedArguments = null;
        let parseError = null;
        try {
          parsedArguments =
            typeof rawArguments === "string"
              ? JSON.parse(rawArguments)
              : rawArguments ?? {};
          if (
            parsedArguments === null ||
            typeof parsedArguments !== "object" ||
            Array.isArray(parsedArguments)
          ) {
            throw new Error("arguments must be a JSON object");
          }
        } catch (error) {
          parseError = errorMessage(error);
        }
        entry.parsedArguments = parsedArguments;

        const handler = typeof name === "string" ? handlers[name] : undefined;
        const permitted =
          typeof name === "string" &&
          exposedNames.has(name) &&
          allowedTools.has(name) &&
          typeof handler === "function";
        entry.allowed = permitted;

        let toolResult;
        if (parseError) {
          entry.reason = "invalid_arguments";
          toolResult = { ok: false, error: "invalid_arguments", message: parseError };
        } else if (!permitted) {
          entry.reason =
            typeof handler === "function"
              ? "permission_denied"
              : "tool_not_available";
          toolResult = {
            ok: false,
            error: entry.reason,
            tool: name ?? null,
          };
        } else {
          const startedAt = Date.now();
          try {
            const value = await handler(parsedArguments, {
              session,
              signal: externalSignal,
              step: session.steps,
            });
            entry.executed = true;
            entry.result = value ?? null;
            toolResult = { ok: true, result: value ?? null };
          } catch (error) {
            entry.executed = true;
            entry.reason = "tool_failed";
            entry.result = { error: errorMessage(error) };
            toolResult = { ok: false, error: "tool_failed", message: errorMessage(error) };
          }
          entry.durationMs = Date.now() - startedAt;
        }
        session.audit.push(entry);
        session.messages.push({
          role: "tool",
          tool_call_id: toolCall.id,
          content: serialiseResult(toolResult),
        });
      }

      if (externalSignal?.aborted) {
        return await cancel();
      }
      if (session.steps >= maxSteps) {
        return await stop("paused", "max_steps");
      }
      if (session.usage.totalTokens >= maxTotalTokens) {
        return await stop("paused", "max_total_tokens");
      }
    }
  } catch (error) {
    session.state = "failed";
    session.stopReason = error.code ?? "error";
    session.lastError = errorMessage(error);
    await persist();
    throw error;
  }
}
