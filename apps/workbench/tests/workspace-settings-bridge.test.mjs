import test from "node:test";
import assert from "node:assert/strict";
import { HostContractError } from "../src/host-adapter.mjs";
import { createTauriBridge } from "../src/tauri-bridge.mjs";

const settings = {
  paths: { cache_dir: null, model_dir: null, diagnostics_dir: null },
  model_connection: { enabled: false, endpoint: null, model: null },
  capability_pack_dirs: [],
  privacy: {
    telemetry_enabled: false,
    remote_providers_enabled: false,
    background_analysis_enabled: false,
  },
  diagnostics: { include_local_paths: false, include_environment: false },
};

test("Tauri bridge maps get_workspace_settings read-only request", async () => {
  const calls = [];
  const bridge = createTauriBridge(
    async (command, args) => {
      calls.push({ command, args });
      return { response: "workspace_settings", content: settings };
    },
    { workspaceId: "ws-session" },
  );
  const result = await bridge.getWorkspaceSettings();
  assert.deepEqual(result, settings);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].command, "host_request");
  assert.deepEqual(calls[0].args.request, { method: "get_workspace_settings" });
});

test("Tauri bridge rejects incomplete workspace settings response", async () => {
  const bridge = createTauriBridge(
    async () => ({ response: "workspace_settings", content: { privacy: {} } }),
    { workspaceId: "ws-session" },
  );
  await assert.rejects(() => bridge.getWorkspaceSettings(), HostContractError);
});
