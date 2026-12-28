import { element } from "../dom.mjs";

/**
 * Real image/video preview using a content-hash-only URL resolved by the
 * injected media adapter. Unsupported types or missing desktop bridge produce
 * no element rather than a fake placeholder image.
 */
export function mediaPreviewKind(mediaType) {
  if (
    ["image/png", "image/jpeg", "image/gif", "image/webp"].includes(mediaType)
  )
    return "img";
  if (["video/mp4", "video/webm"].includes(mediaType)) return "video";
  return null;
}

export function appendMediaPreview(
  parent,
  { document, copy, mediaType, contentHash, mediaUrl },
) {
  const kind = mediaPreviewKind(mediaType);
  const url = typeof mediaUrl === "function" ? mediaUrl(contentHash) : null;
  if (!kind || !url) return false;
  const node = element(document, kind);
  node.className = "asset-media-preview";
  node.src = url;
  node.setAttribute("data-media-kind", kind);
  if (kind === "img") {
    node.alt = copy("materials.previewAlt", { type: mediaType });
  } else {
    node.controls = true;
    node.preload = "metadata";
    node.setAttribute("playsinline", "");
    node.setAttribute(
      "aria-label",
      copy("materials.previewLabel", { type: mediaType }),
    );
  }
  parent.append(node);
  return true;
}
