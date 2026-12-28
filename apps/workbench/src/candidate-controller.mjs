import { syncInspectorDefaults } from "./inspector-defaults.mjs";
import { durationSeconds } from "./format.mjs";
import {
  requestAddImageLayer,
  requestAddAnimation,
  requestRemoveAnimation,
  requestSetPrimaryPlacement,
  requestAddRectLayer,
  requestAddScene,
  requestAddTextLayer,
  requestCommandsPreview,
  requestLayerOpacity,
  requestLayerTransform,
  requestSetLayerOverlayRole,
  requestSetLayerClipRect,
  requestRemoveLayer,
  requestRemoveScene,
  requestSceneDuration,
  requestSetLayerText,
  requestSetTrackItemSourceRange,
  requestSetTrackItemTiming,
  requestSetTrackFlags,
  requestAddTrack,
  requestRemoveTrack,
  requestAddTrackItem,
  requestRemoveTrackItem,
} from "./preview-requests.mjs";
import { inverseTimelineCommands } from "./history-commands.mjs";
import { errorMessageKey } from "./errors.mjs";

/**
 * Candidate editing state slice: edit buffers, preview lifecycle and adopt /
 * dismiss actions. Host bridge, context and post-adopt reload callbacks are
 * injected by the workbench.
 */
export function createCandidateController({
  bridge,
  actorId,
  render,
  getContext,
  isCurrentResponse,
  isProjectCurrent = null,
  requestNonce,
  copy,
  getNewLayerText,
  reloadProjects,
  afterAdopt,
  getComposition = null,
  loadHistory = null,
  saveHistory = null,
}) {
  let commandsJson = "";
  let preview = null;
  let previewKind = null;
  let state = "idle";
  let errorKey = null;
  let errorText = null;
  let text = "";
  let textTargetKey = null;
  let replacement = "";
  let duration = "";
  let durationSceneId = null;
  let opacity = "";
  let opacityLayerId = null;
  let transform = { x: "", y: "", scaleX: "", scaleY: "", rotation: "" };
  let transformLayerId = null;
  let overlayRole = "";
  let overlayRoleLayerId = null;
  let overlayClip = { x: "", y: "", width: "", height: "" };
  let overlayClipLayerId = null;
  let animationProperty = "opacity";
  let animationSeconds = "";
  let animationValue = "";
  let textSelectionStart = 0;
  let textSelectionEnd = 0;
  let clipStart = "";
  let clipDuration = "";
  let clipTimingKey = null;
  let clipTimingRevisionId = null;
  let clipTimingTrackId = null;
  let clipTimingItemId = null;
  let clipSourceStart = "";
  let clipSourceEnd = "";
  let clipTrackMuted = false;
  let clipTrackLocked = false;
  let lastPreviewHistory = null;
  let inspectorRevisionId = null;
  let undoStack = [];
  let redoStack = [];
  let historyAction = null;
  let historyHydratedProject = null;

  function syncDefaults({
    selectedLayer,
    selectedScene,
    selectedFixedDuration,
    selectedTextLayer,
    revisionId = null,
  }) {
    const revisionChanged = revisionId !== inspectorRevisionId;
    inspectorRevisionId = revisionId;
    const previousTextTargetKey = textTargetKey;
    const result = syncInspectorDefaults({
      selectedLayer,
      selectedScene,
      selectedFixedDuration,
      selectedTextLayer,
      candidateOpacityLayerId: opacityLayerId,
      candidateOpacity: opacity,
      candidateTransformLayerId: transformLayerId,
      candidateTransform: transform,
      candidateDurationSceneId: durationSceneId,
      candidateDuration: duration,
      candidateTextTargetKey: textTargetKey,
      candidateText: text,
      revisionChanged,
    });
    opacity = result.candidateOpacity;
    opacityLayerId = result.candidateOpacityLayerId;
    transform = result.candidateTransform;
    transformLayerId = result.candidateTransformLayerId;
    duration = result.candidateDuration;
    durationSceneId = result.candidateDurationSceneId;
    text = result.candidateText;
    textTargetKey = result.candidateTextTargetKey;
    if (textTargetKey !== previousTextTargetKey) {
      textSelectionStart = 0;
      textSelectionEnd = 0;
    }
    if (selectedLayer) {
      if (revisionChanged || overlayRoleLayerId !== selectedLayer.id) {
        overlayRole = selectedLayer.overlay_role ?? "";
        overlayRoleLayerId = selectedLayer.id;
      }
      if (revisionChanged || overlayClipLayerId !== selectedLayer.id) {
        const clip = selectedLayer.clip_rect ?? {};
        overlayClip = {
          x: clip.x === undefined ? "" : String(clip.x),
          y: clip.y === undefined ? "" : String(clip.y),
          width: clip.width === undefined ? "" : String(clip.width),
          height: clip.height === undefined ? "" : String(clip.height),
        };
        overlayClipLayerId = selectedLayer.id;
      }
    }
  }

  function clearError() {
    errorKey = null;
    errorText = null;
  }

  function recordError(error) {
    errorKey = errorMessageKey(error);
    const message =
      error && typeof error.message === "string" ? error.message.trim() : "";
    errorText = message !== "" ? message : null;
  }

  async function runPreview(buildRequest, kind) {
    const context = getContext();
    if (!context.projectId || !bridge || !context.revisionId) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    let request = null;
    lastPreviewHistory = null;
    clearError();
    try {
      request = buildRequest({ context, projectId });
      const result = await bridge.previewChange(request);
      if (!isCurrentResponse(context, startGeneration, projectId)) return;
      preview = result;
      previewKind = kind;
      state = "idle";
      clearError();
      lastPreviewHistory = {
        commands: request.commands,
        baseRevisionId: request.base_revision_id,
        inverse: inverseTimelineCommands(request.commands, getComposition?.()),
      };
    } catch (error) {
      if (isCurrentResponse(context, startGeneration, projectId)) {
        state = "failed";
        recordError(error);
      }
    }
    if (isCurrentResponse(context, startGeneration, projectId)) render();
  }

  function syncClipTiming(track, item, revisionId = null) {
    const key = track && item ? `${track.id}:${item.id}` : null;
    if (key === clipTimingKey && revisionId === clipTimingRevisionId) return;
    clipTimingKey = key;
    clipTimingRevisionId = revisionId;
    clipTimingTrackId = track?.id ?? null;
    clipTimingItemId = item?.id ?? null;
    clipStart = item ? String(durationSeconds(item.start)) : "";
    clipDuration = item ? String(durationSeconds(item.duration)) : "";
    clipSourceStart = item?.source_range
      ? String(durationSeconds(item.source_range.start))
      : "";
    clipSourceEnd = item?.source_range
      ? String(durationSeconds(item.source_range.end))
      : "";
    clipTrackMuted = track?.muted === true;
    clipTrackLocked = track?.locked === true;
  }

  function previewCandidate() {
    return runPreview(({ context, projectId }) => {
      const commands = JSON.parse(commandsJson);
      return requestCommandsPreview({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        commands,
      });
    }, "commands");
  }

  function previewTextRewrite(sceneId, layerId) {
    return runPreview(
      ({ context, projectId }) =>
        requestSetLayerText({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
          layerId,
          text,
        }),
      "text",
    );
  }

  function previewSceneDuration(scene) {
    if (scene?.duration?.kind !== "fixed" || !scene.duration.duration)
      return Promise.resolve();
    return runPreview(
      ({ context, projectId }) =>
        requestSceneDuration({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId: scene.id,
          seconds: duration,
          previous: scene.duration.duration,
        }),
      "scene-duration",
    );
  }

  function previewAddScene() {
    return runPreview(({ context, projectId }) => {
      const sceneId = `scene-${requestNonce()}`;
      const current = getComposition?.()?.primary_scene_track?.placement;
      const placement =
        current?.mode === "sequential"
          ? {
              mode: "sequential",
              ordered_refs: [...(current.ordered_refs ?? []), sceneId],
              constraints: current.constraints ?? [],
            }
          : null;
      return requestAddScene({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        sceneId,
        placement,
      });
    }, "add-scene");
  }

  function previewAddLayer(sceneId) {
    return runPreview(
      ({ context, projectId }) =>
        requestAddTextLayer({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
          layerId: `layer-${requestNonce()}`,
          text: getNewLayerText().trim() || copy("sceneList.defaultText"),
        }),
      "add-layer",
    );
  }

  function previewAddRectLayer(sceneId) {
    return runPreview(
      ({ context, projectId }) =>
        requestAddRectLayer({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
          layerId: `layer-${requestNonce()}`,
        }),
      "add-rect-layer",
    );
  }

  function previewAddImageLayer(sceneId, reference) {
    if (!reference) return Promise.resolve();
    return runPreview(
      ({ context, projectId }) =>
        requestAddImageLayer({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
          layerId: `layer-${requestNonce()}`,
          reference,
        }),
      "add-image-layer",
    );
  }

  function previewRemoveLayer(sceneId, layerId) {
    return runPreview(
      ({ context, projectId }) =>
        requestRemoveLayer({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
          layerId,
        }),
      "remove-layer",
    );
  }

  function previewRemoveScene(sceneId) {
    return runPreview(
      ({ context, projectId }) =>
        requestRemoveScene({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
        }),
      "remove-scene",
    );
  }

  function previewLayerOpacity(sceneId, layerId) {
    return runPreview(
      ({ context, projectId }) =>
        requestLayerOpacity({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
          layerId,
          opacity,
        }),
      "layer-opacity",
    );
  }

  function previewLayerTransform(sceneId, layerId) {
    return runPreview(
      ({ context, projectId }) =>
        requestLayerTransform({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
          layerId,
          candidate: transform,
        }),
      "layer-transform",
    );
  }

  function previewOverlayRole(sceneId, layerId) {
    return runPreview(
      ({ context, projectId }) =>
        requestSetLayerOverlayRole({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
          layerId,
          overlayRole,
        }),
      "overlay-role",
    );
  }

  function previewOverlayClip(sceneId, layerId) {
    const clip = Object.values(overlayClip).every(
      (value) => String(value).trim() === "",
    )
      ? null
      : overlayClip;
    return runPreview(
      ({ context, projectId }) =>
        requestSetLayerClipRect({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
          layerId,
          clip,
        }),
      "overlay-clip",
    );
  }

  function previewAddAnimation(sceneId, layer) {
    if (!layer?.id) return Promise.resolve();
    return runPreview(({ context, projectId }) => {
      const transform = layer.transform ?? {};
      const current =
        animationProperty === "opacity"
          ? (layer.opacity ?? 1)
          : animationProperty === "x"
            ? (transform.x ?? 0)
            : animationProperty === "y"
              ? (transform.y ?? 0)
              : animationProperty === "scale_x"
                ? (transform.scale_x ?? 1)
                : animationProperty === "scale_y"
                  ? (transform.scale_y ?? 1)
                  : (transform.rotation_deg ?? 0);
      return requestAddAnimation({
        actorId,
        projectId,
        baseRevisionId: context.revisionId,
        sceneId,
        layerId: layer.id,
        animationId: `animation-${requestNonce()}`,
        property: animationProperty,
        seconds: animationSeconds,
        value: animationValue,
        startValue: current,
      });
    }, "layer-animation");
  }

  function previewRemoveAnimation(sceneId, animationId) {
    if (typeof animationId !== "string" || animationId.length === 0)
      return Promise.resolve();
    return runPreview(
      ({ context, projectId }) =>
        requestRemoveAnimation({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          sceneId,
          animationId,
        }),
      "remove-animation",
    );
  }

  function previewMoveScene(sceneId, direction) {
    const placement = getComposition?.()?.primary_scene_track?.placement;
    if (!placement || placement.mode !== "sequential") return Promise.resolve();
    const ordered = [...(placement.ordered_refs ?? [])];
    const index = ordered.indexOf(sceneId);
    const target =
      index + (direction === "earlier" ? -1 : direction === "later" ? 1 : 0);
    if (index < 0 || target < 0 || target >= ordered.length || target === index)
      return Promise.resolve();
    [ordered[index], ordered[target]] = [ordered[target], ordered[index]];
    return runPreview(
      ({ context, projectId }) =>
        requestSetPrimaryPlacement({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          placement: {
            mode: "sequential",
            ordered_refs: ordered,
            constraints: placement.constraints ?? [],
          },
        }),
      "placement",
    );
  }

  function previewTrackItemTiming(trackId, item) {
    if (
      !item ||
      trackId !== clipTimingTrackId ||
      item.id !== clipTimingItemId
    ) {
      return Promise.resolve();
    }
    return runPreview(
      ({ context, projectId }) =>
        requestSetTrackItemTiming({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          trackId,
          itemId: item.id,
          startSeconds: clipStart,
          durationSeconds: clipDuration,
        }),
      "track-timing",
    );
  }

  function previewTrackItemSourceRange(trackId, item) {
    if (
      !item ||
      trackId !== clipTimingTrackId ||
      item.id !== clipTimingItemId
    ) {
      return Promise.resolve();
    }
    return runPreview(
      ({ context, projectId }) =>
        requestSetTrackItemSourceRange({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          trackId,
          itemId: item.id,
          startSeconds: clipSourceStart,
          endSeconds: clipSourceEnd,
        }),
      "track-source-range",
    );
  }

  function previewTrackFlags(trackId) {
    if (!trackId || trackId !== clipTimingTrackId) return Promise.resolve();
    return runPreview(
      ({ context, projectId }) =>
        requestSetTrackFlags({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          trackId,
          muted: clipTrackMuted,
          locked: clipTrackLocked,
        }),
      "track-flags",
    );
  }

  function previewAddTrack(kind) {
    if (!["audio", "caption"].includes(kind)) return Promise.resolve();
    const tracks = getComposition?.()?.tracks ?? [];
    const zOrder =
      tracks.reduce((highest, track) => {
        const value = Number.isInteger(track.z_order) ? track.z_order : 0;
        return Math.max(highest, value);
      }, 0) + 1;
    const track = {
      id: `track-${requestNonce()}`,
      kind,
      z_order: zOrder,
      muted: false,
      locked: false,
      items: [],
    };
    return runPreview(
      ({ context, projectId }) =>
        requestAddTrack({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          track,
        }),
      "add-track",
    );
  }

  function previewRemoveTrack(trackId) {
    if (!trackId) return Promise.resolve();
    return runPreview(
      ({ context, projectId }) =>
        requestRemoveTrack({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          trackId,
        }),
      "remove-track",
    );
  }

  function previewBindTrackItem(trackId, asset) {
    if (!trackId || !asset?.asset_id || !asset?.content_hash)
      return Promise.resolve();
    const item = {
      id: `clip-${requestNonce()}`,
      source: {
        kind: "asset",
        asset: { asset_id: asset.asset_id, content_hash: asset.content_hash },
      },
      start: { ticks: 0, timebase_num: 1, timebase_den: 1000 },
      duration: { ticks: 5000, timebase_num: 1, timebase_den: 1000 },
      source_range: null,
    };
    return runPreview(
      ({ context, projectId }) =>
        requestAddTrackItem({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          trackId,
          item,
        }),
      "add-track-item",
    );
  }

  function previewRemoveTrackItem(trackId, itemId) {
    if (!trackId || !itemId) return Promise.resolve();
    return runPreview(
      ({ context, projectId }) =>
        requestRemoveTrackItem({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          trackId,
          itemId,
        }),
      "remove-track-item",
    );
  }

  function replaceInspectorSelection(input) {
    const start = Number.isInteger(input?.selectionStart)
      ? input.selectionStart
      : 0;
    const end = Number.isInteger(input?.selectionEnd) ? input.selectionEnd : 0;
    if (end <= start || replacement.length === 0) return;
    text = text.slice(0, start) + replacement + text.slice(end);
    replacement = "";
    render();
  }

  function setTextSelection(start, end) {
    const boundedStart = Math.max(
      0,
      Math.min(text.length, Number.isInteger(start) ? start : 0),
    );
    const boundedEnd = Math.max(
      boundedStart,
      Math.min(text.length, Number.isInteger(end) ? end : boundedStart),
    );
    textSelectionStart = boundedStart;
    textSelectionEnd = boundedEnd;
  }

  function replaceTextRange(start, end, value) {
    const boundedStart = Math.max(
      0,
      Math.min(text.length, Number.isInteger(start) ? start : 0),
    );
    const boundedEnd = Math.max(
      boundedStart,
      Math.min(text.length, Number.isInteger(end) ? end : boundedStart),
    );
    text =
      text.slice(0, boundedStart) +
      String(value ?? "") +
      text.slice(boundedEnd);
    textSelectionStart = boundedStart + String(value ?? "").length;
    textSelectionEnd = textSelectionStart;
    render();
  }

  async function adoptCandidate() {
    const context = getContext();
    if (!context.projectId || !bridge || !preview) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    const candidate = preview;
    const action = historyAction;
    const historyRecord = lastPreviewHistory;
    const isCurrentWrite = (current, generation, project) =>
      (isProjectCurrent ?? isCurrentResponse)(current, generation, project);
    state = "adopting";
    clearError();
    render();
    try {
      const adopted = await bridge.adoptProposal({
        actorId,
        projectId,
        proposalId: candidate.proposal_id,
        expectedBaseRevisionId: candidate.base_revision_id,
        expectedInputDrafts: candidate.input_drafts ?? [],
        idempotencyKey: `workbench-adopt-${requestNonce()}`,
      });
      if (!isCurrentWrite(context, startGeneration, projectId)) return;
      if (adopted?.unchanged !== true) {
        if (action === "undo" && undoStack.length > 0) {
          const entry = undoStack.pop();
          entry.afterRevisionId = adopted?.revision?.revision_id ?? null;
          redoStack.push(entry);
        } else if (action === "redo" && redoStack.length > 0) {
          const entry = redoStack.pop();
          entry.afterRevisionId = adopted?.revision?.revision_id ?? null;
          undoStack.push(entry);
        } else if (action === null && historyRecord?.inverse) {
          undoStack.push({
            undo: historyRecord.inverse,
            redo: historyRecord.commands,
            afterRevisionId: adopted?.revision?.revision_id ?? null,
          });
          redoStack = [];
        } else if (action === null) {
          undoStack = [];
          redoStack = [];
        }
        if (action === "undo" || action === "redo") {
          const adoptedRevisionId = adopted?.revision?.revision_id ?? null;
          if (undoStack.length > 0)
            undoStack[undoStack.length - 1].afterRevisionId = adoptedRevisionId;
          if (redoStack.length > 0)
            redoStack[redoStack.length - 1].afterRevisionId = adoptedRevisionId;
        }
      }
      historyAction = null;
      lastPreviewHistory = null;
      preview = null;
      state = "adopted";
      clearError();
      persistHistory();
      await reloadProjects();
      afterAdopt();
    } catch (error) {
      if (isCurrentWrite(context, startGeneration, projectId)) {
        state = "failed";
        recordError(error);
      }
      historyAction = null;
      lastPreviewHistory = null;
    }
    if (isCurrentWrite(context, startGeneration, projectId)) render();
    return state === "adopted";
  }

  async function undoLast() {
    if (!canUndo()) return false;
    historyAction = "undo";
    await runPreview(
      ({ context, projectId }) =>
        requestCommandsPreview({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          commands: undoStack[undoStack.length - 1].undo,
        }),
      "history-undo",
    );
    if (!preview || previewKind !== "history-undo") {
      historyAction = null;
      return false;
    }
    return await adoptCandidate();
  }

  async function redoLast() {
    if (!canRedo()) return false;
    historyAction = "redo";
    await runPreview(
      ({ context, projectId }) =>
        requestCommandsPreview({
          actorId,
          projectId,
          baseRevisionId: context.revisionId,
          commands: redoStack[redoStack.length - 1].redo,
        }),
      "history-redo",
    );
    if (!preview || previewKind !== "history-redo") {
      historyAction = null;
      return false;
    }
    return await adoptCandidate();
  }

  function historyMatches(stack) {
    const entry = stack[stack.length - 1];
    if (!entry) return false;
    if (!entry.afterRevisionId) return true;
    return getContext().revisionId === entry.afterRevisionId;
  }

  function persistHistory() {
    const context = getContext();
    if (!context.projectId || typeof saveHistory !== "function") return;
    saveHistory(context.projectId, { undo: undoStack, redo: redoStack });
  }

  function hydrateHistory(projectId, revisionId) {
    if (!projectId || historyHydratedProject === projectId) return;
    historyHydratedProject = projectId;
    if (typeof loadHistory !== "function" || !revisionId) return;
    const saved = loadHistory(projectId);
    if (!saved) return;
    const undo = Array.isArray(saved.undo) ? saved.undo : [];
    const redo = Array.isArray(saved.redo) ? saved.redo : [];
    const topMatches = (stack) =>
      stack.length === 0 ||
      stack[stack.length - 1].afterRevisionId === revisionId;
    if (!topMatches(undo) || !topMatches(redo)) {
      if (typeof saveHistory === "function")
        saveHistory(projectId, { undo: [], redo: [] });
      return;
    }
    undoStack = undo;
    redoStack = redo;
  }

  function canUndo() {
    return (
      undoStack.length > 0 &&
      !preview &&
      state !== "adopting" &&
      historyMatches(undoStack)
    );
  }

  function canRedo() {
    return (
      redoStack.length > 0 &&
      !preview &&
      state !== "adopting" &&
      historyMatches(redoStack)
    );
  }

  async function dismissCandidate() {
    const context = getContext();
    if (!context.projectId || !bridge || !preview) return;
    const projectId = context.projectId;
    const startGeneration = context.generation;
    const isCurrentWrite = (current, generation, project) =>
      (isProjectCurrent ?? isCurrentResponse)(current, generation, project);
    clearError();
    try {
      await bridge.dismissProposal({
        actorId,
        projectId,
        proposalId: preview.proposal_id,
      });
      if (!isCurrentWrite(context, startGeneration, projectId)) return;
      preview = null;
      state = "dismissed";
      clearError();
    } catch (error) {
      if (isCurrentWrite(context, startGeneration, projectId)) {
        state = "failed";
        recordError(error);
      }
    }
    if (isCurrentWrite(context, startGeneration, projectId)) render();
  }

  function resetForProjectSwitch() {
    commandsJson = "";
    preview = null;
    state = "idle";
    clipTimingKey = null;
    clipTimingRevisionId = null;
    clipTimingTrackId = null;
    clipTimingItemId = null;
    clipStart = "";
    clipDuration = "";
    clipSourceStart = "";
    clipSourceEnd = "";
    clipTrackMuted = false;
    clipTrackLocked = false;
    lastPreviewHistory = null;
    inspectorRevisionId = null;
    undoStack = [];
    redoStack = [];
    historyAction = null;
    historyHydratedProject = null;
    clearError();
  }

  return {
    get commandsJson() {
      return commandsJson;
    },
    get preview() {
      return preview;
    },
    get previewCommands() {
      return lastPreviewHistory?.commands ?? [];
    },
    get previewKind() {
      return previewKind;
    },
    get state() {
      return state;
    },
    get errorKey() {
      return errorKey;
    },
    get errorText() {
      return errorText;
    },
    get text() {
      return text;
    },
    get replacement() {
      return replacement;
    },
    get duration() {
      return duration;
    },
    get opacity() {
      return opacity;
    },
    get transform() {
      return transform;
    },
    get overlayRole() {
      return overlayRole;
    },
    get overlayClip() {
      return overlayClip;
    },
    get animationProperty() {
      return animationProperty;
    },
    get animationSeconds() {
      return animationSeconds;
    },
    get animationValue() {
      return animationValue;
    },
    get textSelectionStart() {
      return textSelectionStart;
    },
    get textSelectionEnd() {
      return textSelectionEnd;
    },
    get clipStart() {
      return clipStart;
    },
    get clipDuration() {
      return clipDuration;
    },
    get clipSourceStart() {
      return clipSourceStart;
    },
    get clipSourceEnd() {
      return clipSourceEnd;
    },
    get clipTrackMuted() {
      return clipTrackMuted;
    },
    get clipTrackLocked() {
      return clipTrackLocked;
    },
    get canUndo() {
      return canUndo();
    },
    get canRedo() {
      return canRedo();
    },
    setCommandsJson(value) {
      commandsJson = value;
    },
    setText(value) {
      text = value;
    },
    setReplacement(value) {
      replacement = value;
    },
    setDuration(value) {
      duration = value;
    },
    setOpacity(value) {
      opacity = value;
    },
    setTransformField(field, value) {
      transform[field] = value;
    },
    setOverlayRole(value) {
      overlayRole = value;
    },
    setOverlayClipField(field, value) {
      overlayClip[field] = value;
    },
    setAnimationProperty(value) {
      animationProperty = value;
    },
    setAnimationSeconds(value) {
      animationSeconds = value;
    },
    setAnimationValue(value) {
      animationValue = value;
    },
    setClipStart(value) {
      clipStart = value;
    },
    setClipDuration(value) {
      clipDuration = value;
    },
    setClipSourceStart(value) {
      clipSourceStart = value;
    },
    setClipSourceEnd(value) {
      clipSourceEnd = value;
    },
    setClipTrackMuted(value) {
      clipTrackMuted = Boolean(value);
    },
    setClipTrackLocked(value) {
      clipTrackLocked = Boolean(value);
    },
    setTextSelection,
    syncDefaults,
    previewCandidate,
    previewTextRewrite,
    previewSceneDuration,
    previewAddScene,
    previewAddLayer,
    previewAddRectLayer,
    previewAddImageLayer,
    previewRemoveLayer,
    previewRemoveScene,
    previewLayerOpacity,
    previewLayerTransform,
    previewOverlayRole,
    previewOverlayClip,
    previewAddAnimation,
    previewRemoveAnimation,
    previewMoveScene,
    previewTrackItemTiming,
    previewTrackItemSourceRange,
    previewTrackFlags,
    previewAddTrack,
    previewRemoveTrack,
    previewBindTrackItem,
    previewRemoveTrackItem,
    syncClipTiming,
    replaceInspectorSelection,
    replaceTextRange,
    adoptCandidate,
    undoLast,
    redoLast,
    hydrateHistory,
    dismissCandidate,
    resetForProjectSwitch,
  };
}
