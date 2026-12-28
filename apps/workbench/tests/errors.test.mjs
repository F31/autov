import test from "node:test";
import assert from "node:assert/strict";
import { errorMessageKey } from "../src/errors.mjs";

test("Host error reasons map to localized next-step keys", () => {
  assert.equal(
    errorMessageKey({ details: { reason: "export_head_changed" } }),
    "errors.exportHeadChanged",
  );
  assert.equal(
    errorMessageKey({ details: { reason: "empty_project" } }),
    "errors.emptyProject",
  );
  assert.equal(
    errorMessageKey({ details: { reason: "unadopted_drafts" } }),
    "errors.unadoptedDrafts",
  );
  assert.equal(
    errorMessageKey({ details: { reason: "asset_access_revoked" } }),
    "errors.assetRevoked",
  );
  assert.equal(
    errorMessageKey({ details: { reason: "check_stale" } }),
    "errors.checkStale",
  );
});

test("unknown or malformed Host errors use the generic localized next step", () => {
  assert.equal(
    errorMessageKey({ code: "revision_conflict" }),
    "errors.exportHeadChanged",
  );
  assert.equal(
    errorMessageKey({ code: "project_metadata_conflict" }),
    "errors.projectMetadataConflict",
  );
  assert.equal(
    errorMessageKey({ code: "unknown", details: { reason: "unexpected" } }),
    "errors.generic",
  );
  assert.equal(errorMessageKey(new Error("network")), "errors.generic");
  assert.equal(errorMessageKey(null), "errors.generic");
});
