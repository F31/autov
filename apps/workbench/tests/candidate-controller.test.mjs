import test from "node:test";
import assert from "node:assert/strict";
import { createCandidateController } from "../src/candidate-controller.mjs";
import {
  readEditHistory,
  rememberEditHistory,
} from "../src/edit-history-session.mjs";

test("candidate controller previews, adopts, dismisses and syncs editable defaults", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const calls = [];
  let nonce = 0;
  let reloads = 0;
  let afterAdopts = 0;
  const bridge = {
    async previewChange(request) {
      calls.push({ kind: "preview", ...request });
      return {
        proposal_id: `prop-${calls.length}`,
        base_revision_id: "r7",
        changed_objects: [{}],
        input_drafts: [],
      };
    },
    async adoptProposal(args) {
      calls.push({ kind: "adopt", ...args });
    },
    async dismissProposal(args) {
      calls.push({ kind: "dismiss", ...args });
    },
  };
  const controller = createCandidateController({
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: (ctx, generation, projectId) =>
      ctx === context &&
      ctx.generation === generation &&
      ctx.projectId === projectId,
    requestNonce: () => `nonce-${++nonce}`,
    copy: (key) => `[${key}]`,
    getNewLayerText: () => "Hello layer",
    reloadProjects: async () => {
      reloads += 1;
    },
    afterAdopt: () => {
      afterAdopts += 1;
    },
  });
  const layer = {
    id: "layer-1",
    opacity: 0.5,
    transform: { x: 3, y: 4, scale_x: 1, scale_y: 2, rotation_deg: 10 },
    content: { kind: "text", text: "Old text" },
  };
  controller.syncDefaults({
    selectedLayer: layer,
    selectedScene: { id: "scene-1" },
    selectedFixedDuration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
    selectedTextLayer: layer,
  });
  assert.equal(controller.opacity, "0.5");
  assert.equal(controller.transform.x, "3");
  assert.equal(controller.duration, "5");
  assert.equal(controller.text, "Old text");
  controller.setOpacity("0.8");
  controller.syncDefaults({
    selectedLayer: layer,
    selectedScene: { id: "scene-1" },
    selectedFixedDuration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
    selectedTextLayer: layer,
  });
  assert.equal(controller.opacity, "0.8");
  controller.setText("Candidate text");
  await controller.previewTextRewrite("scene-1", "layer-1");
  assert.equal(controller.previewKind, "text");
  assert.equal(calls[0].commands[0].command, "set_layer_text");
  assert.equal(calls[0].commands[0].text, "Candidate text");
  await controller.adoptCandidate();
  assert.equal(controller.state, "adopted");
  assert.equal(controller.preview, null);
  assert.equal(calls[1].kind, "adopt");
  assert.equal(calls[1].expectedBaseRevisionId, "r7");
  assert.equal(calls[1].idempotencyKey, "workbench-adopt-nonce-1");
  assert.equal(reloads, 1);
  assert.equal(afterAdopts, 1);
  await controller.previewAddLayer("scene-1");
  assert.equal(calls[2].commands[0].layer.content.text, "Hello layer");
  await controller.dismissCandidate();
  assert.equal(controller.state, "dismissed");
  assert.equal(controller.preview, null);
  assert.equal(calls[3].kind, "dismiss");
  controller.setText("Hello world");
  controller.setReplacement("X");
  controller.replaceInspectorSelection({ selectionStart: 0, selectionEnd: 5 });
  assert.equal(controller.text, "X world");
  assert.equal(controller.replacement, "");
  controller.setCommandsJson("[]");
  controller.resetForProjectSwitch();
  assert.equal(controller.commandsJson, "");
  assert.equal(controller.state, "idle");
  assert.equal(controller.preview, null);
});

test("candidate controller fails preview on invalid opacity and reports failure state", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const controller = createCandidateController({
    bridge: {
      async previewChange() {
        return { proposal_id: "should-not-run" };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "nonce",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
  });
  controller.setOpacity("2");
  await controller.previewLayerOpacity("scene-1", "layer-1");
  assert.equal(controller.state, "failed");
  assert.equal(controller.preview, null);
});

test("candidate controller tracks text selection and replaces only the bound range", () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const controller = createCandidateController({
    bridge: {},
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
  });
  controller.setText("Hello wonderful world");
  controller.setTextSelection(6, 15);
  assert.equal(controller.textSelectionStart, 6);
  assert.equal(controller.textSelectionEnd, 15);
  controller.replaceTextRange(6, 15, "great");
  assert.equal(controller.text, "Hello great world");
  assert.equal(controller.textSelectionStart, 11);
  assert.equal(controller.textSelectionEnd, 11);
  controller.setTextSelection(-5, 999);
  assert.equal(controller.textSelectionStart, 0);
  assert.equal(controller.textSelectionEnd, "Hello great world".length);
});

test("candidate controller previews moving a scene in sequential placement with constraints preserved", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  let request = null;
  const constraint = {
    kind: "gap",
    after_scene: "scene-a",
    duration: { ticks: 1, timebase_num: 1, timebase_den: 1 },
  };
  const composition = {
    primary_scene_track: {
      placement: {
        mode: "sequential",
        ordered_refs: ["scene-a", "scene-b", "scene-c"],
        constraints: [constraint],
      },
    },
  };
  const controller = createCandidateController({
    bridge: {
      async previewChange(payload) {
        request = payload;
        return {
          proposal_id: "prop-1",
          base_revision_id: "r7",
          changed_objects: [{ id: "placement" }],
          input_drafts: [],
        };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
    getComposition: () => composition,
  });
  await controller.previewMoveScene("scene-b", "earlier");
  assert.equal(request.commands[0].command, "set_primary_placement");
  assert.deepEqual(request.commands[0].placement.ordered_refs, [
    "scene-b",
    "scene-a",
    "scene-c",
  ]);
  assert.deepEqual(request.commands[0].placement.constraints, [constraint]);
  assert.equal(controller.previewKind, "placement");
  assert.equal(controller.state, "idle");
});

test("candidate controller previewAddScene appends the new scene to sequential placement in the same preview", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  let request = null;
  const constraint = {
    kind: "gap",
    after_scene: "scene-a",
    duration: { ticks: 1, timebase_num: 1, timebase_den: 1 },
  };
  const composition = {
    primary_scene_track: {
      placement: {
        mode: "sequential",
        ordered_refs: ["scene-a"],
        constraints: [constraint],
      },
    },
  };
  const controller = createCandidateController({
    bridge: {
      async previewChange(payload) {
        request = payload;
        return {
          proposal_id: "prop-1",
          base_revision_id: "r7",
          changed_objects: [{ id: "new" }],
          input_drafts: [],
        };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "new",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
    getComposition: () => composition,
  });
  await controller.previewAddScene();
  assert.equal(request.commands[0].command, "add_scene");
  assert.equal(request.commands[0].scene_id, "scene-new");
  assert.equal(request.commands[1].command, "set_primary_placement");
  assert.deepEqual(request.commands[1].placement.ordered_refs, [
    "scene-a",
    "scene-new",
  ]);
  assert.deepEqual(request.commands[1].placement.constraints, [constraint]);
});

test("candidate adopt receipt survives a selection-driven generation change when project is current", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  let afterAdopt = 0;
  const controller = createCandidateController({
    bridge: {
      async previewChange() {
        return {
          proposal_id: "prop-1",
          base_revision_id: "r7",
          changed_objects: [{}],
          input_drafts: [],
        };
      },
      async adoptProposal() {},
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: (ctx, generation, projectId) =>
      ctx === context &&
      generation === context.generation &&
      projectId === context.projectId,
    isProjectCurrent: (_snapshot, _generation, projectId) =>
      context.projectId === projectId,
    requestNonce: () => "n",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {
      afterAdopt += 1;
    },
  });
  controller.setText("x");
  await controller.previewTextRewrite("scene-1", "layer-1");
  const pending = controller.adoptCandidate();
  context.generation += 1;
  await pending;
  assert.equal(controller.state, "adopted");
  assert.equal(controller.preview, null);
  assert.equal(afterAdopt, 1);
});

test("candidate controller edits clip timing defaults and previews the selected track item", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const requests = [];
  const controller = createCandidateController({
    bridge: {
      async previewChange(request) {
        requests.push(request);
        return {
          proposal_id: "prop-1",
          base_revision_id: "r7",
          changed_objects: [{ id: "track-item" }],
          input_drafts: [],
        };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
  });
  const track = { id: "audio-1" };
  const item = {
    id: "clip-1",
    start: { ticks: 1, timebase_num: 1, timebase_den: 1 },
    duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
  };
  controller.syncClipTiming(track, item);
  assert.equal(controller.clipStart, "1");
  assert.equal(controller.clipDuration, "2");
  controller.setClipStart("1.5");
  controller.setClipDuration("2.25");
  controller.syncClipTiming(track, item);
  assert.equal(controller.clipStart, "1.5");
  assert.equal(controller.clipDuration, "2.25");
  await controller.previewTrackItemTiming("audio-1", item);
  assert.equal(requests.length, 1);
  assert.equal(requests[0].commands[0].command, "set_track_item_timing");
  assert.deepEqual(requests[0].commands[0].start, {
    ticks: 1500,
    timebase_num: 1,
    timebase_den: 1000,
  });
  assert.deepEqual(requests[0].commands[0].duration, {
    ticks: 2250,
    timebase_num: 1,
    timebase_den: 1000,
  });
  assert.equal(controller.previewKind, "track-timing");
  await controller.previewTrackItemTiming("another-track", item);
  assert.equal(requests.length, 1);
  controller.syncClipTiming(
    { id: "audio-1" },
    {
      id: "clip-2",
      start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
      duration: { ticks: 4, timebase_num: 1, timebase_den: 1 },
    },
  );
  assert.equal(controller.clipStart, "0");
  assert.equal(controller.clipDuration, "4");
});

test("candidate controller edits clip source range and previews set_track_item_source_range", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const requests = [];
  const controller = createCandidateController({
    bridge: {
      async previewChange(request) {
        requests.push(request);
        return {
          proposal_id: "prop-1",
          base_revision_id: "r7",
          changed_objects: [{ id: "track-item" }],
          input_drafts: [],
        };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
  });
  const item = {
    id: "clip-1",
    start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
    duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
    source_range: {
      start: { ticks: 500, timebase_num: 1, timebase_den: 1000 },
      end: { ticks: 2000, timebase_num: 1, timebase_den: 1000 },
    },
  };
  controller.syncClipTiming({ id: "audio-1" }, item);
  assert.equal(controller.clipSourceStart, "0.5");
  assert.equal(controller.clipSourceEnd, "2");
  controller.setClipSourceStart("0.25");
  controller.setClipSourceEnd("1.75");
  await controller.previewTrackItemSourceRange("audio-1", item);
  assert.equal(requests.length, 1);
  assert.equal(requests[0].commands[0].command, "set_track_item_source_range");
  assert.deepEqual(requests[0].commands[0].source_range, {
    start: { ticks: 250, timebase_num: 1, timebase_den: 1000 },
    end: { ticks: 1750, timebase_num: 1, timebase_den: 1000 },
  });
  assert.equal(controller.previewKind, "track-source-range");
  controller.setClipSourceStart("");
  controller.setClipSourceEnd("");
  await controller.previewTrackItemSourceRange("audio-1", item);
  assert.equal(requests[1].commands[0].source_range, null);
});

test("candidate controller previews real track flags from the selected clip track", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const requests = [];
  const controller = createCandidateController({
    bridge: {
      async previewChange(request) {
        requests.push(request);
        return {
          proposal_id: "prop-1",
          base_revision_id: "r7",
          changed_objects: [{ id: "track-1" }],
          input_drafts: [],
        };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
  });
  const track = { id: "audio-1", muted: false, locked: false };
  const item = {
    id: "clip-1",
    start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
    duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
  };
  controller.syncClipTiming(track, item);
  assert.equal(controller.clipTrackMuted, false);
  assert.equal(controller.clipTrackLocked, false);
  controller.setClipTrackMuted(true);
  controller.setClipTrackLocked(true);
  await controller.previewTrackFlags("audio-1");
  assert.equal(requests.length, 1);
  assert.deepEqual(requests[0].commands[0], {
    command: "set_track_flags",
    track_id: "audio-1",
    muted: true,
    locked: true,
  });
  assert.equal(controller.previewKind, "track-flags");
  await controller.previewTrackFlags("other-track");
  assert.equal(requests.length, 1);
});

test("candidate controller previews adding an empty track and removing an existing track", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const requests = [];
  const controller = createCandidateController({
    bridge: {
      async previewChange(request) {
        requests.push(request);
        return {
          proposal_id: `prop-${requests.length}`,
          base_revision_id: "r7",
          changed_objects: [{}],
          input_drafts: [],
        };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
    getComposition: () => ({
      tracks: [
        {
          id: "audio-old",
          kind: "audio",
          z_order: 2,
          muted: false,
          locked: false,
          items: [],
        },
      ],
    }),
  });
  await controller.previewAddTrack("caption");
  assert.deepEqual(requests[0].commands[0], {
    command: "add_track",
    track: {
      id: "track-n1",
      kind: "caption",
      z_order: 3,
      muted: false,
      locked: false,
      items: [],
    },
  });
  assert.equal(controller.previewKind, "add-track");
  await controller.previewAddTrack("overlay");
  assert.equal(requests.length, 1);
  await controller.previewRemoveTrack("audio-old");
  assert.deepEqual(requests[1].commands[0], {
    command: "remove_track",
    track_id: "audio-old",
  });
  assert.equal(controller.previewKind, "remove-track");
});

test("candidate controller binds an asset to a track as a default five-second clip", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const requests = [];
  const controller = createCandidateController({
    bridge: {
      async previewChange(request) {
        requests.push(request);
        return {
          proposal_id: "prop-1",
          base_revision_id: "r7",
          changed_objects: [{ id: "track-item" }],
          input_drafts: [],
        };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
  });
  await controller.previewBindTrackItem("audio-1", {
    asset_id: "asset-audio",
    content_hash: "hash-audio",
  });
  assert.deepEqual(requests[0].commands[0], {
    command: "add_track_item",
    track_id: "audio-1",
    item: {
      id: "clip-n1",
      source: {
        kind: "asset",
        asset: { asset_id: "asset-audio", content_hash: "hash-audio" },
      },
      start: { ticks: 0, timebase_num: 1, timebase_den: 1000 },
      duration: { ticks: 5000, timebase_num: 1, timebase_den: 1000 },
      source_range: null,
    },
  });
  assert.equal(controller.previewKind, "add-track-item");
  await controller.previewBindTrackItem("", {
    asset_id: "x",
    content_hash: "y",
  });
  assert.equal(requests.length, 1);
});

test("candidate controller previews removing the selected track item", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const requests = [];
  const controller = createCandidateController({
    bridge: {
      async previewChange(request) {
        requests.push(request);
        return {
          proposal_id: "prop-1",
          base_revision_id: "r7",
          changed_objects: [{ id: "track-item" }],
          input_drafts: [],
        };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
  });
  await controller.previewRemoveTrackItem("audio-1", "clip-1");
  assert.deepEqual(requests[0].commands[0], {
    command: "remove_track_item",
    track_id: "audio-1",
    item_id: "clip-1",
  });
  assert.equal(controller.previewKind, "remove-track-item");
  await controller.previewRemoveTrackItem("", "clip-1");
  assert.equal(requests.length, 1);
});

test("candidate controller replays inverse timeline commands through preview and adopt for undo and redo", async () => {
  const rt = (ticks) => ({ ticks, timebase_num: 1, timebase_den: 1000 });
  const context = { projectId: "p1", revisionId: "r1", generation: 1 };
  let revision = 1;
  const item = {
    id: "clip-1",
    source: { kind: "scene", scene_id: "scene-1" },
    start: rt(1500),
    duration: rt(2250),
    source_range: null,
  };
  const track = {
    id: "audio-1",
    kind: "audio",
    z_order: 0,
    muted: false,
    locked: false,
    items: [item],
  };
  const composition = { tracks: [track] };
  const requests = [];
  const bridge = {
    async previewChange(request) {
      requests.push(request);
      return {
        proposal_id: `prop-${requests.length}`,
        base_revision_id: context.revisionId,
        changed_objects: [{}],
        input_drafts: [],
      };
    },
    async adoptProposal() {
      const command = requests.at(-1)?.commands?.[0];
      if (command?.command === "set_track_item_timing")
        item.start = command.start;
      revision += 1;
      context.revisionId = `r${revision}`;
      return { unchanged: false, revision: { revision_id: `r${revision}` } };
    },
  };
  const controller = createCandidateController({
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "Hello",
    reloadProjects: async () => {},
    afterAdopt: () => {},
    getComposition: () => composition,
  });
  controller.syncClipTiming(track, item);
  controller.setClipStart("2");
  await controller.previewTrackItemTiming("audio-1", item);
  await controller.adoptCandidate();
  assert.equal(controller.canUndo, true);
  assert.equal(controller.canRedo, false);
  assert.equal(requests[0].commands[0].command, "set_track_item_timing");
  assert.equal(requests[0].commands[0].start.ticks, 2000);

  assert.equal(await controller.undoLast(), true);
  assert.equal(requests.length, 2);
  assert.equal(requests[1].commands[0].command, "set_track_item_timing");
  assert.equal(requests[1].commands[0].start.ticks, 1500);
  assert.equal(context.revisionId, "r3");
  assert.equal(controller.canUndo, false);
  assert.equal(controller.canRedo, true);
  controller.syncClipTiming(track, item, "r3");
  assert.equal(controller.clipStart, "1.5");

  assert.equal(await controller.redoLast(), true);
  assert.equal(requests.length, 3);
  assert.equal(requests[2].commands[0].start.ticks, 2000);
  assert.equal(context.revisionId, "r4");
  assert.equal(controller.canUndo, true);
  assert.equal(controller.canRedo, false);

  controller.setClipStart("2.5");
  await controller.previewTrackItemTiming("audio-1", item);
  await controller.adoptCandidate();
  assert.equal(context.revisionId, "r5");
  assert.equal(item.start.ticks, 2500);
  assert.equal(await controller.undoLast(), true);
  assert.equal(requests.at(-1).commands[0].start.ticks, 2000);
  assert.equal(context.revisionId, "r6");
  assert.equal(controller.canUndo, true);
  assert.equal(await controller.undoLast(), true);
  assert.equal(requests.at(-1).commands[0].start.ticks, 1500);
  assert.equal(context.revisionId, "r7");
  assert.equal(controller.canUndo, false);
  assert.equal(controller.canRedo, true);
  assert.equal(await controller.redoLast(), true);
  assert.equal(requests.at(-1).commands[0].start.ticks, 2000);
  assert.equal(context.revisionId, "r8");
  assert.equal(controller.canRedo, true);
  assert.equal(await controller.redoLast(), true);
  assert.equal(requests.at(-1).commands[0].start.ticks, 2500);
  assert.equal(context.revisionId, "r9");
  assert.equal(controller.canRedo, false);
});

test("candidate controller clears undo and redo after a non-invertible adopted change", async () => {
  const context = { projectId: "p1", revisionId: "r1", generation: 1 };
  const requests = [];
  const bridge = {
    async previewChange(request) {
      requests.push(request);
      return {
        proposal_id: `prop-${requests.length}`,
        base_revision_id: context.revisionId,
        changed_objects: [{}],
        input_drafts: [],
      };
    },
    async adoptProposal() {
      return { unchanged: false, revision: { revision_id: "r2" } };
    },
  };
  const controller = createCandidateController({
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "Hello",
    reloadProjects: async () => {},
    afterAdopt: () => {},
    getComposition: () => ({ tracks: [] }),
  });
  controller.setCommandsJson(
    JSON.stringify([
      { command: "set_layer_text", scene_id: "s1", layer_id: "l1", text: "x" },
    ]),
  );
  await controller.previewCandidate();
  await controller.adoptCandidate();
  assert.equal(controller.canUndo, false);
  assert.equal(controller.canRedo, false);
});

test("syncClipTiming keeps a draft within one revision and resyncs from the new revision after undo/redo", async () => {
  const rt = (ticks) => ({ ticks, timebase_num: 1, timebase_den: 1000 });
  const context = { projectId: "p1", revisionId: "r1", generation: 1 };
  const track = {
    id: "audio-1",
    kind: "audio",
    muted: false,
    locked: false,
    items: [],
  };
  const item = {
    id: "clip-1",
    start: rt(1500),
    duration: rt(2250),
    source_range: null,
  };
  const controller = createCandidateController({
    bridge: {},
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
  });
  controller.syncClipTiming(track, item, "r1");
  assert.equal(controller.clipStart, "1.5");
  controller.setClipStart("2");
  controller.syncClipTiming(track, item, "r1");
  assert.equal(controller.clipStart, "2");
  controller.syncClipTiming(track, { ...item, start: rt(1200) }, "r2");
  assert.equal(controller.clipStart, "1.2");
});

test("candidate controller persists undo history and hydrates only for the matching revision", async () => {
  const rt = (ticks) => ({ ticks, timebase_num: 1, timebase_den: 1000 });
  const context = { projectId: "p1", revisionId: "r1", generation: 1 };
  let revision = 1;
  const item = {
    id: "clip-1",
    source: { kind: "scene", scene_id: "scene-1" },
    start: rt(1500),
    duration: rt(2250),
    source_range: null,
  };
  const composition = {
    tracks: [
      {
        id: "audio-1",
        kind: "audio",
        z_order: 0,
        muted: false,
        locked: false,
        items: [item],
      },
    ],
  };
  const requests = [];
  const storageValues = new Map();
  const storage = {
    getItem(key) {
      return storageValues.has(key) ? storageValues.get(key) : null;
    },
    setItem(key, value) {
      storageValues.set(key, String(value));
    },
  };
  const bridge = {
    async previewChange(request) {
      requests.push(request);
      return {
        proposal_id: `prop-${requests.length}`,
        base_revision_id: context.revisionId,
        changed_objects: [{}],
        input_drafts: [],
      };
    },
    async adoptProposal() {
      const command = requests.at(-1)?.commands?.[0];
      if (command?.command === "set_track_item_timing")
        item.start = command.start;
      revision += 1;
      context.revisionId = `r${revision}`;
      return {
        unchanged: false,
        revision: { revision_id: context.revisionId },
      };
    },
  };
  const options = {
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "Hello",
    reloadProjects: async () => {},
    afterAdopt: () => {},
    getComposition: () => composition,
    loadHistory: (projectId) =>
      readEditHistory(storage, "ws1", "alice", projectId),
    saveHistory: (projectId, history) =>
      rememberEditHistory(storage, "ws1", "alice", projectId, history),
  };
  const first = createCandidateController(options);
  first.syncClipTiming(composition.tracks[0], item);
  first.setClipStart("2");
  await first.previewTrackItemTiming("audio-1", item);
  await first.adoptCandidate();
  assert.equal(context.revisionId, "r2");
  assert.equal(readEditHistory(storage, "ws1", "alice", "p1").undo.length, 1);

  const restarted = createCandidateController(options);
  assert.equal(restarted.canUndo, false);
  restarted.hydrateHistory("p1", "r2");
  assert.equal(restarted.canUndo, true);
  assert.equal(restarted.canRedo, false);
  assert.equal(await restarted.undoLast(), true);
  assert.equal(context.revisionId, "r3");
  assert.equal(item.start.ticks, 1500);
  assert.equal(readEditHistory(storage, "ws1", "alice", "p1").redo.length, 1);

  const afterUndoReload = createCandidateController(options);
  afterUndoReload.hydrateHistory("p1", "r3");
  assert.equal(afterUndoReload.canUndo, false);
  assert.equal(afterUndoReload.canRedo, true);

  const stale = createCandidateController(options);
  stale.hydrateHistory("p1", "r999");
  assert.equal(stale.canUndo, false);
  assert.equal(stale.canRedo, false);
  assert.deepEqual(readEditHistory(storage, "ws1", "alice", "p1"), {
    undo: [],
    redo: [],
  });
});

test("candidate controller previews overlay role and canvas clip changes", async () => {
  const context = { projectId: "p1", revisionId: "r7", generation: 1 };
  const calls = [];
  const controller = createCandidateController({
    bridge: {
      async previewChange(request) {
        calls.push(request);
        return {
          proposal_id: `p-${calls.length}`,
          base_revision_id: "r7",
          changed_objects: [{}],
        };
      },
    },
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
  });
  const layer = {
    id: "layer-overlay",
    opacity: 1,
    transform: { x: 0, y: 0, scale_x: 1, scale_y: 1, rotation_deg: 0 },
    content: { kind: "rect" },
    overlay_role: "mask",
    clip_rect: { x: 0.1, y: 0.2, width: 0.5, height: 0.6 },
  };
  controller.syncDefaults({
    selectedLayer: layer,
    selectedScene: { id: "scene-1" },
  });
  assert.equal(controller.overlayRole, "mask");
  assert.equal(controller.overlayClip.width, "0.5");
  controller.setOverlayRole("highlight");
  controller.setOverlayClipField("width", "0.8");
  await controller.previewOverlayRole("scene-1", "layer-overlay");
  assert.equal(calls[0].commands[0].command, "set_layer_overlay_role");
  assert.equal(calls[0].commands[0].overlay_role, "highlight");
  await controller.previewOverlayClip("scene-1", "layer-overlay");
  assert.equal(calls[1].commands[0].command, "set_layer_clip_rect");
  assert.deepEqual(calls[1].commands[0].clip_rect, {
    x: 0.1,
    y: 0.2,
    width: 0.8,
    height: 0.6,
  });
  for (const field of ["x", "y", "width", "height"])
    controller.setOverlayClipField(field, "");
  await controller.previewOverlayClip("scene-1", "layer-overlay");
  assert.equal(calls[2].commands[0].clip_rect, null);
});

test("candidate controller undoes and redoes overlay role and clip edits through preview and adopt", async () => {
  const context = { projectId: "p1", revisionId: "r1", generation: 1 };
  let revision = 1;
  const requests = [];
  const layer = {
    id: "layer-overlay",
    opacity: 1,
    transform: { x: 0, y: 0, scale_x: 1, scale_y: 1, rotation_deg: 0 },
    content: { kind: "rect" },
    overlay_role: "mask",
    clip_rect: { x: 0.1, y: 0.1, width: 0.5, height: 0.5 },
  };
  const composition = { scenes: [{ id: "scene-1", layers: [layer] }] };
  const bridge = {
    async previewChange(request) {
      requests.push(request);
      return {
        proposal_id: `prop-${requests.length}`,
        base_revision_id: context.revisionId,
        changed_objects: [{}],
        input_drafts: [],
      };
    },
    async adoptProposal() {
      const command = requests.at(-1)?.commands?.[0];
      if (command?.command === "set_layer_overlay_role")
        layer.overlay_role = command.overlay_role;
      if (command?.command === "set_layer_clip_rect")
        layer.clip_rect = command.clip_rect;
      revision += 1;
      context.revisionId = `r${revision}`;
      return { unchanged: false, revision: { revision_id: `r${revision}` } };
    },
  };
  const controller = createCandidateController({
    bridge,
    actorId: "alice",
    render: () => {},
    getContext: () => context,
    isCurrentResponse: () => true,
    requestNonce: () => "n1",
    copy: (key) => key,
    getNewLayerText: () => "",
    reloadProjects: async () => {},
    afterAdopt: () => {},
    getComposition: () => composition,
  });
  controller.syncDefaults({
    selectedLayer: layer,
    selectedScene: composition.scenes[0],
  });
  controller.setOverlayRole("highlight");
  await controller.previewOverlayRole("scene-1", "layer-overlay");
  await controller.adoptCandidate();
  controller.setOverlayClipField("width", "0.8");
  await controller.previewOverlayClip("scene-1", "layer-overlay");
  await controller.adoptCandidate();
  assert.equal(layer.overlay_role, "highlight");
  assert.equal(layer.clip_rect.width, 0.8);
  assert.equal(controller.canUndo, true);

  assert.equal(await controller.undoLast(), true);
  assert.equal(requests.at(-1).commands[0].command, "set_layer_clip_rect");
  assert.equal(requests.at(-1).commands[0].clip_rect.width, 0.5);
  assert.equal(layer.overlay_role, "highlight");
  assert.equal(layer.clip_rect.width, 0.5);
  assert.equal(await controller.undoLast(), true);
  assert.equal(requests.at(-1).commands[0].command, "set_layer_overlay_role");
  assert.equal(requests.at(-1).commands[0].overlay_role, "mask");
  assert.equal(layer.overlay_role, "mask");
  assert.equal(controller.canUndo, false);
  assert.equal(controller.canRedo, true);

  assert.equal(await controller.redoLast(), true);
  assert.equal(requests.at(-1).commands[0].command, "set_layer_overlay_role");
  assert.equal(requests.at(-1).commands[0].overlay_role, "highlight");
  assert.equal(layer.overlay_role, "highlight");
  assert.equal(await controller.redoLast(), true);
  assert.equal(requests.at(-1).commands[0].command, "set_layer_clip_rect");
  assert.equal(requests.at(-1).commands[0].clip_rect.width, 0.8);
  assert.equal(layer.clip_rect.width, 0.8);
  assert.equal(controller.canRedo, false);
});
