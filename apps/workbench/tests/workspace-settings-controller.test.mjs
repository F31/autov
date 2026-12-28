import test from "node:test";
import assert from "node:assert/strict";
import { createWorkspaceSettingsController } from "../src/workspace-settings-controller.mjs";

const settings = {
  paths: {},
  model_connection: { enabled: false, endpoint: null, model: null },
  capability_pack_dirs: [],
  privacy: {
    telemetry_enabled: false,
    remote_providers_enabled: false,
    background_analysis_enabled: false,
  },
  diagnostics: { include_local_paths: false, include_environment: false },
};

test("workspace settings controller loads from bridge and renders transitions", async () => {
  const states = [];
  const controller = createWorkspaceSettingsController({
    bridge: {
      async getWorkspaceSettings() {
        return settings;
      },
    },
    render: () => states.push(controller.state),
  });
  await controller.load();
  assert.equal(controller.state, "ready");
  assert.deepEqual(controller.settings, settings);
  assert.deepEqual(states, ["loading", "ready"]);
});

test("workspace settings controller handles unavailable and failed host", async () => {
  const unavailable = createWorkspaceSettingsController();
  await unavailable.load();
  assert.equal(unavailable.state, "unavailable");
  const failed = createWorkspaceSettingsController({
    bridge: {
      async getWorkspaceSettings() {
        throw new Error("offline");
      },
    },
  });
  await failed.load();
  assert.equal(failed.state, "failed");
  assert.equal(failed.settings, null);
});
