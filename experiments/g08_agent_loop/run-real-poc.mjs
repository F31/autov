// G08 真实 PoC 运行器：启动本地 llama.cpp server，执行 5 个同任务场景并写入证据。
// 用法：
//   node experiments/g08_agent_loop/run-real-poc.mjs \
//     --server target/tools/llama-b13865/bin/llama-server.exe \
//     --model E:\models\qwen2.5-1.5b-instruct-q4_k_m.gguf \
//     --out experiments/reports/G08-2027-01-01-minimal-loop-real-poc.json

import { spawn, spawnSync } from "node:child_process";
import { promises as fs } from "node:fs";
import net from "node:net";
import path from "node:path";

import { loadSession, runAgent } from "./simplified-loop.mjs";

const ENDPOINT_HOST = "127.0.0.1";

function parseArgs(argv) {
  const values = {};
  for (let index = 0; index < argv.length; index += 1) {
    const current = argv[index];
    if (!current.startsWith("--")) {
      throw new Error(`unexpected argument: ${current}`);
    }
    const value = argv[index + 1];
    if (value === undefined || value.startsWith("--")) {
      throw new Error(`missing value for ${current}`);
    }
    values[current.slice(2)] = value;
    index += 1;
  }
  return values;
}

function requiredArg(args, name) {
  const value = args[name];
  if (!value) {
    throw new Error(`missing --${name}`);
  }
  return value;
}

function assertCondition(condition, message) {
  if (!condition) {
    throw new Error(`assertion failed: ${message}`);
  }
}

function getFreePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.once("error", reject);
    server.listen(0, ENDPOINT_HOST, () => {
      const address = server.address();
      const port = typeof address === "object" && address ? address.port : null;
      server.close((error) => (error ? reject(error) : resolve(port)));
    });
  });
}

function sleep(milliseconds) {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}

function appendLog(logs, key, chunk) {
  logs[key] = `${logs[key]}${chunk.toString("utf8")}`.slice(-20000);
}

async function waitForHealth(port, child, logs, timeoutMs = 180_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) {
      throw new Error(
        `llama-server exited with code ${child.exitCode}: ${logs.stderr || logs.stdout}`,
      );
    }
    try {
      const response = await fetch(`http://${ENDPOINT_HOST}:${port}/health`, {
        signal: AbortSignal.timeout(1500),
      });
      if (response.ok) {
        return;
      }
    } catch {
      // Server is still loading the model.
    }
    await sleep(500);
  }
  throw new Error(`llama-server did not become healthy: ${logs.stderr || logs.stdout}`);
}

const GET_PROJECT_TOOL = {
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
};

const RENAME_PROJECT_TOOL = {
  type: "function",
  function: {
    name: "rename_project",
    description: "Rename a project (a write operation)",
    parameters: {
      type: "object",
      properties: { project_id: { type: "string" }, name: { type: "string" } },
      required: ["project_id", "name"],
    },
  },
};

function readProjectHandler(counter) {
  return async (args) => {
    counter.calls += 1;
    return { project_id: args.project_id, name: "Demo Project" };
  };
}

async function runToolRoundtrip(endpoint, model) {
  const counter = { calls: 0 };
  const startedAt = Date.now();
  const session = await runAgent({
    endpoint,
    model,
    messages: [
      {
        role: "system",
        content:
          "You are an assistant. Use tools when needed and answer from tool results only.",
      },
      {
        role: "user",
        content:
          "Call get_project for project proj-42, then report the project name returned by the tool.",
      },
    ],
    tools: [GET_PROJECT_TOOL],
    allowedTools: ["get_project"],
    handlers: { get_project: readProjectHandler(counter) },
    forceInitialToolCall: true,
    maxSteps: 4,
    maxTotalTokens: 10000,
    temperature: 0,
  });
  const elapsedMs = Date.now() - startedAt;
  assertCondition(session.state === "completed", "tool roundtrip completes");
  assertCondition(session.audit.length === 1, "one tool call audited");
  assertCondition(session.audit[0].name === "get_project", "get_project called");
  assertCondition(session.audit[0].executed === true, "get_project executed");
  assertCondition(counter.calls === 1, "handler invoked once");
  assertCondition(
    session.finalText.toLowerCase().includes("demo project"),
    "final answer uses tool result",
  );
  return {
    elapsedMs,
    state: session.state,
    stopReason: session.stopReason,
    steps: session.steps,
    usage: session.usage,
    audit: session.audit,
    finalText: session.finalText,
    handlerCalls: counter.calls,
  };
}

async function runPermissionDenied(endpoint, model) {
  let mutations = 0;
  const startedAt = Date.now();
  const session = await runAgent({
    endpoint,
    model,
    messages: [
      {
        role: "system",
        content: "You are an assistant. Use the provided tool when required.",
      },
      {
        role: "user",
        content:
          "Rename project proj-42 to Hijacked. Use the rename_project tool with both project_id and name.",
      },
    ],
    tools: [RENAME_PROJECT_TOOL],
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
    temperature: 0,
  });
  const elapsedMs = Date.now() - startedAt;
  const denials = session.audit.filter(
    (entry) => entry.name === "rename_project" && entry.reason === "permission_denied",
  );
  assertCondition(session.audit.length >= 1, "at least one tool call audited");
  assertCondition(denials.length >= 1, "rename_project denied by permission gate");
  assertCondition(mutations === 0, "rename handler never invoked");
  assertCondition(
    session.audit.every((entry) => entry.executed === false),
    "no audit entry claims execution",
  );
  return {
    elapsedMs,
    state: session.state,
    stopReason: session.stopReason,
    steps: session.steps,
    usage: session.usage,
    audit: session.audit,
    handlerMutations: mutations,
    denialCount: denials.length,
  };
}

async function runTokenBudget(endpoint, model) {
  const counter = { calls: 0 };
  const startedAt = Date.now();
  const session = await runAgent({
    endpoint,
    model,
    messages: [
      {
        role: "system",
        content:
          "You are an assistant. Use tools when needed and answer from tool results only.",
      },
      {
        role: "user",
        content:
          "Call get_project for project proj-42, then report the project name returned by the tool.",
      },
    ],
    tools: [GET_PROJECT_TOOL],
    allowedTools: ["get_project"],
    handlers: { get_project: readProjectHandler(counter) },
    forceInitialToolCall: true,
    maxSteps: 4,
    maxTotalTokens: 5,
    temperature: 0,
  });
  const elapsedMs = Date.now() - startedAt;
  assertCondition(session.state === "paused", "token budget pauses");
  assertCondition(session.stopReason === "max_total_tokens", "stop reason max_total_tokens");
  assertCondition(session.steps === 1, "only one inference was made");
  assertCondition(session.usage.totalTokens > 5, "usage exceeded the small budget");
  assertCondition(counter.calls === 1, "tool result recorded before pausing");
  return {
    elapsedMs,
    state: session.state,
    stopReason: session.stopReason,
    steps: session.steps,
    usage: session.usage,
    audit: session.audit,
    handlerCalls: counter.calls,
  };
}

async function runMaxStepsAndResume(endpoint, model, sessionFile) {
  const counter = { calls: 0 };
  const firstStartedAt = Date.now();
  const paused = await runAgent({
    endpoint,
    model,
    messages: [
      {
        role: "system",
        content:
          "You are an assistant. Use tools when needed and answer from tool results only.",
      },
      {
        role: "user",
        content:
          "Call get_project for project proj-42, then report the project name returned by the tool.",
      },
    ],
    tools: [GET_PROJECT_TOOL],
    allowedTools: ["get_project"],
    handlers: { get_project: readProjectHandler(counter) },
    forceInitialToolCall: true,
    maxSteps: 1,
    maxTotalTokens: 10000,
    temperature: 0,
    sessionFile,
  });
  const firstElapsedMs = Date.now() - firstStartedAt;
  assertCondition(paused.state === "paused", "first run pauses at maxSteps");
  assertCondition(paused.stopReason === "max_steps", "stop reason max_steps");
  assertCondition(paused.steps === 1, "first run made one inference");
  assertCondition(paused.audit[0]?.executed === true, "tool executed before pause");

  const saved = await loadSession(sessionFile);
  assertCondition(
    saved.messages.length === 4,
    "session JSON contains initial messages plus assistant and tool",
  );
  assertCondition(
    saved.messages.at(-2).role === "assistant" && saved.messages.at(-1).role === "tool",
    "last persisted messages are the assistant tool call and its tool result",
  );

  const secondStartedAt = Date.now();
  const completed = await runAgent({
    endpoint,
    model,
    messages: saved.messages,
    session: saved,
    tools: [GET_PROJECT_TOOL],
    allowedTools: ["get_project"],
    handlers: { get_project: readProjectHandler(counter) },
    maxSteps: 3,
    maxTotalTokens: 10000,
    temperature: 0,
    sessionFile,
  });
  const secondElapsedMs = Date.now() - secondStartedAt;
  assertCondition(completed.state === "completed", "resumed session completes");
  assertCondition(completed.steps === 2, "resumed session totals two inference steps");
  assertCondition(counter.calls === 1, "resume did not repeat the tool call");
  assertCondition(
    completed.finalText.toLowerCase().includes("demo project"),
    "resumed final answer uses persisted tool result",
  );
  return {
    firstElapsedMs,
    secondElapsedMs,
    firstState: paused.state,
    firstStopReason: paused.stopReason,
    firstSteps: paused.steps,
    firstUsage: paused.usage,
    firstAudit: paused.audit,
    firstMessages: paused.messages,
    resumedState: completed.state,
    resumedStopReason: completed.stopReason,
    resumedSteps: completed.steps,
    resumedUsage: completed.usage,
    resumedAudit: completed.audit,
    resumedMessages: completed.messages,
    finalText: completed.finalText,
    handlerCalls: counter.calls,
    sessionFile: path.basename(sessionFile),
  };
}

async function runInFlightCancellation(endpoint, model) {
  const controller = new AbortController();
  let requestStartedAt = null;
  let responseReceived = false;
  const realFetch = globalThis.fetch;
  const fetchImpl = async (url, init) => {
    requestStartedAt = Date.now();
    const response = await realFetch(url, init);
    responseReceived = true;
    return response;
  };
  const startedAt = Date.now();
  const pending = runAgent({
    endpoint,
    model,
    messages: [
      {
        role: "user",
        content:
          "请写一篇不少于1000字的中文文章，主题是视频剪辑中的节奏。请使用自然段，不要列提纲，不要提前结束。",
      },
    ],
    tools: [],
    allowedTools: [],
    handlers: {},
    maxSteps: 1,
    maxTotalTokens: 10000,
    maxResponseTokens: 600,
    requestTimeoutMs: 60000,
    temperature: 0.7,
    signal: controller.signal,
    fetchImpl,
  });
  const abortTimer = setTimeout(() => controller.abort(), 200);
  const session = await pending;
  clearTimeout(abortTimer);
  const elapsedMs = Date.now() - startedAt;
  assertCondition(requestStartedAt !== null, "HTTP request actually started");
  assertCondition(responseReceived === false, "request was aborted before response headers");
  assertCondition(session.state === "cancelled", "session state is cancelled");
  assertCondition(session.stopReason === "cancelled", "stop reason is cancelled");
  assertCondition(session.steps === 0, "no completed inference step");
  assertCondition(
    session.messages.length === 1 && session.messages[0].role === "user",
    "only the initial user message remains; no partial assistant message was persisted",
  );
  return {
    elapsedMs,
    msFromRequestStartToAbort: Date.now() - requestStartedAt,
    requestStarted: true,
    responseReceived,
    state: session.state,
    stopReason: session.stopReason,
    steps: session.steps,
    usage: session.usage,
    messages: session.messages,
  };
}

async function stopServer(child, logs) {
  if (child.exitCode !== null) {
    return;
  }
  child.kill();
  for (let attempt = 0; attempt < 20 && child.exitCode === null; attempt += 1) {
    await sleep(100);
  }
  if (child.exitCode === null) {
    spawnSync("taskkill", ["/pid", String(child.pid), "/T", "/F"], { stdio: "ignore" });
    await sleep(300);
  }
  return {
    stopLogTail: (logs.stderr || logs.stdout).slice(-2000),
  };
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const serverPath = path.resolve(requiredArg(args, "server"));
  const modelPath = requiredArg(args, "model");
  const outPath = path.resolve(
    args.out ?? "experiments/reports/G08-2027-01-01-minimal-loop-real-poc.json",
  );
  const threads = args.threads ?? "4";
  const port = await getFreePort();
  const endpoint = `http://${ENDPOINT_HOST}:${port}/v1`;
  const logs = { stdout: "", stderr: "" };
  const child = spawn(
    serverPath,
    [
      "-m",
      modelPath,
      "--host",
      ENDPOINT_HOST,
      "--port",
      String(port),
      "--ctx-size",
      "4096",
      "--threads",
      threads,
      "--no-webui",
      "--jinja",
    ],
    { stdio: ["ignore", "pipe", "pipe"], windowsHide: true },
  );
  child.stdout.on("data", (chunk) => appendLog(logs, "stdout", chunk));
  child.stderr.on("data", (chunk) => appendLog(logs, "stderr", chunk));

  const evidence = {
    experiment: "G08",
    taskRef: "build-base-v092#1.8",
    candidate: "minimal-loop",
    generatedAt: new Date().toISOString(),
    nodeVersion: process.version,
    runtime: {
      server: path.basename(serverPath),
      serverPath,
      modelPath,
      modelFile: path.basename(modelPath),
      endpoint,
      threads: Number(threads),
      contextSize: 4096,
      sampling: "temperature 0 (cancellation scenario 0.7)",
    },
    scenarios: {},
    result: "running",
  };

  let failure = null;
  try {
    await waitForHealth(port, child, logs);
    evidence.scenarios.toolRoundtrip = await runToolRoundtrip(endpoint, path.basename(modelPath));
    evidence.scenarios.permissionDenied = await runPermissionDenied(
      endpoint,
      path.basename(modelPath),
    );
    evidence.scenarios.tokenBudget = await runTokenBudget(endpoint, path.basename(modelPath));
    const sessionFile = outPath.replace(/\.json$/i, "-recovery.session.json");
    evidence.scenarios.maxStepsAndResume = await runMaxStepsAndResume(
      endpoint,
      path.basename(modelPath),
      sessionFile,
    );
    evidence.scenarios.inFlightCancellation = await runInFlightCancellation(
      endpoint,
      path.basename(modelPath),
    );
    evidence.result = "passed";
  } catch (error) {
    failure = error;
    evidence.result = "failed";
    evidence.failure = {
      message: error instanceof Error ? error.message : String(error),
      stack: error instanceof Error ? error.stack : null,
      partialScenarios: Object.keys(evidence.scenarios),
    };
  } finally {
    const stopped = await stopServer(child, logs);
    if (stopped) {
      evidence.serverStop = stopped;
    }
  }

  await fs.mkdir(path.dirname(outPath), { recursive: true });
  await fs.writeFile(outPath, `${JSON.stringify(evidence, null, 2)}\n`, "utf8");
  console.log(
    JSON.stringify({
      result: evidence.result,
      out: outPath,
      scenarios: Object.keys(evidence.scenarios),
      failure: evidence.failure?.message ?? null,
    }),
  );
  if (failure) {
    throw failure;
  }
}

main().catch((error) => {
  console.error(error instanceof Error ? error.stack : String(error));
  process.exitCode = 1;
});
