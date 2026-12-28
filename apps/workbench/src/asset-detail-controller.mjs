/**
 * Asset detail state slice: loading/caching GetAsset content and guarding
 * against stale responses after the user switches or closes the card.
 */
export function createAssetDetailController({ bridge, render }) {
  let id = null;
  let data = null;
  let state = "idle";

  async function toggle(asset) {
    if (!bridge || !asset?.asset_id) return;
    if (id === asset.asset_id) {
      id = null;
      data = null;
      state = "idle";
      render();
      return;
    }
    id = asset.asset_id;
    data = null;
    state = "loading";
    render();
    try {
      const loaded = await bridge.getAsset({ assetId: asset.asset_id });
      if (id !== asset.asset_id) return;
      data = loaded;
      state = "ready";
    } catch {
      if (id === asset.asset_id) state = "failed";
    }
    render();
  }

  function reset() {
    id = null;
    data = null;
    state = "idle";
  }

  return {
    get id() {
      return id;
    },
    get data() {
      return data;
    },
    get state() {
      return state;
    },
    toggle,
    reset,
  };
}
