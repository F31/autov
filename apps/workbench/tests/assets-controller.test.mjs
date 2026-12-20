import test from "node:test";
import assert from "node:assert/strict";
import { createAssetsController } from "../src/assets-controller.mjs";

test("assets controller searches, filters, loads references and attaches/detaches with purpose", async () => {
  let context = { projectId: "p1", generation: 1 };
  const searchArgs = [];
  const attachArgs = [];
  let references = [];
  const bridge = {
    async searchAssetLibrary({ projectId, query, includeUnavailable }) {
      searchArgs.push({ projectId, query, includeUnavailable });
      return [{ asset: { asset_id: "asset-1", content_hash: "hash-1" }, available: true }];
    },
    async listProjectAssets() { return references; },
    async attachAsset(args) {
      attachArgs.push({ kind: "attach", ...args });
      references = [{ reference: { asset_id: args.assetId, content_hash: args.contentHash, purpose: args.purpose }, available: true }];
    },
    async detachAsset(args) {
      attachArgs.push({ kind: "detach", ...args });
      references = [];
    }
  };
  let nonce = 0;
  const controller = createAssetsController({
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: (ctx, generation, projectId) =>
      ctx === context && ctx.generation === generation && ctx.projectId === projectId,
    requestNonce: () => `nonce-${++nonce}`
  });
  await controller.loadLibrary();
  assert.equal(controller.libraryState, "ready");
  assert.equal(controller.library[0].asset.asset_id, "asset-1");
  assert.deepEqual(searchArgs[0], { projectId: "p1", query: "", includeUnavailable: true });
  controller.setQuery("clip");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(searchArgs[1].query, "clip");
  controller.setAvailabilityFilter("available");
  controller.setScopeFilter("workspace");
  assert.equal(controller.availabilityFilter, "available");
  assert.equal(controller.scopeFilter, "workspace");
  controller.setPurpose("asset-1", "production");
  assert.equal(controller.purposes["asset-1"], "production");
  controller.clearFilters();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(controller.query, "");
  assert.equal(controller.availabilityFilter, "all");
  assert.equal(controller.scopeFilter, "all");
  const asset = { asset_id: "asset-1", content_hash: "hash-1" };
  await controller.toggleReference(asset, false, "production");
  assert.equal(attachArgs[0].kind, "attach");
  assert.equal(attachArgs[0].purpose, "production");
  assert.equal(attachArgs[0].requestKey, "workbench-asset-nonce-1");
  assert.equal(controller.actionState, "attached");
  assert.equal(controller.projectAssets.length, 1);
  await controller.toggleReference(asset, true, "production");
  assert.equal(attachArgs[1].kind, "detach");
  assert.equal(attachArgs[1].purpose, "production");
  assert.equal(controller.actionState, "detached");
  assert.equal(controller.projectAssets.length, 0);
  context = { projectId: "p2", generation: 2 };
  controller.reset();
  assert.equal(controller.library.length, 0);
  assert.equal(controller.libraryState, "idle");
  assert.deepEqual(controller.purposes, {});
  assert.equal(controller.actionState, "idle");
});
