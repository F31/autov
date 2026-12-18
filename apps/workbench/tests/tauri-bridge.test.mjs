import test from "node:test";
import assert from "node:assert/strict";
import { HostContractError, HostUnavailableError } from "../src/host-adapter.mjs";
import { HostRpcError, createTauriBridge } from "../src/tauri-bridge.mjs";

test("Tauri bridge maps list_projects to the tagged Host request envelope", async () => {
  const calls = [];
  const bridge = createTauriBridge(async (command, args) => {
    calls.push({ command, args });
    return {
      response: "projects",
      content: [{ project_id: "p1", name: "动态项目", head_revision_id: "r1", head_revision_number: 1 }]
    };
  }, { workspaceId: "ws-session" });
  const result = await bridge.listProjects({ actorId: "alice" });
  assert.equal(result.projects[0].name, "动态项目");
  assert.equal(calls.length, 1);
  assert.equal(calls[0].command, "host_request");
  assert.deepEqual(calls[0].args.request, {
    method: "list_projects",
    workspace_id: "ws-session",
    actor_id: "alice",
    states: [],
    drafts_only: false
  });
});

test("Tauri bridge maps list_editing_drafts and keeps actor scope", async () => {
  let observed;
  const bridge = createTauriBridge(async (_command, args) => {
    observed = args.request;
    return { response: "editing_drafts", content: [{ draft_id: "d1" }] };
  }, { workspaceId: "ws-session" });
  const drafts = await bridge.listEditingDrafts({ actorId: "alice", projectId: "p1" });
  assert.equal(drafts.length, 1);
  assert.equal(observed.method, "list_editing_drafts");
  assert.equal(observed.project_id, "p1");
  assert.equal(observed.actor_id, "alice");
});

test("Tauri bridge surfaces structured Host errors and never falls back to sample data", async () => {
  const bridge = createTauriBridge(async () => ({
    response: "error",
    content: { code: "Unauthorized", message: "permission denied", retryable: false, details: { reason: "actor" } }
  }), { workspaceId: "ws-session" });
  await assert.rejects(
    () => bridge.listProjects({ actorId: "alice" }),
    (error) => error instanceof HostRpcError && error.code === "Unauthorized" && error.details.reason === "actor"
  );
  assert.throws(() => createTauriBridge(async () => ({}), {}), HostContractError);
  assert.throws(() => createTauriBridge(null, { workspaceId: "ws-session" }), HostUnavailableError);
});

test("Tauri bridge rejects unexpected response variants", async () => {
  const bridge = createTauriBridge(async () => ({ response: "checks", content: [] }), { workspaceId: "ws-session" });
  await assert.rejects(() => bridge.listProjects({ actorId: "alice" }), HostContractError);
});
