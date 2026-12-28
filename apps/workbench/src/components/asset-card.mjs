import { element } from "../dom.mjs";
import { appendMediaPreview } from "./media-preview.mjs";

export function assetVisualKind(mediaType) {
  const type = String(mediaType ?? "").toLowerCase();
  if (type.startsWith("image/")) return "image";
  if (type.startsWith("audio/")) return "audio";
  if (type.startsWith("video/")) return "video";
  if (type.startsWith("text/") || type === "application/x-subrip")
    return "caption";
  return "data";
}

/**
 * Asset library card. Asset facts, reference state and expanded detail are
 * injected; attach/detach and detail loading stay workbench callbacks.
 */
export function renderAssetCard({
  document,
  copy,
  markFocusable,
  statusMessage,
  entry,
  ownerName,
  purpose,
  attached,
  detailOpen,
  detailState,
  detail,
  thumbnail = null,
  mediaUrl,
  onPurposeChange,
  onToggleReference,
  onToggleDetail,
}) {
  const asset = entry.asset ?? {};
  const card = element(document, "article");
  const visualKind = assetVisualKind(asset.media_type);
  card.className = `asset-card asset-${visualKind}`;
  const visual = element(document, "div");
  const thumbnailUrl =
    thumbnail?.content_hash && typeof mediaUrl === "function"
      ? mediaUrl(thumbnail.content_hash)
      : null;
  visual.className = `asset-visual ${visualKind}${thumbnailUrl ? " has-thumbnail" : ""}`;
  if (thumbnailUrl) {
    const thumbnailImage = element(document, "img");
    thumbnailImage.className = "asset-thumbnail";
    thumbnailImage.src = thumbnailUrl;
    thumbnailImage.loading = "lazy";
    thumbnailImage.decoding = "async";
    thumbnailImage.alt = copy("materials.thumbnailAlt", {
      name: asset.original_name || asset.asset_id || "",
    });
    visual.append(thumbnailImage);
  } else {
    visual.setAttribute("aria-hidden", "true");
    visual.append(
      element(document, "span", copy(`materials.kind.${visualKind}`)),
    );
  }
  card.append(visual);
  const heading = element(
    document,
    "h3",
    asset.original_name || asset.asset_id || "",
  );
  heading.className = "asset-name";
  heading.setAttribute("aria-level", "2");
  card.append(heading);
  const meta = element(
    document,
    "p",
    copy("materials.meta", {
      type: asset.media_type ?? "",
      bytes: asset.byte_len ?? 0,
    }),
  );
  meta.className = "asset-meta";
  card.append(meta);
  const availability = element(
    document,
    "span",
    entry.available
      ? copy("materials.available")
      : copy("materials.unavailable"),
  );
  availability.className = `badge badge-${entry.available ? "ok" : "warn"} asset-availability`;
  card.append(availability);
  const scopeBadge = element(
    document,
    "span",
    copy(`materials.scope.${entry.access_scope?.kind ?? "workspace"}`),
  );
  scopeBadge.className = "badge badge-neutral asset-scope";
  card.append(scopeBadge);
  if (entry.access_scope?.kind === "project" && entry.owner_project_id) {
    const owner = element(
      document,
      "p",
      copy("materials.owner", {
        name: ownerName ?? entry.owner_project_id,
      }),
    );
    owner.className = "asset-owner";
    card.append(owner);
  }
  const purposeSelect = element(document, "select");
  purposeSelect.className = "field asset-purpose";
  purposeSelect.setAttribute("aria-label", copy("materials.purposeLabel"));
  for (const purposeKey of ["editing", "production"]) {
    const option = element(
      document,
      "option",
      copy(`materials.purpose.${purposeKey}`),
    );
    option.value = purposeKey;
    option.selected = purposeKey === purpose;
    purposeSelect.append(option);
  }
  purposeSelect.addEventListener("change", () =>
    onPurposeChange(purposeSelect.value),
  );
  card.append(purposeSelect);
  const actionButton = element(
    document,
    "button",
    attached ? copy("materials.detach") : copy("materials.attach"),
  );
  actionButton.type = "button";
  actionButton.className = "secondary asset-action";
  actionButton.disabled = !attached && !entry.available;
  actionButton.addEventListener("click", () =>
    onToggleReference(asset, attached, purpose),
  );
  card.append(actionButton);
  const detailButton = element(
    document,
    "button",
    copy(detailOpen ? "materials.hideDetails" : "materials.showDetails"),
  );
  detailButton.type = "button";
  detailButton.className = "quiet asset-detail";
  markFocusable(detailButton, `materials.detail.${asset.asset_id}`);
  detailButton.addEventListener("click", () => onToggleDetail(asset));
  card.append(detailButton);
  const tech = element(document, "details");
  tech.className = "checks-tech asset-tech";
  tech.append(element(document, "summary", copy("materials.techDetails")));
  tech.append(
    element(
      document,
      "p",
      copy("materials.identity", {
        id: asset.asset_id ?? "",
        version: String(asset.content_hash ?? "").slice(0, 12),
      }),
    ),
  );
  card.append(tech);
  if (detailOpen) {
    const detailNode = element(document, "div");
    detailNode.className = "delivery-detail";
    if (detailState === "loading") {
      detailNode.append(statusMessage(document, copy("status.loading")));
    } else if (detailState === "failed") {
      detailNode.append(
        statusMessage(document, copy("materials.detailFailed")),
      );
    } else if (detail) {
      const representations = detail.representations ?? [];
      const usages = detail.usages ?? [];
      const relations = detail.relations ?? [];
      detailNode.append(
        element(
          document,
          "p",
          copy("materials.representations", { count: representations.length }),
        ),
      );
      const previewedHashes = new Set();
      if (
        appendMediaPreview(detailNode, {
          document,
          copy,
          mediaType: asset.media_type,
          contentHash: asset.content_hash,
          mediaUrl,
        })
      ) {
        previewedHashes.add(asset.content_hash);
      }
      for (const representation of representations) {
        detailNode.append(
          element(
            document,
            "p",
            copy("materials.representationItem", {
              id: representation.representation_id ?? "",
              kind: representation.representation_kind ?? "",
              type: representation.media_type ?? "",
              hash: String(representation.content_hash ?? "").slice(0, 12),
            }),
          ),
        );
        if (
          !previewedHashes.has(representation.content_hash) &&
          appendMediaPreview(detailNode, {
            document,
            copy,
            mediaType: representation.media_type,
            contentHash: representation.content_hash,
            mediaUrl,
          })
        ) {
          previewedHashes.add(representation.content_hash);
        }
      }
      detailNode.append(
        element(
          document,
          "p",
          copy("materials.usages", { count: usages.length }),
        ),
      );
      for (const usage of usages) {
        detailNode.append(
          element(
            document,
            "p",
            copy("materials.usageItem", {
              id: usage.usage_id ?? "",
              purpose: usage.purpose ?? "",
              project: usage.project_id ?? "—",
              revision: usage.revision_id ?? "—",
            }),
          ),
        );
      }
      detailNode.append(
        element(
          document,
          "p",
          copy("materials.relations", { count: relations.length }),
        ),
      );
      for (const relation of relations) {
        detailNode.append(
          element(
            document,
            "p",
            copy("materials.relationItem", {
              id: relation.relation_id ?? "",
              kind: relation.relation_kind ?? "",
              target: relation.to_asset_id ?? "",
            }),
          ),
        );
      }
    }
    card.append(detailNode);
  }
  return card;
}
