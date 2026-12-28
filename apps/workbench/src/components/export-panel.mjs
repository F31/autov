import { element } from "../dom.mjs";

export function countUnsupportedRenderTracks(tracks = []) {
  return (tracks ?? []).filter(
    (track) =>
      (track.items?.length ?? 0) > 0 &&
      !(track.kind === "audio" && track.muted),
  ).length;
}

/** Export preflight panel: prepare/continue actions remain Host callbacks. */
export function appendExportPanel(
  parent,
  {
    document,
    copy,
    markFocusable,
    statusMessage,
    prepared,
    bound,
    trackCount = 0,
    onPrepare,
    onReviewDrafts,
    onContinue,
  },
) {
  const exportButton = element(document, "button", copy("export.prepare"));
  exportButton.className = "primary";
  markFocusable(exportButton, "export.prepare");
  exportButton.type = "button";
  exportButton.addEventListener("click", () => onPrepare());
  parent.append(element(document, "h3", copy("export.label")), exportButton);
  if (trackCount > 0) {
    parent.append(
      statusMessage(
        document,
        copy("export.trackRendererUnsupported", { count: trackCount }),
      ),
    );
  }
  if (prepared) {
    parent.append(
      element(
        document,
        "p",
        copy("export.summary", {
          number: prepared.head_revision_number ?? "—",
          scenes: prepared.scene_count ?? 0,
          seconds: ((prepared.duration_ms ?? 0) / 1000).toFixed(1),
        }),
      ),
    );
    if (prepared.empty) {
      parent.append(statusMessage(document, copy("export.empty")));
    }
    if (prepared.draft_count > 0) {
      parent.append(
        statusMessage(
          document,
          copy("export.draftWarning", { count: prepared.draft_count }),
        ),
      );
      const reviewDrafts = element(
        document,
        "button",
        copy("export.reviewDrafts"),
      );
      reviewDrafts.type = "button";
      reviewDrafts.addEventListener("click", () => onReviewDrafts());
      parent.append(reviewDrafts);
    }
    const continueButton = element(
      document,
      "button",
      copy("export.continueAdopted"),
    );
    continueButton.className = "primary";
    markFocusable(continueButton, "export.continue");
    continueButton.type = "button";
    continueButton.addEventListener("click", () => onContinue());
    parent.append(continueButton);
  }
  if (bound) {
    parent.append(
      statusMessage(
        document,
        copy("export.bound", { number: bound.revision_number }),
      ),
    );
    parent.append(
      element(
        document,
        "p",
        copy("export.boundMeta", {
          count: (bound.ignored_draft_ids ?? []).length,
        }),
      ),
    );
  }
}
