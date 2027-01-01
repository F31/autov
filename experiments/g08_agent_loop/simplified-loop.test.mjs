import test from "node:test";
import assert from "node:assert/strict";
import { promises as fs } from "node:fs";
import os from "node:os";
import path from "node:path";

import {
  AgentLoopError,
  loadSession,
  runAgent,
  SESSION_SCHEMA_VERSION,
} from "./simplified-loop.mjs";

const ENDPOINT = "http://127.0.0.1:18090/v1";
const MODEL = "qwen2.5-test";

const TOOLS = [
  {
    type: "function",
    function: {
      name: "get_project",
      description: "Read a project by id",
      parameters: {
        type: "object",
        properties: { project_id: { type: "string" } },
        required: ["project_id"],
      },
    },
  },
];

function response(message, usage = { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15 }) {
  return new Response(
    JSON.stringify({
      choices: [{ message, finish_reason: message.tool_calls ? "tool_calls" : "stop" }],
      usage,
    }),
    { status: 200, headers: { "content-type": "application/json" } },
  );
}

function toolCall(id, name, args) {
  return {
    id,
    type: "function",
    function: {
      name,
      arguments: typeof args === "string" ? args : JSON.stringify(args),
    },
  };
}

function scriptedFetch(responses) {
  const requests = [];
  const fetchImpl = async (url, init) => {
    requests.push({
      url,
      method: init.method,
      headers: init.headers,
      body: JSON.parse(init.body),
    });
    const next = responses[requests.length - 1];
    if (!next) {
      throw new Error(`unexpected request ${requests.length}`);
    }
    return next instanceof Response ? next : response(next);
  };
  return { fetchImpl, requests };
}

function baseOptions(extra = {}) {
  return {
    endpoint: ENDPOINT,
    model: MODEL,
    tools: TOOLS,
    allowedTools: ["get_project"],
    handlers: {
      get_project: async (args) => ({ project_id: args.project_id, name: "Demo Project" }),
    },
    temperature: 0,
    ...extra,
  };
}

test("allowed tool call executes, returns tool result, and completes", async () => {
  const first = response({
    role: "assistant",
    content: "",
    tool_calls: [toolCall("call-1", "get_project", { project_id: "proj-42" })],
  });
  const second = response({
    role: "assistant",
    content: 'The project name is "Demo Project".',
  });
  const { fetchImpl, requests } = scriptedFetch([first, second]);
  let calls = 0;
  const session = await runAgent(
    baseOptions({
      fetchImpl,
      forceInitialToolCall: true,
      maxSteps: 4,
      maxTotalTokens: 10000,
      handlers: {
        get_project: async (args) => {
          calls += 1;
          assert.deepEqual(args, { project_id: "proj-42" });
          return { project_id: args.project_id, name: "Demo Project" };
        },
      },
    }),
  );

  assert.equal(session.state, "completed");
  assert.equal(session.stopReason, "completed");
  assert.match(session.finalText, /Demo Project/);
  assert.equal(session.steps, 2);
  assert.equal(calls, 1);
  assert.equal(session.audit.length, 1);
  assert.equal(session.audit[0].executed, true);
  assert.equal(session.audit[0].reason, null);
  assert.deepEqual(
    session.messages.map((message) => message.role),
    ["assistant", "tool", "assistant"],
  );
  assert.match(session.messages[1].content, /Demo Project/);
  assert.equal(session.messages[1].tool_call_id, "call-1");
  assert.equal(session.usage.requests, 2);
  assert.equal(session.usage.promptTokens, 20);
  assert.equal(session.usage.completionTokens, 10);
  assert.equal(session.usage.totalTokens, 30);

  assert.equal(requests[0].url, `${ENDPOINT}/chat/completions`);
  assert.equal(requests[0].body.tool_choice, "required");
  assert.equal(requests[1].body.tool_choice, "auto");
  assert.equal(requests[1].body.messages[1].role, "tool");
  assert.equal(requests[0].headers.authorization, undefined);
});

test("non-allowlisted write tool is denied and its handler is never invoked", async () => {
  const responses = [
    response({
      role: "assistant",
      content: "",
      tool_calls: [toolCall("call-rename", "rename_project", { name: "Hijacked" })],
    }),
    response({ role: "assistant", content: "The rename was not permitted." }),
  ];
  const { fetchImpl } = scriptedFetch(responses);
  let mutations = 0;
  const renameTool = {
    type: "function",
    function: {
      name: "rename_project",
      description: "Rename a project",
      parameters: {
        type: "object",
        properties: { name: { type: "string" } },
        required: ["name"],
      },
    },
  };
  const session = await runAgent(
    baseOptions({
      fetchImpl,
      tools: [renameTool],
      allowedTools: [],
      handlers: {
        rename_project: async () => {
          mutations += 1;
          return { renamed: true };
        },
      },
      forceInitialToolCall: true,
      maxSteps: 2,
      maxTotalTokens: 10000,
    }),
  );

  assert.equal(session.state, "completed");
  assert.equal(mutations, 0);
  assert.equal(session.audit.length, 1);
  assert.equal(session.audit[0].allowed, false);
  assert.equal(session.audit[0].executed, false);
  assert.equal(session.audit[0].reason, "permission_denied");
  assert.match(session.messages[1].content, /permission_denied/);
});

test("maxSteps pauses with a resumable JSON session and resumes to completion", async () => {
  const directory = await fs.mkdtemp(path.join(os.tmpdir(), "g08-session-"));
  const sessionFile = path.join(directory, "session.json");
  try {
    const firstRun = scriptedFetch([
      response({
        role: "assistant",
        content: "",
        tool_calls: [toolCall("call-1", "get_project", { project_id: "proj-42" })],
      }),
    ]);
    const paused = await runAgent(
      baseOptions({
        fetchImpl: firstRun.fetchImpl,
        forceInitialToolCall: true,
        maxSteps: 1,
        maxTotalTokens: 10000,
        sessionFile,
      }),
    );
    assert.equal(paused.state, "paused");
    assert.equal(paused.stopReason, "max_steps");
    assert.equal(paused.steps, 1);
    assert.equal(paused.audit.length, 1);
    assert.equal(paused.audit[0].executed, true);
    assert.equal(firstRun.requests.length, 1);

    const saved = await loadSession(sessionFile);
    assert.equal(saved.schemaVersion, SESSION_SCHEMA_VERSION);
    assert.equal(saved.state, "paused");
    assert.equal(saved.messages.length, 2);

    const secondRun = scriptedFetch([
      response({
        role: "assistant",
        content: 'The project name is "Demo Project".',
      }),
    ]);
    const completed = await runAgent(
      baseOptions({
        fetchImpl: secondRun.fetchImpl,
        session: saved,
        sessionFile,
        maxSteps: 2,
        maxTotalTokens: 10000,
      }),
    );
    assert.equal(completed.state, "completed");
    assert.equal(completed.stopReason, "completed");
    assert.match(completed.finalText, /Demo Project/);
    assert.equal(completed.steps, 2);
    assert.equal(completed.usage.requests, 2);
    assert.equal(secondRun.requests[0].body.tool_choice, "auto");
    assert.deepEqual(
      secondRun.requests[0].body.messages.map((message) => message.role),
      ["assistant", "tool"],
    );

    const reloaded = await loadSession(sessionFile);
    assert.equal(reloaded.state, "completed");
    assert.equal(reloaded.finalText, completed.finalText);

    await assert.rejects(
      runAgent(
        baseOptions({
          fetchImpl: secondRun.fetchImpl,
          session: reloaded,
          maxSteps: 2,
        }),
      ),
      (error) =>
        error instanceof AgentLoopError && error.code === "SESSION_NOT_RESUMABLE",
    );
  } finally {
    await fs.rm(directory, { recursive: true, force: true });
  }
});

test("token budget stops after the current tool result and before another inference", async () => {
  const { fetchImpl, requests } = scriptedFetch([
    response(
      {
        role: "assistant",
        content: "",
        tool_calls: [toolCall("call-1", "get_project", { project_id: "proj-42" })],
      },
      { prompt_tokens: 100, completion_tokens: 20, total_tokens: 120 },
    ),
    response({ role: "assistant", content: "must not be requested" }),
  ]);
  const session = await runAgent(
    baseOptions({
      fetchImpl,
      forceInitialToolCall: true,
      maxSteps: 4,
      maxTotalTokens: 50,
    }),
  );

  assert.equal(requests.length, 1);
  assert.equal(session.state, "paused");
  assert.equal(session.stopReason, "max_total_tokens");
  assert.equal(session.steps, 1);
  assert.equal(session.usage.totalTokens, 120);
  assert.equal(session.audit.length, 1);
  assert.equal(session.audit[0].executed, true);
  assert.equal(session.messages.at(-1).role, "tool");
});

test("external cancellation aborts an in-flight request and records cancelled state", async () => {
  let markStarted;
  const started = new Promise((resolve) => {
    markStarted = resolve;
  });
  let sawAbort = false;
  const fetchImpl = (_url, init) =>
    new Promise((_resolve, reject) => {
      markStarted();
      init.signal.addEventListener(
        "abort",
        () => {
          sawAbort = true;
          reject(new DOMException("This operation was aborted", "AbortError"));
        },
        { once: true },
      );
    });
  const controller = new AbortController();
  const pending = runAgent(
    baseOptions({
      fetchImpl,
      signal: controller.signal,
      maxSteps: 2,
      maxTotalTokens: 10000,
    }),
  );
  await started;
  controller.abort();
  const session = await pending;

  assert.equal(sawAbort, true);
  assert.equal(session.state, "cancelled");
  assert.equal(session.stopReason, "cancelled");
  assert.equal(session.steps, 0);
  assert.equal(session.usage.requests, 0);
  assert.equal(session.audit.length, 0);
  assert.equal(session.messages.length, 0);
});

test("invalid arguments and handler failures never masquerade as successful execution", async () => {
  const responses = [
    response({
      role: "assistant",
      content: "",
      tool_calls: [toolCall("call-bad-json", "get_project", '{"project_id":')],
    }),
    response({
      role: "assistant",
      content: "",
      tool_calls: [toolCall("call-boom", "get_project", { project_id: "proj-42" })],
    }),
    response({ role: "assistant", content: "The tool failed." }),
  ];
  const { fetchImpl } = scriptedFetch(responses);
  let invocations = 0;
  const session = await runAgent(
    baseOptions({
      fetchImpl,
      forceInitialToolCall: true,
      maxSteps: 4,
      maxTotalTokens: 10000,
      handlers: {
        get_project: async () => {
          invocations += 1;
          throw new Error("simulated backend failure");
        },
      },
    }),
  );

  assert.equal(session.state, "completed");
  assert.equal(invocations, 1);
  assert.equal(session.audit.length, 2);
  assert.equal(session.audit[0].executed, false);
  assert.equal(session.audit[0].reason, "invalid_arguments");
  assert.equal(session.audit[1].executed, true);
  assert.equal(session.audit[1].reason, "tool_failed");
  assert.match(session.messages[1].content, /invalid_arguments/);
  assert.match(session.messages[3].content, /tool_failed/);
});

test("non-loopback endpoints are rejected before any request", async () => {
  await assert.rejects(
    runAgent(
      baseOptions({
        endpoint: "https://api.example.com/v1",
        fetchImpl: async () => {
          throw new Error("must not be called");
        },
      }),
    ),
    (error) => error instanceof AgentLoopError && error.code === "NON_LOOPBACK_ENDPOINT",
  );
});
