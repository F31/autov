import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { createWorkbench, workbenchPreviewFonts } from "../src/app.mjs";
import { readRecoveryCopy } from "../src/recovery.mjs";
import {
  readProjectPosition,
  rememberProjectPosition,
} from "../src/workspace-session.mjs";

function configuredAiStorage() {
  const memory = new Map([
    [
      "autov.local-ai.v1",
      JSON.stringify({
        enabled: true,
        baseUrl: "http://127.0.0.1:11434/v1",
        model: "local-test-model",
      }),
    ],
  ]);
  return {
    getItem: (key) => (memory.has(key) ? memory.get(key) : null),
    setItem: (key, value) => memory.set(key, value),
    removeItem: (key) => memory.delete(key),
  };
}

class FakeElement {
  constructor(tag, document) {
    this.tagName = tag;
    this.ownerDocument = document;
    this.children = [];
    this.attributes = new Map();
    this.listeners = new Map();
    this.textContent = "";
    this.value = "";
    this.placeholder = "";
    this.disabled = false;
    this.selected = false;
    this.type = "";
  }
  append(...nodes) {
    for (const node of nodes) {
      node.parent = this;
      this.children.push(node);
    }
  }
  replaceChildren(...nodes) {
    this.children = [];
    this.append(...nodes);
  }
  setAttribute(name, value) {
    this.attributes.set(name, String(value));
  }
  getAttribute(name) {
    return this.attributes.has(name) ? this.attributes.get(name) : null;
  }
  addEventListener(type, listener) {
    if (!this.listeners.has(type)) this.listeners.set(type, []);
    this.listeners.get(type).push(listener);
  }
  dispatch(type, event = {}) {
    for (const listener of this.listeners.get(type) ?? [])
      listener({ target: this, ...event });
  }
  focus() {
    this.ownerDocument.activeElement = this;
  }
  querySelectorAll(selector) {
    if (selector !== "[data-focus-key]") return [];
    const found = [];
    const visit = (node) => {
      if (node.attributes?.has("data-focus-key")) found.push(node);
      for (const child of node.children ?? []) visit(child);
    };
    visit(this);
    return found;
  }
}

class FakeDocument {
  constructor() {
    this.root = new FakeElement("div", this);
    this.documentElement = { lang: "" };
    this.activeElement = this.root;
    this.title = "";
    this.listeners = new Map();
  }
  getElementById() {
    return this.root;
  }
  createElement(tag) {
    return new FakeElement(tag, this);
  }
  addEventListener(type, listener) {
    if (!this.listeners.has(type)) this.listeners.set(type, []);
    this.listeners.get(type).push(listener);
  }
  dispatch(type, event = {}) {
    for (const listener of this.listeners.get(type) ?? [])
      listener({ target: this, ...event });
  }
}

function descendants(root) {
  const result = [];
  const visit = (node) => {
    result.push(node);
    for (const child of node.children ?? []) visit(child);
  };
  visit(root);
  return result;
}

function textOf(root) {
  return descendants(root)
    .map((node) => node.textContent)
    .join("\n");
}

function rationalTime(ticks) {
  return { ticks, timebase_num: 1, timebase_den: 1 };
}

function resolvedTimelineFixture({
  revisionId = "r7",
  placements = [{ sceneId: "scene-1", start: 0, duration: 5 }],
  gaps = [],
  tracks = [],
  total = 5,
} = {}) {
  return {
    revision_id: revisionId,
    total_duration: rationalTime(total),
    primary_scene_track: {
      id: "primary-scene-track",
      muted: false,
      locked: false,
      placements: placements.map((placement, index) => ({
        scene_id: placement.sceneId,
        start: rationalTime(placement.start),
        end: rationalTime(placement.start + placement.duration),
        duration: rationalTime(placement.duration),
        placement_index: index,
      })),
      gaps: gaps.map((gap) => ({
        after_scene: gap.afterScene,
        start: rationalTime(gap.start),
        end: rationalTime(gap.start + gap.duration),
        duration: rationalTime(gap.duration),
      })),
    },
    tracks,
  };
}
function clickButton(document, label) {
  const node = descendants(document.root).find(
    (item) =>
      item.tagName === "button" &&
      (item.textContent === label || item.textContent.startsWith(label)),
  );
  assert.ok(node, label);
  node.dispatch("click");
}

test("draft save failure keeps input and recovery copy; retry success clears it", async () => {
  const document = new FakeDocument();
  const memory = new Map();
  const storage = {
    getItem: (key) => (memory.has(key) ? memory.get(key) : null),
    setItem: (key, value) => memory.set(key, value),
    removeItem: (key) => memory.delete(key),
  };
  let failSave = true;
  let savedDrafts = [];
  let savedRequests = [];
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return savedDrafts;
    },
    async saveDraft(request) {
      savedRequests.push(request);
      if (failSave) throw new Error("injected Host save failure");
      savedDrafts = [
        {
          draft_id: "d1",
          draft_seq: 1,
          kind: "script",
          target: { kind: "project_root" },
        },
      ];
      return { draft_id: "d1", draft_seq: 1 };
    },
  };
  const controller = createWorkbench({
    bridge,
    document,
    actorId: "alice",
    storage,
  });
  await controller.load();
  assert.equal(controller.getState().status, "ready");
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadDrafts();
  const draftInput = descendants(document.root).find(
    (node) => node.tagName === "textarea",
  );
  draftInput.value = "unsaved text";
  draftInput.dispatch("input");
  assert.equal(readRecoveryCopy(storage, "alice", "p1").text, "unsaved text");
  await controller.saveDraftNow();
  assert.equal(
    textOf(document.root).includes("Save failed; your input is kept locally"),
    true,
  );
  assert.equal(readRecoveryCopy(storage, "alice", "p1").text, "unsaved text");
  assert.equal(savedRequests.length, 1);
  assert.equal(savedRequests[0].expectedSeq, 0);
  assert.equal(savedRequests[0].baseRevisionId, "r7");
  failSave = false;
  await controller.saveDraftNow();
  assert.equal(textOf(document.root).includes("Saved"), true);
  assert.equal(
    textOf(document.root).includes("Draft saved locally · not adopted"),
    true,
  );
  assert.equal(readRecoveryCopy(storage, "alice", "p1"), null);
  assert.equal(savedRequests.length, 2);
  assert.equal(savedRequests[1].expectedSeq, 0);
  assert.equal(textOf(document.root).includes("Draft d1 · sequence 1"), true);
});

test("switching projects waits for draft flush and blocks on save failure with a clear message", async () => {
  const document = new FakeDocument();
  const memory = new Map();
  const storage = {
    getItem: (key) => (memory.has(key) ? memory.get(key) : null),
    setItem: (key, value) => memory.set(key, value),
    removeItem: (key) => memory.delete(key),
  };
  let failSave = true;
  const projects = [
    {
      project_id: "p1",
      name: "One",
      head_revision_id: "r7",
      head_revision_number: 7,
    },
    {
      project_id: "p2",
      name: "Two",
      head_revision_id: "r8",
      head_revision_number: 8,
    },
  ];
  const requests = [];
  let savedDrafts = [];
  const bridge = {
    async listProjects() {
      return { projects };
    },
    async listEditingDrafts() {
      return savedDrafts;
    },
    async saveDraft(request) {
      requests.push(request);
      if (failSave) throw new Error("injected failure");
      savedDrafts = [
        {
          draft_id: "d1",
          draft_seq: 1,
          kind: "script",
          target: { kind: "project_root" },
          payload: request.payload,
        },
      ];
      return { draft_id: "d1", draft_seq: 1 };
    },
  };
  const controller = createWorkbench({
    bridge,
    document,
    actorId: "alice",
    storage,
  });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadDrafts();
  const draftInput = descendants(document.root).find(
    (node) => node.tagName === "textarea",
  );
  draftInput.value = "keep me";
  draftInput.dispatch("input");
  const blocked = await controller.switchProject(
    controller.getState().projects[1],
  );
  assert.equal(blocked, false);
  assert.equal(controller.getState().context.projectId, "p1");
  assert.equal(
    textOf(document.root).includes(
      "Draft save failed and your input is kept locally",
    ),
    true,
  );
  assert.equal(requests.length, 1);
  failSave = false;
  const switched = await controller.switchProject(
    controller.getState().projects[1],
  );
  assert.equal(switched, true);
  assert.equal(controller.getState().context.projectId, "p2");
  assert.equal(requests.length, 2);
  assert.equal(requests[1].payload.text, "keep me");
});

test("adopting a candidate refreshes the revision projection and keeps drafts", async () => {
  const document = new FakeDocument();
  let revision = "r7";
  let revisionNumber = 7;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: revision,
            head_revision_number: revisionNumber,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [
        {
          draft_id: "d1",
          draft_seq: 2,
          kind: "script",
          target: { kind: "project_root" },
        },
      ];
    },
    async previewChange() {
      return {
        proposal_id: "proposal-1",
        base_revision_id: "r7",
        input_drafts: [],
        changed_objects: [{ object_id: "o1" }],
      };
    },
    async adoptProposal(request) {
      assert.equal(request.expectedBaseRevisionId, "r7");
      revision = "r8";
      revisionNumber = 8;
      return { unchanged: false, consumed_drafts: [] };
    },
    async dismissProposal() {
      throw new Error("dismiss should not be called on adoption");
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadDrafts();
  clickButton(document, "Candidates");
  const candidateTextarea = descendants(document.root).find(
    (node) =>
      node.tagName === "textarea" &&
      node.getAttribute("aria-label") === "Candidate commands JSON",
  );
  assert.ok(candidateTextarea);
  candidateTextarea.value = '[{"kind":"set_project_name"}]';
  candidateTextarea.dispatch("input");
  await controller.previewCandidate();
  await controller.adoptCandidate();
  await controller.loadDrafts();
  assert.equal(controller.getState().context.revisionId, "r8");
  assert.equal(controller.getState().context.revisionNumber, 8);
  assert.equal(textOf(document.root).includes("Candidate adopted"), true);
  assert.equal(textOf(document.root).includes("Draft d1 · sequence 2"), true);
});

test("inspector previews a selected text layer rewrite with a diff", async () => {
  const document = new FakeDocument();
  let previewRequest;
  let adopted = false;
  let revisionFetched = false;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listProjectAssets() {
      return [
        {
          reference: {
            asset_id: "asset-1",
            content_hash: "hash-1",
            purpose: "editing",
          },
          available: true,
        },
      ];
    },
    async getRevision() {
      revisionFetched = true;
      return {
        revision_id: "r7",
        composition: {
          scenes: [
            {
              id: "scene-1",
              layers: [
                { id: "layer-1", content: { kind: "text", text: "旧文本" } },
              ],
            },
          ],
        },
      };
    },
    async previewChange(request) {
      previewRequest = request;
      return {
        proposal_id: "prop-1",
        base_revision_id: "r7",
        changed_objects: [{ kind: "layer", id: "layer-1" }],
        input_drafts: [],
      };
    },
    async adoptProposal() {
      adopted = true;
      return { unchanged: false, consumed_drafts: [] };
    },
    async dismissProposal() {
      throw new Error("dismiss should not be called");
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  await controller.loadProjectAssets();
  assert.equal(revisionFetched, true);
  controller.changeView("storyboard");
  const previewLayer = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "旧文本",
  );
  assert.ok(previewLayer);
  previewLayer.dispatch("click");
  assert.equal(controller.getState().context.selection.kind, "object");
  assert.equal(controller.getState().context.selection.objectId, "layer-1");
  const text = descendants(document.root).find(
    (node) =>
      node.tagName === "textarea" &&
      node.getAttribute("aria-label") === "Selected text content",
  );
  assert.ok(text);
  text.selectionStart = 1;
  text.selectionEnd = 3;
  const replacement = descendants(document.root).find(
    (node) =>
      node.tagName === "textarea" &&
      node.getAttribute("aria-label") === "Replacement for selected fragment",
  );
  assert.ok(replacement);
  replacement.value = "新";
  replacement.dispatch("input");
  const replace = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Replace selection",
  );
  assert.ok(replace);
  replace.dispatch("click");
  const updatedText = descendants(document.root).find(
    (node) =>
      node.tagName === "textarea" &&
      node.getAttribute("aria-label") === "Selected text content",
  );
  assert.equal(updatedText.value, "旧新");
  updatedText.value = "新文本";
  updatedText.dispatch("input");
  await controller.previewTextRewrite("scene-1", "layer-1");
  assert.equal(previewRequest.commands[0].command, "set_layer_text");
  assert.equal(previewRequest.commands[0].text, "新文本");
  assert.equal(textOf(document.root).includes("Preview diff"), true);
  assert.equal(textOf(document.root).includes("旧文本"), true);
  assert.equal(textOf(document.root).includes("新文本"), true);
  await controller.adoptCandidate();
  assert.equal(adopted, true);
  clickButton(document, "Candidates");
  assert.equal(textOf(document.root).includes("Candidate adopted"), true);
});

test("export head conflict refreshes the revision and shows the reselect next step", async () => {
  const document = new FakeDocument();
  let revision = "r7";
  let revisionNumber = 7;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: revision,
            head_revision_number: revisionNumber,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async prepareExport() {
      return { head_revision_id: "r7", draft_count: 0 };
    },
    async confirmExport() {
      revision = "r8";
      revisionNumber = 8;
      const error = new Error("head changed");
      error.code = "revision_conflict";
      error.details = { reason: "export_head_changed" };
      throw error;
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadDrafts();
  await controller.prepareExport();
  await controller.confirmExport();
  assert.equal(controller.getState().context.revisionId, "r8");
  assert.equal(controller.getState().context.revisionNumber, 8);
  assert.equal(
    textOf(document.root).includes(
      "The version changed; select the export version again",
    ),
    true,
  );
});

test("home and projects pages render dynamic Host projects and filter by query", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目 Alpha",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  const railProjects = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Projects",
  );
  assert.ok(railProjects);
  railProjects.dispatch("click");
  assert.equal(document.root.className, "shell");
  assert.equal(textOf(document.root).includes("My projects"), true);
  assert.equal(textOf(document.root).includes("动态项目 Alpha"), true);
  const search = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Search projects",
  );
  search.value = "missing";
  search.dispatch("input");
  assert.equal(textOf(document.root).includes("No projects yet"), true);
  assert.equal(textOf(document.root).includes("Continue editing"), false);
});

test("delivery history page renders Host acceptance reports dynamically", async () => {
  const document = new FakeDocument();
  let reviewedDecision = null;
  let reviewNote = null;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async recordAcceptanceReview({ decision, note }) {
      reviewedDecision = decision;
      reviewNote = note;
      return { acceptance_id: "acc-1", review_status: "accepted" };
    },
    async listProjectDeliveries() {
      return [
        {
          acceptance_id: "acc-1",
          revision_id: "r7",
          delivery_status: "accepted",
          job_id: "job-1",
          plan_id: "plan-1",
          plan_hash: "hash-1234",
          goal: { title: "交付目标" },
          technical_status: "ok",
          policy_status: "ok",
          review_status: "pending",
          required_outputs: [{}],
          losses: ["loss"],
          warnings: ["warn"],
          evidence_refs: ["evidence"],
          updated_at_ms: 1700000000000,
        },
      ];
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadDeliveries();
  const railDelivery = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Delivery",
  );
  assert.ok(railDelivery);
  railDelivery.dispatch("click");
  await controller.loadDeliveries();
  assert.equal(textOf(document.root).includes("Delivery history"), true);
  assert.equal(textOf(document.root).includes("acc-1"), true);
  assert.equal(textOf(document.root).includes("Accepted"), true);
  const details = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Show details",
  );
  assert.ok(details);
  details.dispatch("click");
  let text = textOf(document.root);
  assert.equal(
    text.includes("Job: job-1 · Plan: plan-1 · version: hash-1234"),
    true,
  );
  assert.equal(text.includes("Goal: 交付目标"), true);
  assert.equal(text.includes("Technical: ok"), true);
  assert.equal(text.includes("Policy: ok"), true);
  assert.equal(text.includes("Review: pending"), true);
  assert.equal(text.includes("Required outputs: 1"), true);
  assert.equal(text.includes("Losses: 1"), true);
  assert.equal(text.includes("Warnings: 1"), true);
  assert.equal(text.includes("Evidence refs: 1"), true);
  assert.equal(text.includes("Hide details"), true);
  const reviewNoteInput = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Review note",
  );
  reviewNoteInput.value = "looks good";
  reviewNoteInput.dispatch("input");
  const acceptDelivery = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Accept delivery",
  );
  acceptDelivery.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  await controller.loadDeliveries();
  assert.equal(reviewedDecision, "accept");
  assert.equal(reviewNote, "looks good");
  assert.equal(textOf(document.root).includes("Delivery accepted"), true);
  const allScope = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.textContent === "Show all project deliveries",
  );
  assert.ok(allScope);
  allScope.dispatch("click");
  await controller.loadAllDeliveries();
  assert.equal(textOf(document.root).includes("Project: 动态项目"), true);
  assert.equal(textOf(document.root).includes("acc-1"), true);
});

test("asset library page renders dynamic Host assets and availability", async () => {
  const document = new FakeDocument();
  let projectAssetAttached = false;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listProjectAssets() {
      return projectAssetAttached
        ? [
            {
              reference: {
                asset_id: "asset-1",
                content_hash: "hash-1",
                purpose: "editing",
              },
              available: true,
            },
          ]
        : [];
    },
    async attachAsset() {
      projectAssetAttached = true;
      return { created: true };
    },
    async getAsset() {
      return {
        asset: { asset_id: "asset-1" },
        representations: [
          {
            representation_id: "rep-1",
            representation_kind: "original",
            media_type: "image/png",
            content_hash: "hash-1",
          },
        ],
        usages: [
          {
            usage_id: "usage-1",
            purpose: "editing",
            project_id: "p1",
            revision_id: "r1",
          },
        ],
        relations: [
          {
            relation_id: "rel-1",
            relation_kind: "derived_from",
            to_asset_id: "asset-0",
          },
        ],
      };
    },
    async searchAssetLibrary() {
      return [
        {
          asset: {
            asset_id: "asset-1",
            content_hash: "hash-1",
            original_name: "clip.png",
            media_type: "image/png",
            byte_len: 128,
          },
          access_scope: { kind: "workspace" },
          available: true,
        },
      ];
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadAssetLibrary();
  const railMaterials = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Materials",
  );
  assert.ok(railMaterials);
  railMaterials.dispatch("click");
  await controller.loadAssetLibrary();
  assert.equal(textOf(document.root).includes("Asset library"), true);
  assert.equal(
    textOf(document.root).includes("Current project: 动态项目"),
    true,
  );
  assert.equal(textOf(document.root).includes("clip.png"), true);
  assert.equal(
    textOf(document.root).includes("Asset ID: asset-1 · version: hash-1"),
    true,
  );
  assert.equal(textOf(document.root).includes("Available"), true);
  const attach = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Attach to project",
  );
  assert.ok(attach);
  attach.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  await controller.loadProjectAssets();
  assert.equal(textOf(document.root).includes("Detach from project"), true);
  const details = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Show asset details",
  );
  assert.ok(details);
  details.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  let text = textOf(document.root);
  assert.equal(text.includes("Representations: 1"), true);
  assert.equal(text.includes("rep-1 · original · image/png · hash-1"), true);
  assert.equal(text.includes("Usages: 1"), true);
  assert.equal(
    text.includes("usage-1 · editing · project p1 · Revision r1"),
    true,
  );
  assert.equal(text.includes("Relations: 1"), true);
  assert.equal(text.includes("rel-1 · derived_from → asset-0"), true);
});

test("job center page renders dynamic Host jobs and localized states", async () => {
  const document = new FakeDocument();
  let jobState = "running";
  let cancelled = false;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listProjectJobs() {
      return [
        {
          job_id: "job-1",
          plan_id: "plan-1",
          state: jobState,
          kind: "production",
          progress: {
            completed_nodes: 1,
            total_nodes: 3,
            phase: "render",
            indeterminate: false,
          },
          terminal_reason: null,
        },
      ];
    },
    async cancelJob() {
      cancelled = true;
      jobState = "cancelled";
      return "requested";
    },
    async getJobResult() {
      return {
        job: {
          job_id: "job-1",
          plan_hash: "hash-job",
          cancel_requested: true,
          updated_at_ms: 1700000000000,
        },
        artifacts: [
          {
            artifact: {
              artifact_id: "artifact-1",
              kind: "video",
              media_type: "video/mp4",
              byte_len: 1024,
              content_hash: "hash-abc",
            },
          },
        ],
        import_report: null,
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadJobs();
  const railJobs = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Jobs",
  );
  assert.ok(railJobs);
  railJobs.dispatch("click");
  await controller.loadJobs();
  assert.equal(textOf(document.root).includes("Job center"), true);
  assert.equal(textOf(document.root).includes("job-1"), true);
  assert.equal(textOf(document.root).includes("Running"), true);
  assert.equal(textOf(document.root).includes("Production"), true);
  assert.equal(textOf(document.root).includes("1/3 nodes"), true);
  assert.equal(textOf(document.root).includes("Phase: render"), true);
  const cancel = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Cancel job",
  );
  assert.ok(cancel);
  cancel.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  await controller.loadJobs();
  assert.equal(cancelled, true);
  assert.equal(textOf(document.root).includes("Cancellation requested"), true);
  assert.equal(textOf(document.root).includes("Cancelled"), true);
  const details = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Show result details",
  );
  assert.ok(details);
  details.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(textOf(document.root).includes("Artifacts: 1"), true);
  assert.equal(
    textOf(document.root).includes(
      "Plan hash: hash-job · cancel requested: yes",
    ),
    true,
  );
  assert.equal(
    textOf(document.root).includes(
      "artifact-1 · video · video/mp4 · 1024 bytes · hash-abc",
    ),
    true,
  );
});

test("settings page shows the real workspace, actor and language selector", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return { projects: [] };
    },
  };
  const controller = createWorkbench({
    bridge,
    document,
    actorId: "bob",
    workspaceId: "ws-session",
  });
  await controller.load();
  controller.setLocale("en");
  const railSettings = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Settings",
  );
  assert.ok(railSettings);
  railSettings.dispatch("click");
  assert.equal(textOf(document.root).includes("Workspace: ws-session"), true);
  assert.equal(textOf(document.root).includes("Current user: bob"), true);
  assert.equal(textOf(document.root).includes("Interface language"), true);
});

test("checks load survives a selection generation change within the same project", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listChecks() {
      return {
        stale: false,
        passed: false,
        complete: false,
        counts: { error: 0, warning: 1, info: 0, blocking: 0, total: 1 },
        issues: [
          {
            issue_id: "issue-1",
            rule_id: "rule-1",
            severity: "warning",
            target: { kind: "project", target: { project_id: "p1" } },
            message: "Message",
            evidence_refs: [],
          },
        ],
        draft_issues: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  const pending = controller.loadChecks();
  controller.select({ kind: "scene", sceneId: "scene-1" });
  await pending;
  assert.equal(textOf(document.root).includes("Video checks · 1"), true);
});

test("checks panel shows real severity message suggestion and evidence state", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listChecks() {
      return {
        stale: false,
        passed: false,
        counts: { error: 0, warning: 1, info: 0, total: 1, blocking: 0 },
        issues: [
          {
            issue_id: "issue-1",
            rule_id: "source-missing",
            severity: "warning",
            target: { kind: "project", target: { project_id: "p1" } },
            message: "Source is missing",
            suggestion: "Attach source evidence",
            evidence_refs: ["hash-1"],
            missing_evidence: true,
          },
        ],
        draft_issues: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadChecks();
  clickButton(document, "Video checks");
  await new Promise((resolve) => setTimeout(resolve, 0));
  const text = textOf(document.root);
  assert.equal(text.includes("Warning"), true);
  assert.equal(text.includes("source-missing"), true);
  assert.equal(text.includes("Source is missing"), true);
  assert.equal(text.includes("Suggestion: Attach source evidence"), true);
  assert.equal(text.includes("Missing source evidence"), true);
  assert.equal(text.includes("Evidence: hash-1"), true);
  assert.equal(text.includes("Errors 0"), true);
  assert.equal(text.includes("Warnings 1"), true);
  assert.equal(text.includes("Info 0"), true);
  assert.equal(text.includes("Blocking 0"), true);
});

test("project menu saves a named version and restores a copy through Host", async () => {
  const document = new FakeDocument();
  let versions = [];
  let restored = false;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return versions;
    },
    async listProjectDeliveries() {
      return [];
    },
    async nameRevision({ label }) {
      const version = {
        version_id: "v1",
        project_id: "p1",
        revision_id: "r7",
        label,
      };
      versions = [version];
      return version;
    },
    async restoreNamedVersion() {
      restored = true;
      return { project: { project_id: "p2" } };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.toggleProjectMenu();
  const label = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Named version label",
  );
  assert.ok(label);
  label.value = "送审前";
  label.dispatch("input");
  await controller.saveNamedVersion();
  assert.equal(versions.length, 1);
  assert.equal(textOf(document.root).includes("Named version saved"), true);
  const restore = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Restore as copy",
  );
  assert.ok(restore);
  restore.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  await controller.loadNamedVersions();
  assert.equal(restored, true);
  assert.equal(
    textOf(document.root).includes("Restored as an independent copy"),
    true,
  );
});

test("projects page renames copies and archives real Host projects with metadata versions", async () => {
  const document = new FakeDocument();
  let projects = [
    {
      project_id: "p1",
      name: "动态项目",
      head_revision_id: "r7",
      head_revision_number: 7,
      state: "active",
      metadata_version: 2,
    },
  ];
  const bridge = {
    async listProjects() {
      return { projects: projects.map((project) => ({ ...project })) };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async renameProject({ name }) {
      projects[0] = {
        ...projects[0],
        name,
        metadata_version: projects[0].metadata_version + 1,
      };
      return projects[0];
    },
    async forkProject() {
      const copy = {
        ...projects[0],
        project_id: "p2",
        name: "动态项目 副本",
        metadata_version: 1,
      };
      projects = [...projects, copy];
      return { project: copy };
    },
    async setProjectState({ targetState }) {
      projects[0] = {
        ...projects[0],
        state: targetState,
        metadata_version: projects[0].metadata_version + 1,
      };
      return projects[0];
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  const railProjects = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Projects",
  );
  railProjects.dispatch("click");
  assert.equal(document.root.className, "shell");
  assert.equal(textOf(document.root).includes("Active"), true);
  const rename = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Rename",
  );
  rename.dispatch("click");
  const nameInput = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "New name for this project",
  );
  nameInput.value = "新名称";
  nameInput.dispatch("input");
  await controller.renameProject(controller.getState().projects[0]);
  assert.equal(textOf(document.root).includes("新名称"), true);
  assert.equal(textOf(document.root).includes("Project renamed"), true);
  await controller.copyProject(controller.getState().projects[0]);
  assert.equal(textOf(document.root).includes("Project copy created"), true);
  assert.equal(textOf(document.root).includes("动态项目 副本"), true);
  await controller.changeProjectState(
    controller.getState().projects[0],
    "archived",
  );
  assert.equal(textOf(document.root).includes("Project archived"), true);
  assert.equal(textOf(document.root).includes("Archived"), true);
});

test("project menu creates backup JSON and restores a copy from pasted backup", async () => {
  const document = new FakeDocument();
  let restored = false;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async createProjectBackup() {
      return { format_version: 1, source_project_id: "p1", workspace_id: "ws" };
    },
    async restoreProjectBackup({ backup }) {
      restored = backup.source_project_id === "p1";
      return { project: { project_id: "p2" } };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.toggleProjectMenu();
  await controller.createProjectBackup();
  assert.equal(
    textOf(document.root).includes("Project backup JSON generated"),
    true,
  );
  const backupInput = descendants(document.root).find(
    (node) =>
      node.tagName === "textarea" &&
      node.getAttribute("aria-label") === "Project backup JSON",
  );
  assert.equal(backupInput.value.includes('"source_project_id": "p1"'), true);
  await controller.restoreProjectBackup();
  assert.equal(restored, true);
  assert.equal(
    textOf(document.root).includes("Restored an independent copy from backup"),
    true,
  );
});

test("continuing a Host draft restores its text and warns when its base Revision is stale", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [
        {
          draft_id: "d1",
          draft_seq: 2,
          kind: "script",
          target: { kind: "project_root" },
          base_revision_id: "r6",
          payload: { text: "Host draft from before restart" },
        },
      ];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadDrafts();
  const draftInput = descendants(document.root).find(
    (node) =>
      node.tagName === "textarea" &&
      node.getAttribute("aria-label") === "Draft content",
  );
  assert.equal(draftInput.value, "Host draft from before restart");
  assert.equal(
    textOf(document.root).includes("This draft is based on an older Revision"),
    true,
  );
});

test("selected scene previews a fixed-duration change through Host", async () => {
  const document = new FakeDocument();
  let previewRequest;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: {
          scenes: [
            {
              id: "scene-1",
              duration: {
                kind: "fixed",
                duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
              },
              layers: [],
            },
          ],
        },
      };
    },
    async previewChange(request) {
      previewRequest = request;
      return {
        proposal_id: "prop-1",
        base_revision_id: "r7",
        changed_objects: [],
        input_drafts: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  controller.changeView("storyboard");
  const sceneCard = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.getAttribute("data-scene-id") === "scene-1",
  );
  assert.ok(sceneCard);
  sceneCard.dispatch("click");
  const duration = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Scene duration (seconds)",
  );
  assert.equal(duration.value, "5");
  duration.value = "8";
  duration.dispatch("input");
  const preview = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.textContent === "Preview duration change",
  );
  assert.ok(preview);
  preview.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(previewRequest.commands[0].command, "set_scene_duration");
  assert.equal(previewRequest.commands[0].scene_id, "scene-1");
  assert.equal(previewRequest.commands[0].duration.ticks, 8);
  assert.equal(textOf(document.root).includes("Duration diff: 5s → 8s"), true);
});

test("review drafts from export warning moves focus to the draft editor", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async prepareExport() {
      return { head_revision_id: "r7", draft_count: 1 };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.prepareExport();
  clickButton(document, "Export");
  const review = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Review drafts",
  );
  assert.ok(review);
  review.dispatch("click");
  assert.equal(
    document.activeElement.getAttribute("aria-label"),
    "Draft content",
  );
  assert.equal(
    textOf(document.root).includes("Continue with adopted version"),
    false,
  );
});

test("brief and animation views show view-specific real project and layer properties", async () => {
  const document = new FakeDocument();
  let opacityPreviewRequest;
  const bridge = {
    async resolveTimeline() {
      return resolvedTimelineFixture();
    },
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
            goal: {
              title: "演示目标",
              description: "目标说明",
              target_fps: { num: 30, den: 1 },
              target_width: 1920,
              target_height: 1080,
            },
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: {
          canvas: { width: 1920, height: 1080 },
          primary_scene_track: {
            id: "primary-track",
            placement: { mode: "sequential", ordered_refs: ["scene-1"] },
          },
          tracks: [
            {
              id: "overlay-1",
              kind: "overlay",
              items: [{ id: "clip-1" }],
              muted: false,
              locked: true,
            },
          ],
          scenes: [
            {
              id: "scene-1",
              duration: {
                kind: "fixed",
                duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
              },
              layers: [
                {
                  id: "layer-1",
                  opacity: 0.8,
                  transform: {
                    x: 1,
                    y: 2,
                    scale_x: 1,
                    scale_y: 1,
                    rotation_deg: 0,
                  },
                  content: { kind: "text", text: "旧文本" },
                },
                {
                  id: "rect-1",
                  opacity: 0.5,
                  content: {
                    kind: "rect",
                    width: 600,
                    height: 300,
                    color: { r: 10, g: 20, b: 30, a: 255 },
                    corner_radius: 12,
                  },
                },
              ],
            },
          ],
        },
      };
    },
    async previewChange(request) {
      opacityPreviewRequest = request;
      return {
        proposal_id: "prop-1",
        base_revision_id: "r7",
        changed_objects: [],
        input_drafts: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  let text = textOf(document.root);
  assert.equal(text.includes("演示目标"), true);
  assert.equal(text.includes("1920 × 1080"), true);
  controller.changeView("animation");
  text = textOf(document.root);
  assert.equal(text.includes("1920×1080 · working version"), true);
  const scrub = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Playhead (seconds)",
  );
  assert.ok(scrub);
  assert.equal(scrub.max, "5");
  scrub.value = "2";
  scrub.dispatch("input");
  assert.equal(controller.getState().context.playheadMs, 2000);
  assert.equal(textOf(document.root).includes("00:02.0 / 00:05.0"), true);
  const play = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.getAttribute("aria-label") === "Play",
  );
  assert.ok(play);
  play.dispatch("click");
  const pause = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.getAttribute("aria-label") === "Pause",
  );
  assert.ok(pause);
  pause.dispatch("click");
  assert.ok(
    descendants(document.root).find(
      (node) =>
        node.tagName === "button" && node.getAttribute("aria-label") === "Play",
    ),
  );
  const canvas = descendants(document.root).find(
    (node) => node.className === "canvas",
  );
  assert.equal(
    canvas.getAttribute("style").includes("aspect-ratio:1920/1080"),
    true,
  );
  assert.equal(
    canvas.getAttribute("style").includes("--u:calc(100cqw / 1920)"),
    true,
  );
  const shape = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.getAttribute("aria-label") === "Shape layer",
  );
  assert.ok(shape);
  assert.equal(
    shape.getAttribute("style").includes("width:calc(600 * var(--u))"),
    true,
  );
  assert.equal(
    shape.getAttribute("style").includes("height:calc(300 * var(--u))"),
    true,
  );
  assert.equal(
    shape.getAttribute("style").includes("border-radius:calc(12 * var(--u))"),
    true,
  );
  assert.equal(shape.getAttribute("style").includes("opacity:0.5"), true);
  assert.equal(
    shape.getAttribute("style").includes("background:rgba(10, 20, 30, 1.000)"),
    true,
  );
  const previewText = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.className === "preview-layer text",
  );
  assert.ok(previewText);
  assert.equal(previewText.textContent, "旧文本");
  assert.equal(previewText.getAttribute("style").includes("opacity:0.8"), true);
  assert.equal(
    previewText.getAttribute("style").includes("left:calc(1 * var(--u))"),
    true,
  );
  assert.equal(
    previewText.getAttribute("style").includes("top:calc(2 * var(--u))"),
    true,
  );
  assert.equal(
    previewText
      .getAttribute("style")
      .includes("transform:rotate(0deg) scale(1, 1)"),
    true,
  );
  controller.changeView("animation");
  controller.select({
    kind: "object",
    sceneId: "scene-1",
    objectId: "layer-1",
  });
  text = textOf(document.root);
  assert.equal(text.includes("Object properties"), true);
  assert.equal(text.includes("Layer: 旧文本"), true);
  assert.equal(text.includes("Kind: Text"), true);
  assert.equal(text.includes("Opacity: 0.8"), true);
  assert.equal(
    text.includes("Transform: x 1 · y 2 · scale 1×1 · rotation 0°"),
    true,
  );
  const opacityInput = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Layer opacity (0–1)",
  );
  assert.equal(opacityInput.value, "0.8");
  opacityInput.value = "0.5";
  opacityInput.dispatch("input");
  const opacityPreview = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.textContent === "Preview opacity change",
  );
  opacityPreview.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(opacityPreviewRequest.commands[0].command, "set_layer_opacity");
  assert.equal(opacityPreviewRequest.commands[0].opacity, 0.5);
  assert.equal(textOf(document.root).includes("Opacity diff: 0.8 → 0.5"), true);
  const xInput = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "X position",
  );
  xInput.value = "9";
  xInput.dispatch("input");
  const transformPreview = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.textContent === "Preview transform change",
  );
  transformPreview.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(
    opacityPreviewRequest.commands[0].command,
    "set_layer_transform",
  );
  assert.equal(opacityPreviewRequest.commands[0].transform.x, 9);
  assert.equal(
    textOf(document.root).includes(
      "Transform diff: x 1 · y 2 · scale 1×1 · rotation 0° → x 9 · y 2 · scale 1×1 · rotation 0°",
    ),
    true,
  );
  const removeLayer = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Remove selected layer",
  );
  assert.ok(removeLayer);
  removeLayer.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(opacityPreviewRequest.commands[0].command, "remove_layer");
  assert.equal(opacityPreviewRequest.commands[0].scene_id, "scene-1");
  assert.equal(opacityPreviewRequest.commands[0].layer_id, "layer-1");
  controller.changeView("timeline");
  text = textOf(document.root);
  assert.equal(text.includes("Timeline & tracks"), true);
  assert.equal(text.includes("Primary scene track"), true);
  assert.equal(text.includes("Sequential · 1 scenes (旧文本)"), true);
  assert.equal(
    text.includes("Overlay track · 1 clips · muted: false · locked: true"),
    true,
  );
});

test("unconfigured model hides the AI assistant while manual tools stay available", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  const nodes = descendants(document.root);
  assert.equal(
    nodes.some(
      (node) => node.tagName === "button" && node.textContent === "AI assistant",
    ),
    false,
  );
  assert.equal(
    nodes.some(
      (node) => node.getAttribute?.("data-focus-key") === "assistant.open",
    ),
    false,
  );
  assert.equal(
    nodes.some((node) =>
      String(node.className ?? "").startsWith("assistant-drawer"),
    ),
    false,
  );
  for (const key of ["tool.candidate", "tool.checks", "tool.export"]) {
    assert.equal(
      nodes.some((node) => node.getAttribute?.("data-focus-key") === key),
      true,
    );
  }
});

test("projects page filters by real lifecycle state and draft presence", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "活跃项目",
            head_revision_id: "r1",
            head_revision_number: 1,
            state: "active",
          },
          {
            project_id: "p2",
            name: "归档且有稿",
            head_revision_id: "r2",
            head_revision_number: 1,
            state: "archived",
            draft_summary: { draft_count: 2 },
          },
          {
            project_id: "p3",
            name: "回收站项目",
            head_revision_id: "r3",
            head_revision_number: 1,
            state: "recycled",
          },
        ],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  const projectsButton = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Projects",
  );
  projectsButton.dispatch("click");
  assert.equal(textOf(document.root).includes("活跃项目"), true);
  const archived = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Archived",
  );
  archived.dispatch("click");
  assert.equal(textOf(document.root).includes("归档且有稿"), true);
  assert.equal(textOf(document.root).includes("活跃项目"), false);
  const withDrafts = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "With drafts",
  );
  withDrafts.dispatch("click");
  assert.equal(textOf(document.root).includes("归档且有稿"), true);
  assert.equal(textOf(document.root).includes("回收站项目"), false);
});

test("transport navigates real composition scenes with boundary guards", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: {
          scenes: [
            {
              id: "scene-1",
              duration: {
                kind: "fixed",
                duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
              },
              layers: [],
            },
            {
              id: "scene-2",
              duration: {
                kind: "fixed",
                duration: { ticks: 3, timebase_num: 1, timebase_den: 1 },
              },
              layers: [],
            },
          ],
        },
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  controller.changeView("animation");
  let next = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.getAttribute("aria-label") === "Next scene",
  );
  assert.equal(next.disabled, false);
  next.dispatch("click");
  assert.equal(controller.getState().context.selection.kind, "scene");
  assert.equal(controller.getState().context.selection.sceneId, "scene-2");
  next = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.getAttribute("aria-label") === "Next scene",
  );
  assert.equal(next.disabled, true);
  const previous = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.getAttribute("aria-label") === "Previous scene",
  );
  assert.equal(previous.disabled, false);
  previous.dispatch("click");
  assert.equal(controller.getState().context.selection.sceneId, "scene-1");
});

test("check issue locate maps a stable layer target to editor selection", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listChecks() {
      return {
        stale: false,
        passed: false,
        counts: { error: 0, warning: 1, info: 0, total: 1, blocking: 0 },
        issues: [
          {
            issue_id: "issue-layer",
            rule_id: "layer-rule",
            severity: "warning",
            target: {
              kind: "layer",
              target: { scene_id: "scene-1", layer_id: "layer-1" },
            },
            message: "Layer needs attention",
            missing_evidence: false,
          },
        ],
        draft_issues: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadChecks();
  clickButton(document, "Video checks");
  await new Promise((resolve) => setTimeout(resolve, 0));
  const locate = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Locate",
  );
  assert.ok(locate);
  locate.dispatch("click");
  const selection = controller.getState().context.selection;
  assert.equal(selection.kind, "object");
  assert.equal(selection.sceneId, "scene-1");
  assert.equal(selection.objectId, "layer-1");
});

test("editor positions survive project switches and a workbench restart without crossing projects", async () => {
  const projects = [
    {
      project_id: "p1",
      name: "One",
      head_revision_id: "r7",
      head_revision_number: 7,
    },
    {
      project_id: "p2",
      name: "Two",
      head_revision_id: "r8",
      head_revision_number: 8,
    },
  ];
  const bridge = {
    async resolveTimeline() {
      return resolvedTimelineFixture();
    },
    async listProjects() {
      return { projects };
    },
    async listEditingDrafts() {
      return [];
    },
  };
  const memory = new Map();
  const storage = {
    getItem: (key) => memory.get(key) ?? null,
    setItem: (key, value) => memory.set(key, value),
    removeItem: (key) => memory.delete(key),
  };
  const document = new FakeDocument();
  const controller = createWorkbench({
    bridge,
    document,
    actorId: "alice",
    workspaceId: "ws1",
    storage,
  });
  await controller.load();
  const loadedProjects = controller.getState().projects;
  await controller.switchProject(loadedProjects[0]);
  controller.changeView("storyboard");
  controller.select({
    kind: "object",
    sceneId: "scene-1",
    objectId: "layer-1",
  });
  await controller.switchProject(loadedProjects[1]);
  controller.changeView("timeline");
  await controller.switchProject(loadedProjects[0]);
  let state = controller.getState();
  assert.equal(state.context.projectId, "p1");
  assert.equal(state.context.view, "storyboard");
  assert.deepEqual(state.context.selection, {
    kind: "object",
    sceneId: "scene-1",
    objectId: "layer-1",
  });
  const restartedDocument = new FakeDocument();
  const restarted = createWorkbench({
    bridge,
    document: restartedDocument,
    actorId: "alice",
    workspaceId: "ws1",
    storage,
  });
  await restarted.load();
  state = restarted.getState();
  assert.equal(state.context.projectId, "p1");
  assert.equal(state.context.view, "storyboard");
  assert.deepEqual(state.context.selection, {
    kind: "object",
    sceneId: "scene-1",
    objectId: "layer-1",
  });
  await restarted.switchProject(restarted.getState().projects[1]);
  state = restarted.getState();
  assert.equal(state.context.projectId, "p2");
  assert.equal(state.context.view, "timeline");
  assert.deepEqual(state.context.selection, { kind: "none" });
});

test("missing restored object falls back to its scene with a notice after revision load", async () => {
  const memory = new Map();
  const storage = {
    getItem: (key) => memory.get(key) ?? null,
    setItem: (key, value) => memory.set(key, value),
    removeItem: (key) => memory.delete(key),
  };
  rememberProjectPosition(storage, "ws1", "alice", "p1", {
    view: "storyboard",
    selection: { kind: "object", sceneId: "scene-1", objectId: "layer-gone" },
    playheadMs: 0,
  });
  let mutationCalls = 0;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: { scenes: [{ id: "scene-1", layers: [] }] },
      };
    },
    async previewChange() {
      mutationCalls += 1;
      throw new Error("preview must not run for missing target");
    },
    async adoptProposal() {
      mutationCalls += 1;
      throw new Error("adopt must not run for missing target");
    },
  };
  const document = new FakeDocument();
  const controller = createWorkbench({
    bridge,
    document,
    actorId: "alice",
    workspaceId: "ws1",
    storage,
  });
  await controller.load();
  controller.setLocale("en");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(mutationCalls, 0);
  assert.deepEqual(controller.getState().context.selection, {
    kind: "scene",
    sceneId: "scene-1",
  });
  assert.equal(
    textOf(document.root).includes("The selected target no longer exists"),
    true,
  );
  assert.deepEqual(
    readProjectPosition(storage, "ws1", "alice", "p1").selection,
    { kind: "scene", sceneId: "scene-1" },
  );
});

test("Escape closes the tool drawer, restores trigger focus and keeps the candidate preview", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async previewChange() {
      return {
        proposal_id: "prop-1",
        base_revision_id: "r7",
        changed_objects: [{ id: "o1" }],
        input_drafts: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadDrafts();
  clickButton(document, "Candidates");
  const input = descendants(document.root).find(
    (node) =>
      node.tagName === "textarea" &&
      node.getAttribute("aria-label") === "Candidate commands JSON",
  );
  input.value = '[{"kind":"set_project_name"}]';
  input.dispatch("input");
  await controller.previewCandidate();
  assert.equal(textOf(document.root).includes("1 objects affected"), true);
  document.dispatch("keydown", { key: "Escape" });
  assert.equal(textOf(document.root).includes("Change candidates"), false);
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "tool.candidate",
  );
  clickButton(document, "Candidates");
  assert.equal(textOf(document.root).includes("Adopt candidate"), true);
});

test("overlays take focus on open, trap Tab in tool drawers, and restore trigger focus on close", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async previewChange() {
      return {
        proposal_id: "prop-1",
        base_revision_id: "r7",
        changed_objects: [],
        input_drafts: [],
      };
    },
  };
  const controller = createWorkbench({
    bridge,
    document,
    actorId: "alice",
    storage: configuredAiStorage(),
  });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await new Promise((resolve) => setTimeout(resolve, 0));

  const drawer = () =>
    descendants(document.root).find((node) =>
      String(node.className ?? "").startsWith("tool-drawer"),
    );
  clickButton(document, "Candidates");
  assert.ok(drawer());
  assert.equal(drawer().className, "tool-drawer is-entering");
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "tool.close",
  );
  const keys = descendants(drawer())
    .filter(
      (node) =>
        typeof node.getAttribute === "function" &&
        node.getAttribute("data-focus-key"),
    )
    .map((node) => node.getAttribute("data-focus-key"));
  assert.equal(keys[0], "tool.close");
  assert.ok(keys.length > 1);
  let prevented = false;
  document.dispatch("keydown", {
    key: "Tab",
    shiftKey: true,
    preventDefault: () => {
      prevented = true;
    },
  });
  assert.equal(prevented, true);
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    keys[keys.length - 1],
  );
  document.dispatch("keydown", { key: "Tab", preventDefault: () => {} });
  assert.equal(document.activeElement.getAttribute("data-focus-key"), keys[0]);
  // re-render while the drawer stays open does not replay the entering class
  controller.setLocale("zh-CN");
  assert.ok(drawer());
  assert.equal(drawer().className, "tool-drawer");
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "tool.close",
  );
  document.dispatch("keydown", { key: "Escape" });
  assert.equal(drawer(), undefined);
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "tool.candidate",
  );

  const assistantTrigger = descendants(document.root).find(
    (node) => node.getAttribute?.("data-focus-key") === "assistant.open",
  );
  assert.ok(assistantTrigger);
  assistantTrigger.dispatch("click");
  const assistantDrawer = () =>
    descendants(document.root).find((node) =>
      String(node.className ?? "").startsWith("assistant-drawer"),
    );
  assert.ok(assistantDrawer());
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "assistant.close",
  );
  const closeAssistant = descendants(assistantDrawer()).find(
    (node) =>
      node.tagName === "button" &&
      node.getAttribute("data-focus-key") === "assistant.close",
  );
  assert.ok(closeAssistant);
  closeAssistant.dispatch("click");
  assert.equal(assistantDrawer(), undefined);
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "assistant.open",
  );

  const menuTrigger = descendants(document.root).find(
    (node) => node.getAttribute?.("data-focus-key") === "project.menu",
  );
  assert.ok(menuTrigger);
  menuTrigger.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "project.menu.close",
  );
  document.dispatch("keydown", { key: "Escape" });
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "project.menu",
  );
});

test("animation add/remove previews and storyboard scene reorder use real Host preview commands", async () => {
  const document = new FakeDocument();
  const requests = [];
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: {
          primary_scene_track: {
            id: "primary",
            placement: {
              mode: "sequential",
              ordered_refs: ["scene-1", "scene-2"],
              constraints: [],
            },
          },
          scenes: [
            {
              id: "scene-1",
              duration: {
                kind: "fixed",
                duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
              },
              layers: [
                {
                  id: "layer-1",
                  opacity: 1,
                  transform: {
                    x: 0,
                    y: 0,
                    scale_x: 1,
                    scale_y: 1,
                    rotation_deg: 0,
                  },
                  content: { kind: "text", text: "原文" },
                },
              ],
              animations: [
                {
                  id: "anim-1",
                  target_id: "layer-1",
                  property: "opacity",
                  keyframes: [
                    {
                      time: { ticks: 0, timebase_num: 1, timebase_den: 1 },
                      value: 1,
                    },
                  ],
                },
              ],
            },
            {
              id: "scene-2",
              duration: {
                kind: "fixed",
                duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
              },
              layers: [],
            },
          ],
          tracks: [],
        },
      };
    },
    async previewChange(payload) {
      requests.push(payload);
      const command = payload.commands[0];
      return {
        proposal_id: `prop-${requests.length}`,
        base_revision_id: "r7",
        changed_objects: [
          {
            id:
              command.command === "remove_animation"
                ? command.animation_id
                : "changed",
          },
        ],
        input_drafts: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  controller.changeView("animation");
  controller.select({
    kind: "object",
    sceneId: "scene-1",
    objectId: "layer-1",
  });
  const seconds = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Animation end time (seconds)",
  );
  const value = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Animation end value",
  );
  assert.ok(seconds);
  assert.ok(value);
  seconds.value = "2";
  seconds.dispatch("input");
  value.value = "0.25";
  value.dispatch("input");
  clickButton(document, "Preview animation");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(requests[0].commands[0].command, "add_animation");
  assert.equal(requests[0].commands[0].animation.target_id, "layer-1");
  assert.equal(requests[0].commands[0].animation.property, "opacity");
  assert.deepEqual(
    requests[0].commands[0].animation.keyframes.map((frame) => frame.value),
    [1, 0.25],
  );
  clickButton(document, "Preview removing this animation");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(requests[1].commands[0].command, "remove_animation");
  assert.equal(requests[1].commands[0].animation_id, "anim-1");
  controller.changeView("storyboard");
  const moveLater = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.getAttribute("aria-label") === "Move scene scene-1 later",
  );
  assert.ok(moveLater);
  moveLater.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(requests[2].commands[0].command, "set_primary_placement");
  assert.deepEqual(requests[2].commands[0].placement.ordered_refs, [
    "scene-2",
    "scene-1",
  ]);
});

test("workbench prefers authoritative Host resume position and saves later position changes", async () => {
  const memory = new Map();
  const storage = {
    getItem: (key) => memory.get(key) ?? null,
    setItem: (key, value) => memory.set(key, value),
    removeItem: (key) => memory.delete(key),
  };
  rememberProjectPosition(storage, "ws1", "alice", "p1", {
    view: "storyboard",
    selection: { kind: "scene", sceneId: "scene-1" },
    playheadMs: 0,
  });
  const saved = [];
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async getResumePosition({ projectId }) {
      assert.equal(projectId, "p1");
      return {
        revisionId: "r7",
        view: "timeline",
        selection: { kind: "none" },
        playheadMs: 500,
      };
    },
    async saveResumePosition(position) {
      saved.push(position);
      return { ...position, updatedAtMs: 1 };
    },
  };
  const controller = createWorkbench({
    bridge,
    document: new FakeDocument(),
    actorId: "alice",
    workspaceId: "ws1",
    storage,
  });
  await controller.load();
  let state = controller.getState();
  assert.equal(state.context.projectId, "p1");
  assert.equal(state.context.view, "timeline");
  assert.equal(state.context.playheadMs, 500);
  controller.changeView("animation");
  await new Promise((resolve) => setTimeout(resolve, 300));
  assert.equal(saved.length, 1);
  assert.equal(saved[0].view, "animation");
  assert.equal(saved[0].revisionId, "r7");
  assert.equal(saved[0].actorId, "alice");
});

test("workbench auto-restores the project with the newest Host project-card resume position", async () => {
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project: {
              project_id: "p1",
              name: "Older",
              head_revision_id: "r1",
              head_revision_number: 1,
            },
            resume_position: {
              revision_id: "r1",
              view: "storyboard",
              selection: { kind: "scene", scene_id: "scene-1" },
              playhead: { ticks: 0, timebase_num: 1, timebase_den: 1000 },
              updated_at_ms: 100,
            },
          },
          {
            project: {
              project_id: "p2",
              name: "Newer",
              head_revision_id: "r2",
              head_revision_number: 2,
            },
            resume_position: {
              revision_id: "r2",
              view: "animation",
              selection: { kind: "scene", scene_id: "scene-2" },
              playhead: { ticks: 250, timebase_num: 1, timebase_den: 1000 },
              updated_at_ms: 200,
            },
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async getResumePosition({ projectId }) {
      assert.equal(projectId, "p2");
      return {
        revisionId: "r2",
        view: "animation",
        selection: { kind: "scene", sceneId: "scene-2" },
        playheadMs: 250,
      };
    },
  };
  const controller = createWorkbench({
    bridge,
    document: new FakeDocument(),
    actorId: "alice",
    workspaceId: "ws1",
  });
  await controller.load();
  const state = controller.getState();
  assert.equal(state.context.projectId, "p2");
  assert.equal(state.context.view, "animation");
  assert.deepEqual(state.context.selection, {
    kind: "scene",
    sceneId: "scene-2",
  });
  assert.equal(state.context.playheadMs, 250);
});

test("new project form creates a real Host project and opens it", async () => {
  const document = new FakeDocument();
  let projects = [
    {
      project_id: "p1",
      name: "旧项目",
      head_revision_id: "r1",
      head_revision_number: 1,
    },
  ];
  const bridge = {
    async listProjects() {
      return { projects: projects.map((project) => ({ ...project })) };
    },
    async createProject({ name }) {
      const created = {
        project_id: "p2",
        name,
        head_revision_id: "r2",
        head_revision_number: 1,
      };
      projects = [...projects, created];
      return { project: created, initial_revision: { revision_id: "r2" } };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  const railProjects = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Projects",
  );
  railProjects.dispatch("click");
  assert.equal(document.root.className, "shell");
  const nameInput = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "New project name",
  );
  nameInput.value = "全新项目";
  nameInput.dispatch("input");
  const create = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Create project",
  );
  create.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  await controller.loadRevision();
  assert.equal(controller.getState().context.projectId, "p2");
  assert.equal(controller.getState().context.view, "brief");
  assert.equal(textOf(document.root).includes("全新项目"), true);
});

test("add scene button previews a real add_scene command for an empty project", async () => {
  const document = new FakeDocument();
  let request;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "空项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return { revision_id: "r7", composition: { scenes: [] } };
    },
    async previewChange(input) {
      request = input;
      return {
        proposal_id: "prop-add",
        base_revision_id: "r7",
        changed_objects: [{ kind: "scene", id: "scene-new" }],
        input_drafts: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  controller.changeView("animation");
  const addScene = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Add scene",
  );
  assert.ok(addScene);
  addScene.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(request.commands[0].command, "add_scene");
  assert.equal(request.commands[0].duration.ticks, 5);
  assert.equal(request.commands[0].duration.timebase_num, 1);
  assert.equal(request.commands[0].duration.timebase_den, 1);
});

test("add text layer button previews add_layer with user text", async () => {
  const document = new FakeDocument();
  let request;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "空项目",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listProjectAssets() {
      return [
        {
          reference: {
            asset_id: "asset-1",
            content_hash: "hash-1",
            purpose: "editing",
          },
          available: true,
        },
      ];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: {
          scenes: [
            {
              id: "scene-1",
              duration: {
                kind: "fixed",
                duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
              },
              layers: [],
            },
          ],
        },
      };
    },
    async previewChange(input) {
      request = input;
      return {
        proposal_id: "prop-layer",
        base_revision_id: "r7",
        changed_objects: [],
        input_drafts: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  await controller.loadProjectAssets();
  controller.changeView("animation");
  const newText = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "New text layer content",
  );
  assert.ok(newText);
  newText.value = "Hello layer";
  newText.dispatch("input");
  const addTextLayer = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Add text layer",
  );
  addTextLayer.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(request.commands[0].command, "add_layer");
  assert.equal(request.commands[0].scene_id, "scene-1");
  assert.equal(request.commands[0].layer.content.kind, "text");
  assert.equal(request.commands[0].layer.content.text, "Hello layer");
  assert.equal(request.commands[0].layer.opacity, 1);
  assert.equal(request.commands[0].layer.transform.scale_x, 1);
  const addRectLayer = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Add rectangle layer",
  );
  assert.ok(addRectLayer);
  addRectLayer.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(request.commands[0].command, "add_layer");
  assert.equal(request.commands[0].layer.content.kind, "rect");
  assert.equal(request.commands[0].layer.content.width, 480);
  assert.equal(request.commands[0].layer.content.height, 270);
  assert.equal(request.commands[0].layer.content.corner_radius, 12);
  const removeScene = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Remove selected scene",
  );
  assert.ok(removeScene);
  removeScene.dispatch("click");
  const dialog = () =>
    descendants(document.root).find(
      (node) =>
        node.getAttribute?.("role") === "dialog" &&
        node.getAttribute?.("aria-modal") === "true",
    );
  assert.ok(dialog());
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "modal.cancel",
  );
  let prevented = false;
  document.dispatch("keydown", {
    key: "Tab",
    preventDefault: () => {
      prevented = true;
    },
  });
  assert.equal(prevented, true);
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "modal.confirm",
  );
  document.dispatch("keydown", { key: "Tab", preventDefault: () => {} });
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "modal.cancel",
  );
  document.dispatch("keydown", {
    key: "Tab",
    shiftKey: true,
    preventDefault: () => {},
  });
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "modal.confirm",
  );
  document.dispatch("keydown", { key: "Escape", preventDefault: () => {} });
  assert.equal(dialog(), undefined);
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "scene.remove",
  );
  assert.equal(request.commands[0].command, "add_layer");
  const removeSceneAgain = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Remove selected scene",
  );
  removeSceneAgain.dispatch("click");
  const confirmRemove = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Continue to candidate",
  );
  assert.ok(confirmRemove);
  confirmRemove.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(request.commands[0].command, "remove_scene");
  assert.equal(request.commands[0].scene_id, "scene-1");
  const addImageLayer = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Add image layer",
  );
  assert.ok(addImageLayer);
  addImageLayer.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(request.commands[0].command, "add_layer");
  assert.equal(request.commands[0].layer.content.kind, "image");
  assert.equal(request.commands[0].layer.content.asset.asset_id, "asset-1");
  assert.equal(request.commands[0].layer.content.asset.content_hash, "hash-1");
  assert.equal(request.commands[0].layer.content.width, 640);
});

test("playback transport ticks keep focus in the selected text editor", async () => {
  const document = new FakeDocument();
  const originalSetInterval = globalThis.setInterval;
  const originalClearInterval = globalThis.clearInterval;
  let tick = null;
  let nextTimerId = 0;
  globalThis.setInterval = (fn) => {
    tick = fn;
    nextTimerId += 1;
    return nextTimerId;
  };
  globalThis.clearInterval = () => {
    tick = null;
  };
  try {
    const bridge = {
      async listProjects() {
        return {
          projects: [
            {
              project_id: "p1",
              name: "One",
              head_revision_id: "r7",
              head_revision_number: 7,
            },
          ],
        };
      },
      async listEditingDrafts() {
        return [];
      },
      async listNamedVersions() {
        return [];
      },
      async listProjectDeliveries() {
        return [];
      },
      async getRevision() {
        return {
          revision_id: "r7",
          composition: {
            scenes: [
              {
                id: "scene-1",
                duration: {
                  kind: "fixed",
                  duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
                },
                layers: [
                  { id: "layer-1", content: { kind: "text", text: "旧文本" } },
                ],
              },
            ],
          },
        };
      },
    };
    const controller = createWorkbench({ bridge, document, actorId: "alice" });
    await controller.load();
    controller.setLocale("en");
    await controller.switchProject(controller.getState().projects[0]);
    await controller.loadRevision();
    controller.changeView("animation");
    const textEditor = descendants(document.root).find(
      (node) =>
        node.tagName === "textarea" &&
        node.getAttribute("aria-label") === "Draft content",
    );
    assert.ok(textEditor);
    textEditor.focus();
    assert.equal(document.activeElement, textEditor);
    assert.equal(textEditor.getAttribute("data-focus-key"), "draft.input");
    const playButton = descendants(document.root).find(
      (node) =>
        node.tagName === "button" && node.getAttribute("aria-label") === "Play",
    );
    assert.ok(playButton);
    playButton.dispatch("click");
    assert.ok(tick);
    const focusedAfterPlay = document.activeElement;
    assert.equal(
      focusedAfterPlay.getAttribute("data-focus-key"),
      "draft.input",
    );
    assert.equal(focusedAfterPlay.tagName, "textarea");
    tick();
    assert.equal(document.activeElement, focusedAfterPlay);
    assert.equal(
      document.activeElement.getAttribute("data-focus-key"),
      "draft.input",
    );
    controller.destroy();
  } finally {
    globalThis.setInterval = originalSetInterval;
    globalThis.clearInterval = originalClearInterval;
  }
});

test("switching projects waits for an in-flight draft save to finish", async () => {
  const document = new FakeDocument();
  const projects = [
    {
      project_id: "p1",
      name: "One",
      head_revision_id: "r7",
      head_revision_number: 7,
    },
    {
      project_id: "p2",
      name: "Two",
      head_revision_id: "r8",
      head_revision_number: 8,
    },
  ];
  let resolveSave = null;
  const requests = [];
  let savedDrafts = [];
  const bridge = {
    async listProjects() {
      return { projects };
    },
    async listEditingDrafts({ projectId }) {
      return projectId === "p1" ? savedDrafts : [];
    },
    saveDraft(request) {
      requests.push(request);
      return new Promise((resolve) => {
        resolveSave = () => {
          savedDrafts = [
            {
              draft_id: "d1",
              draft_seq: 1,
              kind: "script",
              target: { kind: "project_root" },
              base_revision_id: request.baseRevisionId,
              payload: request.payload,
            },
          ];
          resolve({ draft_id: "d1", draft_seq: 1 });
        };
      });
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadDrafts();
  const draftInput = descendants(document.root).find(
    (node) =>
      node.tagName === "textarea" &&
      node.getAttribute("aria-label") === "Draft content",
  );
  assert.ok(draftInput);
  draftInput.value = "keep while saving";
  draftInput.dispatch("input");
  const saving = controller.saveDraftNow();
  assert.equal(requests.length, 1);
  assert.equal(requests[0].projectId, "p1");
  const switching = controller.switchProject(controller.getState().projects[1]);
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(controller.getState().context.projectId, "p1");
  assert.ok(resolveSave);
  resolveSave();
  await Promise.all([saving, switching]);
  assert.equal(controller.getState().context.projectId, "p2");
  assert.equal(requests.length, 1);
});

test("view-specific center surfaces and the collapsible left pane are real and independent", async () => {
  const document = new FakeDocument();
  let revisionReads = 0;
  let mutationCalls = 0;
  const bridge = {
    async resolveTimeline() {
      return resolvedTimelineFixture();
    },
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: {
          scenes: [
            {
              id: "scene-1",
              duration: {
                kind: "fixed",
                duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
              },
              layers: [
                { id: "layer-1", content: { kind: "text", text: "旧文本" } },
              ],
            },
          ],
          tracks: [],
        },
      };
    },
  };
  const originalGetRevision = bridge.getRevision;
  bridge.getRevision = async () => {
    revisionReads += 1;
    return await originalGetRevision();
  };
  bridge.previewChange = async () => {
    mutationCalls += 1;
    throw new Error("preview must not run during view navigation");
  };
  bridge.adoptProposal = async () => {
    mutationCalls += 1;
    throw new Error("adopt must not run during view navigation");
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  assert.equal(document.root.className, "shell workbench-mode");
  assert.equal(document.root.getAttribute("data-theme"), "dark");
  assert.equal(document.root.getAttribute("data-expert"), "false");
  const baselineRevision = await bridge.getRevision();
  const baselineHash = createHash("sha256")
    .update(JSON.stringify(baselineRevision.composition))
    .digest("hex");
  const readsBefore = revisionReads;
  const hasClass = (name) =>
    descendants(document.root).some((node) => node.className === name);
  const leftPane = () =>
    descendants(document.root).find(
      (node) => node.id === "workbench-left-pane",
    );
  const leftToggle = () =>
    descendants(document.root).find(
      (node) => node.getAttribute("data-focus-key") === "left.toggle",
    );
  const inspectorHead = () =>
    descendants(document.root).find(
      (node) => node.className === "inspector-head",
    );
  const inspectorBody = () =>
    descendants(document.root).find(
      (node) => node.className === "inspector-body",
    );
  assert.equal(hasClass("creative-surface brief-workspace"), true);
  assert.equal(hasClass("previewtoolbar"), false);
  assert.ok(leftPane());
  assert.equal(leftToggle().getAttribute("aria-expanded"), "true");
  const openStoryboard = descendants(document.root).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Open storyboard",
  );
  assert.ok(openStoryboard);
  openStoryboard.dispatch("click");
  assert.equal(hasClass("script-workspace"), true);
  assert.ok(inspectorHead());
  assert.ok(inspectorBody());
  controller.changeView("brief");
  controller.changeView("storyboard");
  assert.equal(hasClass("script-workspace"), true);
  assert.equal(hasClass("previewtoolbar"), false);
  assert.equal(leftPane(), undefined);
  assert.equal(leftToggle().getAttribute("aria-expanded"), "false");
  leftToggle().dispatch("click");
  assert.ok(leftPane());
  assert.equal(leftToggle().getAttribute("aria-expanded"), "true");
  leftToggle().dispatch("click");
  assert.equal(leftPane(), undefined);
  controller.changeView("animation");
  assert.equal(hasClass("previewtoolbar"), true);
  assert.ok(inspectorHead());
  assert.ok(inspectorBody());
  assert.equal(textOf(inspectorHead()).includes("Inspector"), true);
  assert.equal(hasClass("script-workspace"), false);
  assert.equal(hasClass("timeline"), false);
  assert.ok(leftPane());
  controller.changeView("timeline");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(hasClass("previewtoolbar"), true);
  assert.ok(inspectorHead());
  assert.ok(inspectorBody());
  assert.equal(textOf(inspectorHead()).includes("Inspector"), true);
  assert.equal(hasClass("timeline"), true);
  assert.ok(inspectorHead());
  assert.ok(inspectorBody());
  assert.equal(textOf(inspectorHead()).includes("Inspector"), true);
  controller.changeView("brief");
  assert.equal(hasClass("creative-surface brief-workspace"), true);
  assert.ok(inspectorHead());
  assert.ok(inspectorBody());
  const themeToggle = descendants(document.root).find(
    (node) => node.getAttribute("data-focus-key") === "theme.toggle",
  );
  assert.ok(themeToggle);
  themeToggle.dispatch("click");
  assert.equal(document.root.getAttribute("data-theme"), "light");
  const expertToggle = descendants(document.root).find(
    (node) => node.getAttribute("data-focus-key") === "expert.toggle",
  );
  assert.ok(expertToggle);
  expertToggle.dispatch("click");
  assert.equal(document.root.getAttribute("data-expert"), "true");
  const afterRevision = await bridge.getRevision();
  const afterHash = createHash("sha256")
    .update(JSON.stringify(afterRevision.composition))
    .digest("hex");
  assert.equal(afterHash, baselineHash);
  assert.equal(revisionReads, readsBefore + 1);
  assert.equal(mutationCalls, 0);
  assert.equal(controller.getState().context.revisionId, "r7");
});

test("project bar back button opens My projects without changing the active project", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
          {
            project_id: "p2",
            name: "Two",
            head_revision_id: "r8",
            head_revision_number: 8,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return { revision_id: "r7", composition: { scenes: [] } };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  assert.equal(
    descendants(document.root).filter(
      (node) =>
        node.tagName === "select" &&
        node.getAttribute("aria-label") === "Projects",
    ).length,
    0,
  );
  const back = descendants(document.root).find(
    (node) =>
      node.tagName === "button" &&
      node.getAttribute("aria-label") === "Back to projects",
  );
  assert.ok(back);
  back.dispatch("click");
  assert.equal(textOf(document.root).includes("My projects"), true);
  assert.equal(controller.getState().context.projectId, "p1");
  const workbench = descendants(document.root).find(
    (node) => node.tagName === "button" && node.textContent === "Workbench",
  );
  assert.ok(workbench);
  workbench.dispatch("click");
  assert.equal(controller.getState().context.projectId, "p1");
  assert.equal(textOf(document.root).includes("Revision 7"), true);
});

test("timeline track clip selection uses the working Host composition selection", async () => {
  const document = new FakeDocument();
  const bridge = {
    async resolveTimeline() {
      return resolvedTimelineFixture({
        total: 9,
        tracks: [
          {
            id: "audio-1",
            kind: "audio",
            z_order: 0,
            muted: false,
            locked: false,
            clips: [
              {
                item_id: "clip-1",
                source: { kind: "scene", scene_id: "scene-1" },
                start: rationalTime(0),
                end: rationalTime(2),
                duration: rationalTime(2),
              },
            ],
          },
        ],
      });
    },
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: {
          scenes: [
            {
              id: "scene-1",
              duration: {
                kind: "fixed",
                duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
              },
              layers: [],
            },
          ],
          primary_scene_track: {
            id: "primary",
            placement: { mode: "sequential", ordered_refs: ["scene-1"] },
          },
          tracks: [
            {
              id: "audio-1",
              kind: "audio",
              z_order: 0,
              items: [
                {
                  id: "clip-1",
                  source: { kind: "scene", scene_id: "scene-1" },
                  start: { ticks: 0, timebase_num: 1, timebase_den: 1 },
                  duration: { ticks: 2, timebase_num: 1, timebase_den: 1 },
                },
              ],
            },
          ],
        },
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  controller.changeView("timeline");
  await new Promise((resolve) => setTimeout(resolve, 0));
  const nodes = [];
  const visit = (node) => {
    nodes.push(node);
    for (const child of node.children ?? []) visit(child);
  };
  visit(document.root);
  const timeline = nodes.find((node) => node.className === "timeline");
  assert.ok(timeline);
  const scrub = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Playhead (seconds)",
  );
  assert.equal(scrub.max, "9");
  const clips = nodes.filter(
    (node) => node.className === "track-clip" && node.tagName === "button",
  );
  assert.equal(clips.length, 2);
  clips[1].dispatch("click");
  const selection = controller.getState().context.selection;
  assert.equal(selection.kind, "clip");
  assert.equal(selection.trackId, "audio-1");
  assert.equal(selection.clipId, "clip-1");
});

test("workspace statusbar is persistent and feedback renders as a dismissible global toast", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listChecks() {
      throw new Error("checks unavailable");
    },
    async getRevision() {
      return { revision_id: "r7", composition: { scenes: [] } };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  let nodes = descendants(document.root);
  const statusbar = nodes.find((node) => node.className === "statusbar");
  assert.ok(statusbar);
  assert.equal(statusbar.getAttribute("role"), "contentinfo");
  assert.equal(textOf(statusbar).includes("Workspace"), true);
  assert.equal(
    textOf(statusbar).includes("local-user") ||
      textOf(statusbar).includes("alice"),
    true,
  );
  assert.equal(textOf(statusbar).includes("Revision 7"), true);
  await controller.loadChecks();
  nodes = descendants(document.root);
  const toast = nodes.find((node) => node.className === "feedback-toast");
  assert.ok(toast);
  assert.equal(toast.getAttribute("role"), "status");
  assert.equal(toast.getAttribute("aria-live"), "polite");
  assert.equal(toast.parent, document.root);
  const dismiss = descendants(toast).find(
    (node) =>
      node.tagName === "button" &&
      node.getAttribute("aria-label") === "Dismiss message",
  );
  assert.ok(dismiss);
  dismiss.dispatch("click");
  nodes = descendants(document.root);
  assert.equal(
    nodes.some((node) => node.className === "feedback-toast"),
    false,
  );
  assert.ok(nodes.some((node) => node.className === "statusbar"));
});

test("assistant can be pinned into the right column and closing resets the pin", async () => {
  const document = new FakeDocument();
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return { revision_id: "r7", composition: { scenes: [] } };
    },
  };
  const controller = createWorkbench({
    bridge,
    document,
    actorId: "alice",
    storage: configuredAiStorage(),
  });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  let nodes = descendants(document.root);
  const openAssistant = nodes.find(
    (node) => node.tagName === "button" && node.textContent === "AI assistant",
  );
  assert.ok(openAssistant);
  openAssistant.dispatch("click");
  nodes = descendants(document.root);
  const drawer = () =>
    descendants(document.root).find((node) =>
      String(node.className ?? "").startsWith("assistant-drawer"),
    );
  const editorbody = () =>
    descendants(document.root).find((node) => node.tagName === "main");
  assert.equal(drawer().className, "assistant-drawer is-entering");
  assert.equal(
    String(editorbody().className).includes("assistant-pinned"),
    false,
  );
  const pin = descendants(drawer()).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Pin to the right",
  );
  assert.ok(pin);
  pin.dispatch("click");
  assert.equal(drawer().className, "assistant-drawer pinned");
  assert.equal(
    String(editorbody().className).includes("assistant-pinned"),
    true,
  );
  assert.ok(
    descendants(drawer()).some(
      (node) => node.tagName === "button" && node.textContent === "Unpin",
    ),
  );
  const close = descendants(drawer()).find(
    (node) =>
      node.tagName === "button" && node.textContent === "Close assistant",
  );
  assert.ok(close);
  close.dispatch("click");
  assert.equal(drawer(), undefined);
  assert.equal(
    String(editorbody().className).includes("assistant-pinned"),
    false,
  );
  assert.ok(
    descendants(document.root).some(
      (node) =>
        node.tagName === "button" && node.textContent === "AI assistant",
    ),
  );
});

test("brief form saves the video goal through metadata CAS and refreshes the project", async () => {
  const document = new FakeDocument();
  let projects = [
    {
      project_id: "p1",
      name: "One",
      head_revision_id: "r7",
      head_revision_number: 7,
      metadata_version: 2,
      goal: {
        title: "Old goal",
        description: "Old description",
        target_fps: { num: 30, den: 1 },
        target_width: 1920,
        target_height: 1080,
      },
    },
  ];
  const calls = [];
  const bridge = {
    async listProjects() {
      return { projects };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return { revision_id: "r7", composition: { scenes: [] } };
    },
    async updateProjectGoal(args) {
      calls.push(args);
      projects = [
        {
          ...projects[0],
          metadata_version: args.expectedMetadataVersion + 1,
          goal: args.goal,
        },
      ];
      return { ...projects[0] };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  let nodes = descendants(document.root);
  const title = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Goal title",
  );
  assert.ok(title);
  assert.equal(title.value, "Old goal");
  title.value = "New goal";
  title.dispatch("input");
  nodes = descendants(document.root);
  const duration = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Target duration (seconds)",
  );
  assert.ok(duration);
  duration.value = "45";
  duration.dispatch("input");
  nodes = descendants(document.root);
  const save = nodes.find(
    (node) =>
      node.tagName === "button" && node.textContent === "Save video goal",
  );
  assert.ok(save);
  save.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(calls.length, 1);
  assert.equal(calls[0].expectedMetadataVersion, 2);
  assert.equal(calls[0].goal.title, "New goal");
  assert.deepEqual(calls[0].goal.target_duration, {
    ticks: 45000,
    timebase_num: 1,
    timebase_den: 1000,
  });
  const state = controller.getState();
  assert.equal(state.projects[0].goal.title, "New goal");
  assert.equal(state.projects[0].metadataVersion, 3);
  assert.equal(textOf(document.root).includes("Video goal saved"), true);
});

test("timeline clip timing edits preview a real set_track_item_timing command", async () => {
  const document = new FakeDocument();
  const previewRequests = [];
  const resolvedTracks = [
    {
      id: "audio-1",
      kind: "audio",
      z_order: 0,
      muted: false,
      locked: false,
      clips: [
        {
          item_id: "clip-1",
          source: { kind: "scene", scene_id: "scene-1" },
          start: rationalTime(0),
          end: rationalTime(2),
          duration: rationalTime(2),
        },
      ],
    },
  ];
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: {
          scenes: [
            {
              id: "scene-1",
              duration: { kind: "fixed", duration: rationalTime(5) },
              layers: [],
            },
          ],
          primary_scene_track: {
            id: "primary",
            placement: { mode: "sequential", ordered_refs: ["scene-1"] },
          },
          tracks: [
            {
              id: "audio-1",
              kind: "audio",
              z_order: 0,
              muted: false,
              locked: false,
              items: [
                {
                  id: "clip-1",
                  source: { kind: "scene", scene_id: "scene-1" },
                  start: rationalTime(0),
                  duration: rationalTime(2),
                },
              ],
            },
          ],
        },
      };
    },
    async resolveTimeline() {
      return resolvedTimelineFixture({ tracks: resolvedTracks });
    },
    async previewChange(request) {
      previewRequests.push(request);
      return {
        proposal_id: "prop-1",
        base_revision_id: "r7",
        changed_objects: [{ kind: "track_item", id: "clip-1" }],
        affected_scene_ids: ["scene-1"],
        warnings: [],
        input_drafts: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  controller.changeView("timeline");
  await new Promise((resolve) => setTimeout(resolve, 0));
  let nodes = descendants(document.root);
  const clips = nodes.filter(
    (node) => node.className === "track-clip" && node.tagName === "button",
  );
  assert.equal(clips.length, 2);
  clips[1].dispatch("click");
  nodes = descendants(document.root);
  const startInput = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Start seconds",
  );
  const durationInput = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Duration (seconds)",
  );
  assert.ok(startInput);
  assert.ok(durationInput);
  assert.equal(startInput.value, "0");
  assert.equal(durationInput.value, "2");
  let dragNodes = descendants(document.root);
  const dragClip = dragNodes.filter(
    (node) => node.className === "track-clip" && node.tagName === "button",
  )[1];
  dragClip.parent.getBoundingClientRect = () => ({ width: 500 });
  dragClip.dispatch("pointerdown", { button: 0, pointerId: 1, clientX: 100 });
  dragClip.dispatch("pointermove", { pointerId: 1, clientX: 250 });
  dragClip.dispatch("pointerup", { pointerId: 1, clientX: 250 });
  dragNodes = descendants(document.root);
  const draggedStartInput = dragNodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Start seconds",
  );
  assert.equal(draggedStartInput.value, "1.5");
  const draggedClip = dragNodes.filter(
    (node) => node.className === "track-clip" && node.tagName === "button",
  )[1];
  assert.equal(draggedClip.textContent.includes("from 1.5s"), true);
  assert.equal(
    draggedClip.getAttribute("style").includes("left:30.000%"),
    true,
  );
  draggedClip.focus();
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "timeline.clip.audio-1.clip-1",
  );
  draggedClip.dispatch("keydown", { key: "ArrowRight" });
  dragNodes = descendants(document.root);
  assert.equal(
    dragNodes.find(
      (node) =>
        node.tagName === "input" &&
        node.getAttribute("aria-label") === "Start seconds",
    ).value,
    "1.6",
  );
  assert.equal(
    document.activeElement.getAttribute("data-focus-key"),
    "timeline.clip.audio-1.clip-1",
  );
  document.activeElement.dispatch("keydown", { key: "ArrowLeft" });
  dragNodes = descendants(document.root);
  assert.equal(
    dragNodes.find(
      (node) =>
        node.tagName === "input" &&
        node.getAttribute("aria-label") === "Start seconds",
    ).value,
    "1.5",
  );
  startInput.value = "1.5";
  startInput.dispatch("input");
  durationInput.value = "2.25";
  durationInput.dispatch("input");
  nodes = descendants(document.root);
  nodes
    .find(
      (node) =>
        node.tagName === "button" &&
        node.textContent === "Preview timing change",
    )
    .dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(previewRequests.length, 1);
  assert.equal(previewRequests[0].commands[0].command, "set_track_item_timing");
  assert.equal(previewRequests[0].commands[0].track_id, "audio-1");
  assert.equal(previewRequests[0].commands[0].item_id, "clip-1");
  assert.deepEqual(previewRequests[0].commands[0].start, {
    ticks: 1500,
    timebase_num: 1,
    timebase_den: 1000,
  });
  assert.deepEqual(previewRequests[0].commands[0].duration, {
    ticks: 2250,
    timebase_num: 1,
    timebase_den: 1000,
  });
  assert.deepEqual(previewRequests[0].targets, [{ kind: "project_root" }]);
  assert.equal(
    textOf(document.root).includes(
      "Timing change: start 0 → 1.5s · duration 2 → 2.25s",
    ),
    true,
  );
  nodes = descendants(document.root);
  const sourceStartInput = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Source in point (seconds)",
  );
  const sourceEndInput = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Source out point (seconds)",
  );
  assert.ok(sourceStartInput);
  assert.ok(sourceEndInput);
  assert.equal(sourceStartInput.value, "");
  sourceStartInput.value = "0.25";
  sourceStartInput.dispatch("input");
  sourceEndInput.value = "1.75";
  sourceEndInput.dispatch("input");
  nodes = descendants(document.root);
  nodes
    .find(
      (node) =>
        node.tagName === "button" &&
        node.textContent === "Preview source range",
    )
    .dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(previewRequests.length, 2);
  assert.equal(
    previewRequests[1].commands[0].command,
    "set_track_item_source_range",
  );
  assert.deepEqual(previewRequests[1].commands[0].source_range, {
    start: { ticks: 250, timebase_num: 1, timebase_den: 1000 },
    end: { ticks: 1750, timebase_num: 1, timebase_den: 1000 },
  });
  assert.equal(
    textOf(document.root).includes("Source range: — → 0.25s · — → 1.75s"),
    true,
  );
  nodes = descendants(document.root);
  const muteInput = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Mute track",
  );
  const lockInput = nodes.find(
    (node) =>
      node.tagName === "input" &&
      node.getAttribute("aria-label") === "Lock track",
  );
  assert.ok(muteInput);
  assert.ok(lockInput);
  assert.equal(muteInput.checked, false);
  assert.equal(lockInput.checked, false);
  muteInput.checked = true;
  muteInput.dispatch("change");
  lockInput.checked = true;
  lockInput.dispatch("change");
  nodes = descendants(document.root);
  nodes
    .find(
      (node) =>
        node.tagName === "button" &&
        node.textContent === "Preview track properties",
    )
    .dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(previewRequests.length, 3);
  assert.deepEqual(previewRequests[2].commands[0], {
    command: "set_track_flags",
    track_id: "audio-1",
    muted: true,
    locked: true,
  });
  assert.equal(
    textOf(document.root).includes(
      "Track properties: mute off → on · lock off → on",
    ),
    true,
  );
  nodes = descendants(document.root);
  const addCaptionTrack = nodes.find(
    (node) =>
      node.tagName === "button" && node.textContent === "Add caption track",
  );
  assert.ok(addCaptionTrack);
  addCaptionTrack.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(previewRequests.length, 4);
  assert.equal(previewRequests[3].commands[0].command, "add_track");
  assert.equal(previewRequests[3].commands[0].track.kind, "caption");
  assert.equal(previewRequests[3].commands[0].track.z_order, 1);
  assert.deepEqual(previewRequests[3].commands[0].track.items, []);
  nodes = descendants(document.root);
  const removeAudioTrack = nodes.find(
    (node) =>
      node.tagName === "button" &&
      node.textContent === "Remove Narration track",
  );
  assert.ok(removeAudioTrack);
  removeAudioTrack.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(previewRequests.length, 5);
  assert.deepEqual(previewRequests[4].commands[0], {
    command: "remove_track",
    track_id: "audio-1",
  });
  nodes = descendants(document.root);
  const removeClip = nodes.find(
    (node) =>
      node.tagName === "button" && node.textContent === "Remove selected clip",
  );
  assert.ok(removeClip);
  removeClip.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(previewRequests.length, 6);
  assert.deepEqual(previewRequests[5].commands[0], {
    command: "remove_track_item",
    track_id: "audio-1",
    item_id: "clip-1",
  });
});

test("timeline asset binding uses the project asset library and previews add_track_item", async () => {
  const document = new FakeDocument();
  const previewRequests = [];
  let librarySearches = 0;
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: "r7",
            head_revision_number: 7,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listProjectAssets() {
      return [
        {
          reference: {
            asset_id: "asset-audio",
            content_hash: "hash-audio",
            purpose: "editing",
          },
          available: true,
        },
      ];
    },
    async searchAssetLibrary() {
      librarySearches += 1;
      return [
        {
          asset: {
            asset_id: "asset-audio",
            content_hash: "hash-audio",
            original_name: "narration.wav",
            media_type: "audio/wav",
            byte_len: 100,
          },
          access_scope: { kind: "workspace" },
          available: true,
        },
      ];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: {
          scenes: [
            {
              id: "scene-1",
              duration: { kind: "fixed", duration: rationalTime(5) },
              layers: [],
            },
          ],
          primary_scene_track: {
            id: "primary",
            placement: { mode: "sequential", ordered_refs: ["scene-1"] },
          },
          tracks: [
            {
              id: "audio-1",
              kind: "audio",
              z_order: 0,
              muted: false,
              locked: false,
              items: [],
            },
          ],
        },
      };
    },
    async resolveTimeline() {
      return resolvedTimelineFixture({
        tracks: [
          {
            id: "audio-1",
            kind: "audio",
            z_order: 0,
            muted: false,
            locked: false,
            clips: [],
          },
        ],
      });
    },
    async previewChange(request) {
      previewRequests.push(request);
      return {
        proposal_id: "prop-1",
        base_revision_id: "r7",
        changed_objects: [{ kind: "track_item", id: "clip-1" }],
        affected_scene_ids: [],
        warnings: [],
        input_drafts: [],
      };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  controller.changeView("timeline");
  await new Promise((resolve) => setTimeout(resolve, 20));
  let nodes = descendants(document.root);
  assert.ok(librarySearches >= 1);
  const bind = nodes.find(
    (node) =>
      node.tagName === "button" && node.textContent === "Bind narration.wav",
  );
  assert.ok(bind);
  bind.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(previewRequests.length, 1);
  const command = previewRequests[0].commands[0];
  assert.equal(command.command, "add_track_item");
  assert.equal(command.track_id, "audio-1");
  assert.deepEqual(command.item.source, {
    kind: "asset",
    asset: { asset_id: "asset-audio", content_hash: "hash-audio" },
  });
  assert.deepEqual(command.item.duration, {
    ticks: 5000,
    timebase_num: 1,
    timebase_den: 1000,
  });
  assert.deepEqual(command.item.start, {
    ticks: 0,
    timebase_num: 1,
    timebase_den: 1000,
  });
});

test("Ctrl/Cmd+Z and Ctrl+Y drive undo and redo unless focus is inside a text field", async () => {
  const document = new FakeDocument();
  const rt = (ticks) => ({ ticks, timebase_num: 1, timebase_den: 1 });
  let revision = 7;
  let duration = rt(5);
  const previews = [];
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: `r${revision}`,
            head_revision_number: revision,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listProjectAssets() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: `r${revision}`,
        composition: {
          scenes: [
            {
              id: "scene-1",
              duration: { kind: "fixed", duration: rt(duration.ticks) },
              layers: [],
              animations: [],
            },
          ],
          primary_scene_track: {
            id: "primary",
            placement: {
              mode: "sequential",
              ordered_refs: ["scene-1"],
              constraints: [],
            },
          },
          tracks: [],
        },
      };
    },
    async previewChange(request) {
      previews.push(request);
      return {
        proposal_id: `prop-${previews.length}`,
        base_revision_id: `r${revision}`,
        changed_objects: [{}],
        input_drafts: [],
      };
    },
    async adoptProposal() {
      const command = previews.at(-1)?.commands?.[0];
      if (command?.command === "set_scene_duration")
        duration = command.duration;
      revision += 1;
      return { unchanged: false, revision: { revision_id: `r${revision}` } };
    },
  };
  const controller = createWorkbench({ bridge, document, actorId: "alice" });
  await controller.load();
  controller.setLocale("en");
  await controller.switchProject(controller.getState().projects[0]);
  await controller.loadRevision();
  controller.changeView("animation");
  controller.select({ kind: "scene", sceneId: "scene-1" });
  const durationInput = descendants(document.root).find(
    (node) =>
      node.tagName === "input" &&
      /Scene duration|场景时长/.test(node.getAttribute("aria-label") ?? ""),
  );
  assert.ok(durationInput);
  assert.equal(durationInput.value, "5");
  durationInput.value = "6";
  durationInput.dispatch("input");
  await controller.previewSceneDuration({
    id: "scene-1",
    duration: { kind: "fixed", duration: rt(5) },
  });
  await controller.adoptCandidate();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(controller.getState().context.revisionNumber, 8);

  document.dispatch("keydown", {
    key: "z",
    ctrlKey: true,
    target: { tagName: "INPUT" },
  });
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(controller.getState().context.revisionNumber, 8);

  document.dispatch("keydown", {
    key: "z",
    ctrlKey: true,
    target: { tagName: "DIV" },
  });
  await new Promise((resolve) => setTimeout(resolve, 30));
  assert.equal(controller.getState().context.revisionNumber, 9);
  assert.equal(previews.at(-1).commands[0].duration.ticks, 5);
  assert.equal(
    textOf(document.root).includes("Undid one change in a new Revision."),
    true,
  );

  document.dispatch("keydown", {
    key: "y",
    ctrlKey: true,
    target: { tagName: "DIV" },
  });
  await new Promise((resolve) => setTimeout(resolve, 30));
  assert.equal(controller.getState().context.revisionNumber, 10);
  assert.equal(previews.at(-1).commands[0].duration.ticks, 6);
  assert.equal(
    textOf(document.root).includes("Redid one change in a new Revision."),
    true,
  );

  document.dispatch("keydown", {
    key: "z",
    ctrlKey: true,
    target: { tagName: "DIV" },
  });
  await new Promise((resolve) => setTimeout(resolve, 30));
  assert.equal(controller.getState().context.revisionNumber, 11);
  document.dispatch("keydown", {
    key: "z",
    ctrlKey: true,
    shiftKey: true,
    target: { tagName: "DIV" },
  });
  await new Promise((resolve) => setTimeout(resolve, 30));
  assert.equal(controller.getState().context.revisionNumber, 12);
});

test("workbench rehydrates undo history after restart only for the matching revision", async () => {
  const rt = (ticks) => ({ ticks, timebase_num: 1, timebase_den: 1 });
  let revision = 7;
  let duration = 5;
  const previews = [];
  const values = new Map();
  const storage = {
    getItem(key) {
      return values.has(key) ? values.get(key) : null;
    },
    setItem(key, value) {
      values.set(key, String(value));
    },
  };
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "One",
            head_revision_id: `r${revision}`,
            head_revision_number: revision,
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async listProjectAssets() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: `r${revision}`,
        composition: {
          scenes: [
            {
              id: "scene-1",
              duration: { kind: "fixed", duration: rt(duration) },
              layers: [],
              animations: [],
            },
          ],
          primary_scene_track: {
            id: "primary",
            placement: {
              mode: "sequential",
              ordered_refs: ["scene-1"],
              constraints: [],
            },
          },
          tracks: [],
        },
      };
    },
    async previewChange(request) {
      previews.push(request);
      return {
        proposal_id: `prop-${previews.length}`,
        base_revision_id: `r${revision}`,
        changed_objects: [{}],
        input_drafts: [],
      };
    },
    async adoptProposal() {
      const command = previews.at(-1)?.commands?.[0];
      if (command?.command === "set_scene_duration")
        duration = command.duration.ticks;
      revision += 1;
      return { unchanged: false, revision: { revision_id: `r${revision}` } };
    },
  };
  const firstDoc = new FakeDocument();
  const first = createWorkbench({
    bridge,
    document: firstDoc,
    actorId: "alice",
    storage,
  });
  await first.load();
  first.setLocale("en");
  await first.switchProject(first.getState().projects[0]);
  await first.loadRevision();
  first.changeView("animation");
  first.select({ kind: "scene", sceneId: "scene-1" });
  const durationInput = descendants(firstDoc.root).find(
    (node) =>
      node.tagName === "input" &&
      /Scene duration|场景时长/.test(node.getAttribute("aria-label") ?? ""),
  );
  durationInput.value = "6";
  durationInput.dispatch("input");
  await first.previewSceneDuration({
    id: "scene-1",
    duration: { kind: "fixed", duration: rt(5) },
  });
  await first.adoptCandidate();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(first.getState().context.revisionNumber, 8);

  const secondDoc = new FakeDocument();
  const second = createWorkbench({
    bridge,
    document: secondDoc,
    actorId: "alice",
    storage,
  });
  await second.load();
  second.setLocale("en");
  await second.switchProject(second.getState().projects[0]);
  await second.loadRevision();
  await new Promise((resolve) => setTimeout(resolve, 0));
  const undo = descendants(secondDoc.root).find(
    (node) =>
      node.tagName === "button" && node.getAttribute("aria-label") === "Undo",
  );
  assert.ok(undo);
  assert.equal(undo.disabled, false);
  undo.dispatch("click");
  await new Promise((resolve) => setTimeout(resolve, 50));
  assert.equal(second.getState().context.revisionNumber, 9);
  assert.equal(previews.at(-1).commands[0].duration.ticks, 5);
});

test("all four views fall back safely without writes when the selected layer disappears", async () => {
  for (const view of ["brief", "storyboard", "animation", "timeline"]) {
    const document = new FakeDocument();
    let mutationCalls = 0;
    let currentRevision = {
      revision_id: "r1",
      composition: {
        scenes: [
          {
            id: "scene-1",
            duration: {
              kind: "fixed",
              duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
            },
            layers: [{ id: "layer-1", content: { kind: "text", text: "Old" } }],
          },
        ],
        tracks: [],
      },
    };
    const bridge = {
      async resolveTimeline() {
        return resolvedTimelineFixture({ revisionId: "r1" });
      },
      async listProjects() {
        return {
          projects: [
            {
              project_id: "p1",
              name: "One",
              head_revision_id: "r1",
              head_revision_number: 1,
            },
          ],
        };
      },
      async listEditingDrafts() {
        return [];
      },
      async listNamedVersions() {
        return [];
      },
      async listProjectDeliveries() {
        return [];
      },
      async getRevision() {
        return currentRevision;
      },
      async previewChange() {
        mutationCalls += 1;
        throw new Error("preview must not run for missing target");
      },
      async adoptProposal() {
        mutationCalls += 1;
        throw new Error("adopt must not run for missing target");
      },
    };
    const controller = createWorkbench({ bridge, document, actorId: "alice" });
    await controller.load();
    controller.setLocale("en");
    await controller.switchProject(controller.getState().projects[0]);
    await controller.loadRevision();
    controller.changeView(view);
    await new Promise((resolve) => setTimeout(resolve, 0));
    controller.select({
      kind: "object",
      sceneId: "scene-1",
      objectId: "layer-1",
    });
    assert.deepEqual(controller.getState().context.selection, {
      kind: "object",
      sceneId: "scene-1",
      objectId: "layer-1",
    });
    currentRevision = {
      revision_id: "r2",
      composition: {
        scenes: [
          {
            id: "scene-1",
            duration: {
              kind: "fixed",
              duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
            },
            layers: [],
          },
        ],
        tracks: [],
      },
    };
    await controller.loadRevision();
    assert.deepEqual(controller.getState().context.selection, {
      kind: "scene",
      sceneId: "scene-1",
    });
    assert.equal(controller.getState().context.view, view);
    assert.equal(
      textOf(document.root).includes("The selected target no longer exists"),
      true,
    );
    assert.equal(mutationCalls, 0);
  }
});

test("all four views handle missing scene, missing scene object, missing clip and none without writes", async () => {
  const baseRevision = () => ({
    revision_id: "r1",
    composition: {
      scenes: [
        {
          id: "scene-1",
          duration: {
            kind: "fixed",
            duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
          },
          layers: [],
        },
        {
          id: "scene-2",
          duration: {
            kind: "fixed",
            duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
          },
          layers: [{ id: "layer-2", content: { kind: "text", text: "Two" } }],
        },
      ],
      tracks: [{ id: "track-1", items: [{ id: "clip-1" }] }],
    },
  });
  for (const view of ["brief", "storyboard", "animation", "timeline"]) {
    for (const failure of [
      "missing-scene",
      "missing-scene-object",
      "missing-clip",
      "none",
    ]) {
      const document = new FakeDocument();
      let mutationCalls = 0;
      let currentRevision = baseRevision();
      const bridge = {
        async resolveTimeline() {
          return resolvedTimelineFixture({ revisionId: "r1" });
        },
        async listProjects() {
          return {
            projects: [
              {
                project_id: "p1",
                name: "One",
                head_revision_id: "r1",
                head_revision_number: 1,
              },
            ],
          };
        },
        async listEditingDrafts() {
          return [];
        },
        async listNamedVersions() {
          return [];
        },
        async listProjectDeliveries() {
          return [];
        },
        async getRevision() {
          return currentRevision;
        },
        async previewChange() {
          mutationCalls += 1;
          throw new Error("preview must not run for missing target");
        },
        async adoptProposal() {
          mutationCalls += 1;
          throw new Error("adopt must not run for missing target");
        },
      };
      const controller = createWorkbench({
        bridge,
        document,
        actorId: "alice",
      });
      await controller.load();
      controller.setLocale("en");
      await controller.switchProject(controller.getState().projects[0]);
      await controller.loadRevision();
      controller.changeView(view);
      await new Promise((resolve) => setTimeout(resolve, 0));
      const selection =
        failure === "missing-scene"
          ? { kind: "scene", sceneId: "scene-2" }
          : failure === "missing-scene-object"
            ? { kind: "object", sceneId: "scene-2", objectId: "layer-2" }
            : failure === "missing-clip"
              ? { kind: "clip", trackId: "track-1", clipId: "clip-1" }
              : { kind: "none" };
      controller.select(selection);
      assert.deepEqual(controller.getState().context.selection, selection);
      currentRevision = baseRevision();
      currentRevision.revision_id = "r2";
      if (failure === "missing-scene" || failure === "missing-scene-object") {
        currentRevision.composition.scenes = [
          currentRevision.composition.scenes[0],
        ];
      }
      if (failure === "missing-clip") {
        currentRevision.composition.tracks = [{ id: "track-1", items: [] }];
      }
      await controller.loadRevision();
      const expected =
        failure === "missing-clip" || failure === "none"
          ? { kind: "none" }
          : { kind: "scene", sceneId: "scene-1" };
      assert.deepEqual(controller.getState().context.selection, expected);
      assert.equal(controller.getState().context.view, view);
      assert.equal(
        textOf(document.root).includes("The selected target no longer exists"),
        failure !== "none",
      );
      assert.equal(mutationCalls, 0);
    }
  }
});

test("animation view consumes a ready real preview frame and falls back when fonts are missing", async () => {
  const document = new FakeDocument();
  const hash = "c".repeat(64);
  const previewRequests = [];
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r7",
            head_revision_number: 7,
            goal: { title: "演示目标", target_fps: { num: 30, den: 1 } },
          },
        ],
      };
    },
    async listEditingDrafts() {
      return [];
    },
    async listNamedVersions() {
      return [];
    },
    async listProjectDeliveries() {
      return [];
    },
    async getRevision() {
      return {
        revision_id: "r7",
        composition: {
          canvas: { width: 1920, height: 1080 },
          primary_scene_track: {
            id: "primary-track",
            placement: {
              mode: "sequential",
              ordered_refs: ["scene-1", "scene-2"],
            },
          },
          tracks: [],
          scenes: [
            {
              id: "scene-1",
              duration: {
                kind: "fixed",
                duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
              },
              layers: [
                {
                  id: "layer-1",
                  opacity: 1,
                  transform: {
                    x: 0,
                    y: 0,
                    scale_x: 1,
                    scale_y: 1,
                    rotation_deg: 0,
                  },
                  content: { kind: "text", text: "第一镜" },
                },
              ],
            },
            {
              id: "scene-2",
              duration: {
                kind: "fixed",
                duration: { ticks: 3, timebase_num: 1, timebase_den: 1 },
              },
              layers: [
                {
                  id: "layer-2",
                  opacity: 1,
                  transform: {
                    x: 0,
                    y: 0,
                    scale_x: 1,
                    scale_y: 1,
                    rotation_deg: 0,
                  },
                  content: { kind: "text", text: "第二镜" },
                },
              ],
            },
          ],
        },
      };
    },
    async previewFrame(request) {
      previewRequests.push(request);
      return {
        plan_id: "plan-1",
        frame_index: request.frameIndex,
        job: { job_id: `job-${previewRequests.length}`, state: "queued" },
        created: true,
      };
    },
    async getJobResult({ jobId }) {
      return {
        job: { job_id: jobId, state: "succeeded" },
        artifacts: [
          {
            artifact: {
              artifact_id: "art-1",
              content_hash: hash,
              media_type: "image/png",
              kind: "preview_frame",
            },
            path: "C:/workspace/preview.png",
          },
        ],
      };
    },
  };
  const fonts = [
    {
      family: "Noto Sans SC",
      path: "C:/fonts/NotoSansSC.ttf",
      sha256: "e".repeat(64),
    },
  ];
  const previousWindow = globalThis.window;
  globalThis.window = {
    __TAURI__: {
      core: {
        convertFileSrc: (path, protocol) => `${protocol}://localhost/${path}`,
      },
    },
  };
  try {
    const controller = createWorkbench({
      bridge,
      document,
      actorId: "alice",
      previewFonts: fonts,
    });
    await controller.load();
    controller.setLocale("en");
    controller.switchProject(controller.getState().projects[0]);
    await controller.loadRevision();
    controller.changeView("animation");
    let frameImage = null;
    for (let attempt = 0; attempt < 30 && !frameImage; attempt += 1) {
      await new Promise((resolve) => setTimeout(resolve, 0));
      frameImage = descendants(document.root).find(
        (node) => node.className === "stage-frame",
      );
    }
    assert.ok(frameImage);
    assert.equal(
      frameImage.getAttribute("src"),
      `autov-media://localhost/${hash}`,
    );
    assert.equal(textOf(document.root).includes("Real rendered frame"), true);
    assert.equal(previewRequests.length, 1);
    assert.equal(previewRequests[0].frameIndex, 0);
    assert.equal(previewRequests[0].revisionId, "r7");
    assert.equal(previewRequests[0].actorId, "alice");
    assert.equal(previewRequests[0].projectId, "p1");

    // Selecting the second scene requests its start frame (5s at 30fps = 150).
    controller.select({ kind: "scene", sceneId: "scene-2" });
    let secondFrame = null;
    for (let attempt = 0; attempt < 30 && !secondFrame; attempt += 1) {
      await new Promise((resolve) => setTimeout(resolve, 0));
      if (previewRequests.length === 2) {
        secondFrame = descendants(document.root).find(
          (node) => node.className === "stage-frame",
        );
      }
    }
    assert.equal(previewRequests.length, 2);
    assert.equal(previewRequests[1].frameIndex, 150);
    assert.ok(secondFrame);
    assert.equal(
      secondFrame.getAttribute("src"),
      `autov-media://localhost/${hash}`,
    );

    // Without font resources the workbench never calls preview_frame and stays
    // on the approximate preview.
    const noFontDocument = new FakeDocument();
    const noFont = createWorkbench({
      bridge,
      document: noFontDocument,
      actorId: "alice",
    });
    await noFont.load();
    noFont.setLocale("en");
    noFont.switchProject(noFont.getState().projects[0]);
    await noFont.loadRevision();
    noFont.changeView("animation");
    await new Promise((resolve) => setTimeout(resolve, 0));
    await new Promise((resolve) => setTimeout(resolve, 0));
    assert.equal(
      descendants(noFontDocument.root).some(
        (node) => node.className === "stage-frame",
      ),
      false,
    );
    assert.equal(
      textOf(noFontDocument.root).includes(
        "Adopted version · approximate preview",
      ),
      true,
    );
    assert.equal(previewRequests.length, 2);
  } finally {
    if (previousWindow === undefined) delete globalThis.window;
    else globalThis.window = previousWindow;
  }
});

test("workbench bootstrap context fonts are mapped into preview font options", () => {
  const fonts = [
    { family: "Microsoft YaHei", path: "msyh.ttc", sha256: "a".repeat(64) },
  ];
  assert.deepEqual(workbenchPreviewFonts({ fonts }), fonts);
  assert.deepEqual(workbenchPreviewFonts({}), []);
  assert.deepEqual(workbenchPreviewFonts(null), []);
});
