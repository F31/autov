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
      return [
        {
          asset: { asset_id: "asset-1", content_hash: "hash-1" },
          available: true,
        },
      ];
    },
    async listProjectAssets() {
      return references;
    },
    async attachAsset(args) {
      attachArgs.push({ kind: "attach", ...args });
      references = [
        {
          reference: {
            asset_id: args.assetId,
            content_hash: args.contentHash,
            purpose: args.purpose,
          },
          available: true,
        },
      ];
    },
    async detachAsset(args) {
      attachArgs.push({ kind: "detach", ...args });
      references = [];
    },
  };
  let nonce = 0;
  const controller = createAssetsController({
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: (ctx, generation, projectId) =>
      ctx === context &&
      ctx.generation === generation &&
      ctx.projectId === projectId,
    requestNonce: () => `nonce-${++nonce}`,
  });
  await controller.loadLibrary();
  assert.equal(controller.libraryState, "ready");
  assert.equal(controller.library[0].asset.asset_id, "asset-1");
  assert.deepEqual(searchArgs[0], {
    projectId: "p1",
    query: "",
    includeUnavailable: true,
  });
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

test("assets controller caches only real thumbnail representations from asset detail", async () => {
  const context = { projectId: "p1", generation: 1 };
  const assetCalls = [];
  const thumbnailHash = "b".repeat(64);
  const bridge = {
    async searchAssetLibrary() {
      return [
        {
          asset: {
            asset_id: "image-1",
            media_type: "image/png",
            content_hash: "a".repeat(64),
          },
          available: true,
        },
        {
          asset: {
            asset_id: "audio-1",
            media_type: "audio/mpeg",
            content_hash: "c".repeat(64),
          },
          available: true,
        },
        {
          asset: {
            asset_id: "image-no-thumb",
            media_type: "image/jpeg",
            content_hash: "d".repeat(64),
          },
          available: true,
        },
        {
          asset: {
            asset_id: "broken",
            media_type: "video/mp4",
            content_hash: "e".repeat(64),
          },
          available: true,
        },
      ];
    },
    async getAsset({ assetId }) {
      assetCalls.push(assetId);
      if (assetId === "broken") throw new Error("detail unavailable");
      if (assetId === "image-no-thumb") {
        return {
          representations: [
            {
              representation_kind: "original",
              content_hash: "d".repeat(64),
              media_type: "image/jpeg",
            },
          ],
        };
      }
      return {
        representations: [
          {
            representation_kind: "thumbnail",
            content_hash: thumbnailHash,
            media_type: "image/png",
          },
        ],
      };
    },
    async listProjectAssets() {
      return [];
    },
  };
  const controller = createAssetsController({
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: (ctx, generation, projectId) =>
      ctx === context &&
      ctx.generation === generation &&
      ctx.projectId === projectId,
    requestNonce: () => "nonce",
  });
  await controller.loadLibrary();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.deepEqual(assetCalls, ["image-1", "image-no-thumb", "broken"]);
  assert.deepEqual(controller.thumbnails, {
    "image-1": { content_hash: thumbnailHash, media_type: "image/png" },
  });
  controller.reset();
  assert.deepEqual(controller.thumbnails, {});
});
