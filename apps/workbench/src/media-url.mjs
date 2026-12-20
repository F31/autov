export const AUTOV_MEDIA_PROTOCOL = "autov-media";

export function isContentHash(value) {
  return typeof value === "string" && /^[0-9a-f]{64}$/.test(value);
}

/**
 * Resolve a managed blob content hash to the desktop's read-only media
 * protocol. No path is accepted and no URL is produced outside Tauri.
 */
export function createMediaUrl(convertFileSrc) {
  return (contentHash) => {
    if (typeof convertFileSrc !== "function" || !isContentHash(contentHash)) return null;
    return convertFileSrc(contentHash, AUTOV_MEDIA_PROTOCOL);
  };
}
