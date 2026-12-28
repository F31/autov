import test from "node:test";
import assert from "node:assert/strict";
import http from "node:http";
import {
  normalizeLocalBaseUrl,
  createLocalAiProvider,
} from "../src/local-ai-provider.mjs";
import { createAiSettingsController } from "../src/ai-settings-controller.mjs";

test("local AI provider accepts loopback HTTP only and performs a real local chat request", async () => {
  assert.equal(
    normalizeLocalBaseUrl("http://127.0.0.1:11434/v1/"),
    "http://127.0.0.1:11434/v1",
  );
  assert.throws(
    () => normalizeLocalBaseUrl("http://example.com/v1"),
    /loopback/,
  );
  assert.throws(
    () => normalizeLocalBaseUrl("https://127.0.0.1/v1"),
    /loopback/,
  );
  assert.throws(
    () => normalizeLocalBaseUrl("http://user:pass@localhost/v1"),
    /invalid/,
  );
  let seen = null;
  const server = http.createServer((request, response) => {
    let body = "";
    request.on("data", (chunk) => {
      body += chunk;
    });
    request.on("end", () => {
      seen = {
        method: request.method,
        url: request.url,
        body: JSON.parse(body),
      };
      response.writeHead(200, { "content-type": "application/json" });
      response.end(
        JSON.stringify({
          model: "local-test-model",
          choices: [
            { message: { role: "assistant", content: "改写后的文本" } },
          ],
          usage: { prompt_tokens: 5, completion_tokens: 4 },
        }),
      );
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address();
  try {
    const provider = createLocalAiProvider({
      fetchImpl: globalThis.fetch,
      timeoutMs: 5000,
    });
    const result = await provider.complete({
      baseUrl: `http://127.0.0.1:${port}/v1`,
      model: "local-test-model",
      messages: [{ role: "user", content: "请改写" }],
      maxTokens: 64,
    });
    assert.equal(seen.method, "POST");
    assert.equal(seen.url, "/v1/chat/completions");
    assert.equal(seen.body.model, "local-test-model");
    assert.equal(seen.body.stream, false);
    assert.equal(seen.body.max_tokens, 64);
    assert.equal(result.text, "改写后的文本");
    assert.equal(result.usage.completion_tokens, 4);
    let called = false;
    await assert.rejects(
      () =>
        provider.complete({
          baseUrl: "http://192.168.1.5:11434/v1",
          model: "local-test-model",
          messages: [{ role: "user", content: "x" }],
        }),
      /loopback/,
    );
    assert.equal(called, false);
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }
});

test("AI settings are default-disabled, validate local config and persist only after explicit save", () => {
  const map = new Map();
  const storage = {
    getItem: (key) => map.get(key) ?? null,
    setItem: (key, value) => map.set(key, value),
  };
  const settings = createAiSettingsController({ storage });
  assert.equal(settings.enabled, false);
  assert.equal(settings.configured, false);
  settings.setEnabled(true);
  settings.setBaseUrl("http://example.com/v1");
  settings.setModel("m");
  settings.save();
  assert.equal(settings.state, "invalid");
  assert.equal(settings.configured, false);
  assert.equal(map.size, 0);
  settings.setBaseUrl("http://127.0.0.1:11434/v1/");
  settings.setModel("local-test-model");
  settings.save();
  assert.equal(settings.state, "saved");
  assert.equal(settings.configured, true);
  assert.equal(settings.baseUrl, "http://127.0.0.1:11434/v1");
  const reloaded = createAiSettingsController({ storage });
  assert.equal(reloaded.enabled, true);
  assert.equal(reloaded.configured, true);
  reloaded.setEnabled(false);
  reloaded.save();
  assert.equal(reloaded.configured, false);
});
