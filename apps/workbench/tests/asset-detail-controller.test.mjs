import test from "node:test";
import assert from "node:assert/strict";
import { createAssetDetailController } from "../src/asset-detail-controller.mjs";

test("asset detail controller toggles, caches and ignores stale responses", async () => {
  let renders = 0;
  const pending = [];
  const bridge = {
    getAsset({ assetId }) {
      return new Promise((resolve, reject) =>
        pending.push({ assetId, resolve, reject }),
      );
    },
  };
  const controller = createAssetDetailController({
    bridge,
    render: () => {
      renders += 1;
    },
  });
  assert.equal(controller.state, "idle");
  assert.equal(controller.id, null);
  const first = controller.toggle({ asset_id: "asset-a" });
  assert.equal(controller.id, "asset-a");
  assert.equal(controller.state, "loading");
  assert.equal(renders, 1);
  pending
    .shift()
    .resolve({ asset: { asset_id: "asset-a" }, representations: [] });
  await first;
  assert.equal(controller.state, "ready");
  assert.equal(controller.data.representations.length, 0);
  assert.equal(renders, 2);
  await controller.toggle({ asset_id: "asset-a" });
  assert.equal(controller.id, null);
  assert.equal(controller.state, "idle");
  assert.equal(renders, 3);

  const stale = controller.toggle({ asset_id: "asset-a" });
  const current = controller.toggle({ asset_id: "asset-b" });
  assert.equal(controller.id, "asset-b");
  pending.shift().resolve({ asset: { asset_id: "asset-a" } });
  await stale;
  assert.equal(controller.id, "asset-b");
  assert.equal(controller.state, "loading");
  assert.equal(controller.data, null);
  pending
    .shift()
    .resolve({ asset: { asset_id: "asset-b" }, representations: ["rep-b"] });
  await current;
  assert.equal(controller.state, "ready");
  assert.equal(controller.data.representations[0], "rep-b");
  controller.reset();
  assert.equal(controller.id, null);
  assert.equal(controller.state, "idle");
});
