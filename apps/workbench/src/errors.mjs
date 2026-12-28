const REASON_KEYS = Object.freeze({
  export_head_changed: "errors.exportHeadChanged",
  empty_project: "errors.emptyProject",
  unadopted_drafts: "errors.unadoptedDrafts",
  asset_access_revoked: "errors.assetRevoked",
  check_stale: "errors.checkStale",
});

/** Maps HostRpcError details/code to a localized next-step message key. */
export function errorMessageKey(error) {
  const reason = error?.details?.reason;
  if (
    typeof reason === "string" &&
    Object.prototype.hasOwnProperty.call(REASON_KEYS, reason)
  ) {
    return REASON_KEYS[reason];
  }
  if (error?.code === "revision_conflict") return "errors.exportHeadChanged";
  if (error?.code === "project_metadata_conflict")
    return "errors.projectMetadataConflict";
  return "errors.generic";
}
