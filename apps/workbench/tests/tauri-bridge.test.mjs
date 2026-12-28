import test from "node:test";
import assert from "node:assert/strict";
import {
  HostContractError,
  HostUnavailableError,
} from "../src/host-adapter.mjs";
import { HostRpcError, createTauriBridge } from "../src/tauri-bridge.mjs";
import { readFile } from "node:fs/promises";

test("Tauri bridge maps list_projects to the tagged Host request envelope", async () => {
  const calls = [];
  const bridge = createTauriBridge(
    async (command, args) => {
      calls.push({ command, args });
      return {
        response: "project_cards",
        content: [
          {
            project_id: "p1",
            name: "动态项目",
            head_revision_id: "r1",
            head_revision_number: 1,
          },
        ],
      };
    },
    { workspaceId: "ws-session" },
  );
  const result = await bridge.listProjects({ actorId: "alice" });
  assert.equal(result.projects[0].name, "动态项目");
  assert.equal(calls.length, 1);
  assert.equal(calls[0].command, "host_request");
  assert.deepEqual(calls[0].args.request, {
    method: "list_projects",
    workspace_id: "ws-session",
    actor_id: "alice",
    states: [],
    drafts_only: false,
  });
});

test("Tauri bridge maps list_editing_drafts and keeps actor scope", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return { response: "editing_drafts", content: [{ draft_id: "d1" }] };
    },
    { workspaceId: "ws-session" },
  );
  const drafts = await bridge.listEditingDrafts({
    actorId: "alice",
    projectId: "p1",
  });
  assert.equal(drafts.length, 1);
  assert.equal(observed.method, "list_editing_drafts");
  assert.equal(observed.project_id, "p1");
  assert.equal(observed.actor_id, "alice");
});

test("Tauri bridge surfaces structured Host errors and never falls back to sample data", async () => {
  const bridge = createTauriBridge(
    async () => ({
      response: "error",
      content: {
        code: "Unauthorized",
        message: "permission denied",
        retryable: false,
        details: { reason: "actor" },
      },
    }),
    { workspaceId: "ws-session" },
  );
  await assert.rejects(
    () => bridge.listProjects({ actorId: "alice" }),
    (error) =>
      error instanceof HostRpcError &&
      error.code === "Unauthorized" &&
      error.details.reason === "actor",
  );
  assert.throws(
    () => createTauriBridge(async () => ({}), {}),
    HostContractError,
  );
  assert.throws(
    () => createTauriBridge(null, { workspaceId: "ws-session" }),
    HostUnavailableError,
  );
});

test("Tauri bridge rejects unexpected response variants", async () => {
  const bridge = createTauriBridge(
    async () => ({ response: "checks", content: [] }),
    { workspaceId: "ws-session" },
  );
  await assert.rejects(
    () => bridge.listProjects({ actorId: "alice" }),
    HostContractError,
  );
});

test("Tauri bridge maps checks and export version confirmation requests", async () => {
  const requests = [];
  const bridge = createTauriBridge(
    async (_command, args) => {
      requests.push(args.request);
      if (args.request.method === "list_checks") {
        return {
          response: "checks",
          content: { passed: false, counts: { total: 2 } },
        };
      }
      if (args.request.method === "prepare_export") {
        return {
          response: "export_prepared",
          content: { head_revision_id: "r4", draft_count: 1 },
        };
      }
      return { response: "export_bound", content: { revision_id: "r4" } };
    },
    { workspaceId: "ws-session" },
  );
  const checks = await bridge.listChecks({ actorId: "alice", projectId: "p1" });
  assert.equal(checks.counts.total, 2);
  const prepared = await bridge.prepareExport({
    actorId: "alice",
    projectId: "p1",
  });
  assert.equal(prepared.draft_count, 1);
  const bound = await bridge.confirmExport({
    actorId: "alice",
    projectId: "p1",
    revisionId: "r4",
    expectedHeadRevisionId: "r4",
    continueWithDrafts: true,
  });
  assert.equal(bound.revision_id, "r4");
  assert.equal(requests[0].method, "list_checks");
  assert.equal(requests[0].revision_id, null);
  assert.deepEqual(requests[0].scopes, []);
  assert.equal(requests[1].method, "prepare_export");
  assert.equal(requests[2].expected_head_revision_id, "r4");
  assert.equal(requests[2].continue_with_drafts, true);
  await assert.rejects(
    () => bridge.listChecks({ actorId: "alice", projectId: "" }),
    HostContractError,
  );
});

test("Tauri bridge revalidates check details by stable target", async () => {
  let observed;
  const target = { kind: "draft", target: { draft_id: "d1" } };
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "check_issue_revalidated",
        content: {
          issue_id: "issue-1",
          disposition: "resolved",
          target_exists: true,
        },
      };
    },
    { workspaceId: "ws-session" },
  );
  const result = await bridge.revalidateCheckIssue({
    actorId: "alice",
    projectId: "p1",
    revisionId: "r4",
    issueId: "issue-1",
    target,
  });
  assert.equal(result.disposition, "resolved");
  assert.equal(observed.method, "revalidate_check_issue");
  assert.equal(observed.revision_id, "r4");
  assert.equal(observed.issue_id, "issue-1");
  assert.deepEqual(observed.target, target);
  assert.equal(observed.actor_id, "alice");
});

test("Tauri bridge saves drafts with expected sequence and idempotency key", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "draft_saved",
        content: { draft_id: "d1", draft_seq: 3 },
      };
    },
    { workspaceId: "ws-session" },
  );
  const receipt = await bridge.saveDraft({
    actorId: "alice",
    projectId: "p1",
    kind: "script",
    target: { kind: "project_root" },
    baseRevisionId: "r4",
    expectedSeq: 2,
    payload: { text: "unadopted" },
    assetRefs: [],
    requestKey: "workbench-draft-1",
  });
  assert.equal(receipt.draft_seq, 3);
  assert.equal(observed.method, "save_draft");
  assert.equal(observed.base_revision_id, "r4");
  assert.equal(observed.expected_seq, 2);
  assert.equal(observed.request_key, "workbench-draft-1");
  assert.deepEqual(observed.payload, { text: "unadopted" });
  assert.equal(observed.kind, "script");
  assert.deepEqual(observed.target, { kind: "project_root" });
});

test("Tauri bridge maps proposal preview, adopt and dismiss without dropping drafts", async () => {
  const requests = [];
  const bridge = createTauriBridge(
    async (_command, args) => {
      requests.push(args.request);
      if (args.request.method === "preview_change") {
        return {
          response: "proposal_preview",
          content: {
            proposal_id: "proposal-1",
            base_revision_id: "r4",
            input_drafts: [],
            changed_objects: [{ object_id: "o1" }],
          },
        };
      }
      if (args.request.method === "adopt_proposal") {
        return { response: "proposal_adopted", content: { unchanged: false } };
      }
      return {
        response: "proposal_dismissed",
        content: { proposal_id: "proposal-1" },
      };
    },
    { workspaceId: "ws-session" },
  );
  const preview = await bridge.previewChange({
    actorId: "alice",
    projectId: "p1",
    baseRevisionId: "r4",
    targets: [{ kind: "project_root" }],
    inputDrafts: [],
    commands: [{ kind: "set_project_name" }],
  });
  assert.equal(preview.proposal_id, "proposal-1");
  await bridge.adoptProposal({
    actorId: "alice",
    projectId: "p1",
    proposalId: preview.proposal_id,
    expectedBaseRevisionId: preview.base_revision_id,
    expectedInputDrafts: preview.input_drafts,
    idempotencyKey: "adopt-1",
  });
  await bridge.dismissProposal({
    actorId: "alice",
    projectId: "p1",
    proposalId: preview.proposal_id,
  });
  assert.equal(requests[0].method, "preview_change");
  assert.equal(requests[0].base_revision_id, "r4");
  assert.deepEqual(requests[0].input_drafts, []);
  assert.equal(requests[1].method, "adopt_proposal");
  assert.equal(requests[1].expected_base_revision_id, "r4");
  assert.equal(requests[1].idempotency_key, "adopt-1");
  assert.equal(requests[2].method, "dismiss_proposal");
  assert.equal(requests[2].proposal_id, "proposal-1");
});

test("Tauri bridge maps named version listing for the project menu", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "named_versions",
        content: [{ version_id: "v1", revision_id: "r4", label: "送审稿" }],
      };
    },
    { workspaceId: "ws-session" },
  );
  const versions = await bridge.listNamedVersions({ projectId: "p1" });
  assert.equal(versions[0].label, "送审稿");
  assert.equal(observed.method, "list_named_versions");
  assert.equal(observed.project_id, "p1");
});

test("Tauri bridge maps naming and restoring a named version", async () => {
  const requests = [];
  const bridge = createTauriBridge(
    async (_command, args) => {
      requests.push(args.request);
      if (args.request.method === "name_revision") {
        return {
          response: "named_version",
          content: { version_id: "v1", revision_id: "r7", label: "送审前" },
        };
      }
      return {
        response: "project_copied",
        content: { project: { project_id: "p2" } },
      };
    },
    { workspaceId: "ws-session" },
  );
  const named = await bridge.nameRevision({
    actorId: "alice",
    projectId: "p1",
    revisionId: "r7",
    label: "送审前",
  });
  assert.equal(named.version_id, "v1");
  const restored = await bridge.restoreNamedVersion({
    actorId: "alice",
    projectId: "p1",
    versionId: "v1",
  });
  assert.equal(restored.project.project_id, "p2");
  assert.equal(requests[0].method, "name_revision");
  assert.equal(requests[0].revision_id, "r7");
  assert.equal(requests[0].label, "送审前");
  assert.equal(requests[1].method, "restore_named_version");
  assert.equal(requests[1].source_project_id, "p1");
  assert.equal(requests[1].version_id, "v1");
  assert.equal(requests[1].name, undefined);
  await bridge.restoreNamedVersion({
    actorId: "alice",
    projectId: "p1",
    versionId: "v1",
    name: "送审前（副本）",
  });
  assert.equal(requests[2].name, "送审前（副本）");
});

test("Tauri bridge maps project rename copy and state actions", async () => {
  const requests = [];
  const bridge = createTauriBridge(
    async (_command, args) => {
      requests.push(args.request);
      if (args.request.method === "fork_project")
        return {
          response: "project_copied",
          content: { project: { project_id: "p2" } },
        };
      return {
        response: "project",
        content: { project_id: "p1", name: "新名称" },
      };
    },
    { workspaceId: "ws-session" },
  );
  const renamed = await bridge.renameProject({
    actorId: "alice",
    projectId: "p1",
    expectedMetadataVersion: 3,
    name: "新名称",
  });
  assert.equal(renamed.name, "新名称");
  const copied = await bridge.forkProject({
    actorId: "alice",
    projectId: "p1",
    name: "副本",
  });
  assert.equal(copied.project.project_id, "p2");
  await bridge.setProjectState({
    actorId: "alice",
    projectId: "p1",
    expectedMetadataVersion: 4,
    targetState: "archived",
  });
  assert.equal(requests[0].method, "rename_project");
  assert.equal(requests[0].expected_metadata_version, 3);
  assert.equal(requests[1].method, "fork_project");
  assert.equal(requests[1].name, "副本");
  assert.equal(requests[1].source_project_id, "p1");
  assert.equal(requests[1].project_id, null);
  assert.equal(requests[2].method, "set_project_state");
  assert.equal(requests[2].target_state, "archived");
  await bridge.forkProject({
    actorId: "alice",
    projectId: "p1",
    name: "指定新 id",
    newProjectId: "p9",
  });
  assert.equal(requests[3].method, "fork_project");
  assert.equal(requests[3].source_project_id, "p1");
  assert.equal(requests[3].project_id, "p9");
});

test("Tauri bridge maps project backup creation and restore", async () => {
  const requests = [];
  const bridge = createTauriBridge(
    async (_command, args) => {
      requests.push(args.request);
      if (args.request.method === "create_project_backup") {
        return {
          response: "project_backup",
          content: { format_version: 1, source_project_id: "p1" },
        };
      }
      return {
        response: "project_backup_restored",
        content: { project: { project_id: "p2" } },
      };
    },
    { workspaceId: "ws-session" },
  );
  const backup = await bridge.createProjectBackup({
    actorId: "alice",
    projectId: "p1",
    selectedDraftIds: ["d1"],
  });
  assert.equal(backup.source_project_id, "p1");
  const restored = await bridge.restoreProjectBackup({
    actorId: "alice",
    backup: { format_version: 1, workspace_id: "ws-session" },
  });
  assert.equal(restored.project.project_id, "p2");
  assert.equal(requests[0].method, "create_project_backup");
  assert.equal(requests[0].selected_draft_ids[0], "d1");
  assert.equal(requests[1].method, "restore_project_backup");
  assert.equal(requests[1].workspace_id, "ws-session");
  assert.equal(requests[1].backup.format_version, 1);
});

test("Tauri bridge maps project creation with goal title", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "project_created",
        content: { project: { project_id: "p-new", name: "新项目" } },
      };
    },
    { workspaceId: "ws-session" },
  );
  const result = await bridge.createProject({
    actorId: "alice",
    name: "新项目",
    goal: { title: "新项目" },
  });
  assert.equal(result.project.project_id, "p-new");
  assert.equal(observed.method, "project_create");
  assert.equal(observed.workspace_id, "ws-session");
  assert.equal(observed.name, "新项目");
  assert.equal(observed.goal.title, "新项目");
  assert.equal(observed.actor, "alice");
});

test("Tauri bridge maps acceptance review decision and note", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "acceptance_report",
        content: { acceptance_id: "acc-1", review_status: "accepted" },
      };
    },
    { workspaceId: "ws-session" },
  );
  const report = await bridge.recordAcceptanceReview({
    actorId: "alice",
    jobId: "job-1",
    decision: "accept",
    note: "looks good",
  });
  assert.equal(report.review_status, "accepted");
  assert.equal(observed.method, "record_acceptance_review");
  assert.equal(observed.job_id, "job-1");
  assert.equal(observed.decision, "accept");
  assert.equal(observed.note, "looks good");
});

test("Tauri bridge maps asset detail lookup", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "asset",
        content: {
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
        },
      };
    },
    { workspaceId: "ws-session" },
  );
  const detail = await bridge.getAsset({ assetId: "asset-1" });
  assert.equal(detail.representations[0].representation_id, "rep-1");
  assert.equal(detail.usages.length, 1);
  assert.equal(detail.relations.length, 1);
  assert.equal(observed.method, "get_asset");
  assert.equal(observed.asset_id, "asset-1");
});

test("Tauri bridge maps project delivery listing for the project menu", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "acceptance_reports",
        content: [{ acceptance_id: "a1", delivery_status: "ready_for_review" }],
      };
    },
    { workspaceId: "ws-session" },
  );
  const deliveries = await bridge.listProjectDeliveries({ projectId: "p1" });
  assert.equal(deliveries[0].acceptance_id, "a1");
  assert.equal(observed.method, "list_project_acceptance_reports");
  assert.equal(observed.workspace_id, "ws-session");
  assert.equal(observed.project_id, "p1");
});

test("Tauri bridge reads Revision composition for the dynamic storyboard", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "revision",
        content: {
          revision_id: "r4",
          composition: {
            scenes: [{ id: "scene-1", layers: [{ id: "layer-1" }] }],
          },
        },
      };
    },
    { workspaceId: "ws-session" },
  );
  const revision = await bridge.getRevision({ revisionId: "r4" });
  assert.equal(revision.composition.scenes[0].id, "scene-1");
  assert.equal(observed.method, "revision_get");
  assert.equal(observed.revision_id, "r4");
  await assert.rejects(
    () =>
      createTauriBridge(async () => ({ response: "revision", content: {} }), {
        workspaceId: "ws-session",
      }).getRevision({ revisionId: "r4" }),
    HostContractError,
  );
});

test("Tauri bridge maps asset library search with project scope", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "asset_library",
        content: [
          {
            asset: { asset_id: "asset-1", original_name: "clip.png" },
            access_scope: { kind: "workspace" },
            available: true,
          },
        ],
      };
    },
    { workspaceId: "ws-session" },
  );
  const assets = await bridge.searchAssetLibrary({
    projectId: "p1",
    query: "clip",
    includeUnavailable: true,
  });
  assert.equal(assets[0].asset.asset_id, "asset-1");
  assert.equal(observed.method, "search_asset_library");
  assert.equal(observed.project_id, "p1");
  assert.equal(observed.query, "clip");
  assert.equal(observed.include_unavailable, true);
});

test("Tauri bridge maps project job listing", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "jobs",
        content: [{ job_id: "job-1", state: "succeeded" }],
      };
    },
    { workspaceId: "ws-session" },
  );
  const jobs = await bridge.listProjectJobs({ projectId: "p1" });
  assert.equal(jobs[0].job_id, "job-1");
  assert.equal(observed.method, "list_project_jobs");
  assert.equal(observed.workspace_id, "ws-session");
  assert.equal(observed.project_id, "p1");
});

test("Tauri bridge maps job cancellation outcome", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return { response: "cancel", content: "requested" };
    },
    { workspaceId: "ws-session" },
  );
  const outcome = await bridge.cancelJob({ jobId: "job-1" });
  assert.equal(outcome, "requested");
  assert.equal(observed.method, "cancel_job");
  assert.equal(observed.job_id, "job-1");
});

test("Tauri bridge maps job result details", async () => {
  let observed;
  const bridge = createTauriBridge(
    async (_command, args) => {
      observed = args.request;
      return {
        response: "job_result",
        content: {
          job: { job_id: "job-1" },
          artifacts: [{ artifact: { artifact_id: "a1" } }],
          import_report: null,
        },
      };
    },
    { workspaceId: "ws-session" },
  );
  const result = await bridge.getJobResult({ jobId: "job-1" });
  assert.equal(result.artifacts[0].artifact.artifact_id, "a1");
  assert.equal(observed.method, "get_job_result");
  assert.equal(observed.job_id, "job-1");
});

test("Tauri bridge maps project asset attach and reference listing", async () => {
  const requests = [];
  const bridge = createTauriBridge(
    async (_command, args) => {
      requests.push(args.request);
      if (args.request.method === "attach_asset") {
        return { response: "asset_attached", content: { created: true } };
      }
      if (args.request.method === "detach_asset") {
        return { response: "asset_detached", content: { removed: true } };
      }
      return { response: "project_assets", content: [] };
    },
    { workspaceId: "ws-session" },
  );
  const attached = await bridge.attachAsset({
    actorId: "alice",
    projectId: "p1",
    assetId: "asset-1",
    contentHash: "hash-1",
    requestKey: "attach-1",
  });
  assert.equal(attached.created, true);
  const assets = await bridge.listProjectAssets({ projectId: "p1" });
  assert.deepEqual(assets, []);
  await bridge.detachAsset({
    actorId: "alice",
    projectId: "p1",
    assetId: "asset-1",
    contentHash: "hash-1",
  });
  assert.equal(requests[0].method, "attach_asset");
  assert.equal(requests[0].content_hash, "hash-1");
  assert.equal(requests[0].purpose, "editing");
  assert.equal(requests[0].request_key, "attach-1");
  assert.equal(requests[1].method, "list_project_assets");
  assert.equal(requests[2].method, "detach_asset");
});

test("Tauri bridge maps Host resume position save/read with flattened playhead ms", async () => {
  const requests = [];
  const bridge = createTauriBridge(
    async (_command, args) => {
      requests.push(args.request);
      return {
        response: "resume_position",
        content: {
          workspace_id: "ws-session",
          project_id: "p1",
          actor_id: "alice",
          revision_id: "r7",
          view: "storyboard",
          selection: { kind: "clip", track_id: "audio-1", clip_id: "clip-1" },
          playhead: { ticks: 1500, timebase_num: 1, timebase_den: 1000 },
          schema_version: 1,
          updated_at_ms: 1700000000000,
        },
      };
    },
    { workspaceId: "ws-session" },
  );
  const saved = await bridge.saveResumePosition({
    actorId: "alice",
    projectId: "p1",
    revisionId: "r7",
    view: "storyboard",
    selection: { kind: "clip", trackId: "audio-1", clipId: "clip-1" },
    playheadMs: 1500,
  });
  assert.equal(requests[0].method, "save_resume_position");
  assert.equal(requests[0].workspace_id, "ws-session");
  assert.equal(requests[0].project_id, "p1");
  assert.equal(requests[0].actor_id, "alice");
  assert.equal(requests[0].revision_id, "r7");
  assert.equal(requests[0].view, "storyboard");
  assert.deepEqual(requests[0].selection, {
    kind: "clip",
    track_id: "audio-1",
    clip_id: "clip-1",
  });
  assert.deepEqual(requests[0].playhead, {
    ticks: 1500,
    timebase_num: 1,
    timebase_den: 1000,
  });
  assert.equal(saved.playheadMs, 1500);
  assert.deepEqual(saved.selection, {
    kind: "clip",
    trackId: "audio-1",
    clipId: "clip-1",
  });
  const loaded = await bridge.getResumePosition({
    actorId: "alice",
    projectId: "p1",
  });
  assert.equal(requests[1].method, "get_resume_position");
  assert.equal(requests[1].workspace_id, "ws-session");
  assert.equal(loaded.revisionId, "r7");
  assert.equal(loaded.view, "storyboard");
  assert.equal(loaded.selection.trackId, "audio-1");
  assert.equal(loaded.playheadMs, 1500);
});

test("every Tauri bridge request method matches a real HostRequest snake_case tag", async () => {
  const api = await readFile(
    new URL("../../../contracts/autov-contracts/src/api.rs", import.meta.url),
    "utf8",
  );
  const start = api.indexOf("pub enum HostRequest {");
  if (start < 0) throw new Error("HostRequest enum not found");
  const tail = api.slice(start);
  const end = tail.indexOf("impl HostRequest");
  const block = end > 0 ? tail.slice(0, end) : tail;
  const tags = new Set();
  for (const match of block.matchAll(
    /^ {4}([A-Z][A-Za-z0-9]+)(?:\(|\s*\{|,)/gm,
  )) {
    const snake = match[1]
      .replace(/([A-Z]+)([A-Z][a-z])/g, "$1_$2")
      .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
      .toLowerCase();
    tags.add(snake);
  }
  const bridgeSource = await readFile(
    new URL("../src/tauri-bridge.mjs", import.meta.url),
    "utf8",
  );
  const used = [...bridgeSource.matchAll(/method:\s*"([^"]+)"/g)].map(
    (match) => match[1],
  );
  assert.ok(tags.has("project_create"));
  for (const method of used)
    assert.equal(
      tags.has(method),
      true,
      `bridge method ${method} is not a HostRequest tag`,
    );
});

test("Tauri bridge maps UpdateProjectGoal metadata CAS requests", async () => {
  const requests = [];
  const bridge = createTauriBridge(
    async (_command, args) => {
      requests.push(args.request);
      return {
        response: "project",
        content: { project_id: "p1", metadata_version: 4 },
      };
    },
    { workspaceId: "ws-session" },
  );
  const goal = {
    title: "New goal",
    description: "desc",
    target_fps: { num: 30, den: 1 },
    target_width: 1920,
    target_height: 1080,
    target_duration: { ticks: 60, timebase_num: 1, timebase_den: 1 },
    audience: "learners",
    style: "technical",
    narration_enabled: true,
    subtitle_enabled: false,
  };
  const updated = await bridge.updateProjectGoal({
    actorId: "alice",
    projectId: "p1",
    expectedMetadataVersion: 3,
    goal,
  });
  assert.equal(updated.metadata_version, 4);
  assert.deepEqual(requests[0], {
    method: "update_project_goal",
    project_id: "p1",
    expected_metadata_version: 3,
    goal,
    actor: "alice",
  });
});

test("Tauri bridge maps ResolveTimeline requests and validates the resolved view shape", async () => {
  const requests = [];
  const bridge = createTauriBridge(
    async (_command, args) => {
      requests.push(args.request);
      return {
        response: "resolved_timeline",
        content: {
          revision_id: "r7",
          total_duration: { ticks: 5, timebase_num: 1, timebase_den: 1 },
          primary_scene_track: {
            id: "primary",
            muted: false,
            locked: false,
            placements: [],
            gaps: [],
          },
          tracks: [],
        },
      };
    },
    { workspaceId: "ws-session" },
  );
  const view = await bridge.resolveTimeline({
    actorId: "alice",
    projectId: "p1",
    revisionId: "r7",
  });
  assert.equal(view.revision_id, "r7");
  assert.deepEqual(requests[0], {
    method: "resolve_timeline",
    workspace_id: "ws-session",
    project_id: "p1",
    actor_id: "alice",
    revision_id: "r7",
  });
  await bridge.resolveTimeline({ actorId: "alice", projectId: "p1" });
  assert.equal(Object.hasOwn(requests[1], "revision_id"), false);
  const incomplete = createTauriBridge(
    async () => ({
      response: "resolved_timeline",
      content: { revision_id: "r7", tracks: [] },
    }),
    { workspaceId: "ws-session" },
  );
  await assert.rejects(
    () =>
      incomplete.resolveTimeline({
        actorId: "alice",
        projectId: "p1",
        revisionId: "r7",
      }),
    /resolved timeline response is incomplete/,
  );
});

test("Tauri bridge maps PreviewFrame requests to the tagged host envelope and validates the receipt", async () => {
  const requests = [];
  const bridge = createTauriBridge(
    async (_command, args) => {
      requests.push(args.request);
      return {
        response: "preview_frame_started",
        content: {
          plan_id: "plan-preview-1",
          frame_index: 150,
          job: { job_id: "job-preview-1", state: "queued" },
          created: true,
        },
      };
    },
    { workspaceId: "ws-session" },
  );
  const fonts = [
    {
      family: "Noto Sans SC",
      path: "C:/fonts/NotoSansSC.ttf",
      sha256: "f".repeat(64),
    },
  ];
  const started = await bridge.previewFrame({
    actorId: "alice",
    projectId: "p1",
    revisionId: "r7",
    frameIndex: 150,
    fps: { num: 30, den: 1 },
    fonts,
    requestKey: "preview-r7-150-30x1-a",
  });
  assert.equal(started.plan_id, "plan-preview-1");
  assert.equal(started.job.job_id, "job-preview-1");
  assert.deepEqual(requests[0], {
    method: "preview_frame",
    project_id: "p1",
    revision_id: "r7",
    frame_index: 150,
    fps: { num: 30, den: 1 },
    fonts,
    actor_id: "alice",
    request_key: "preview-r7-150-30x1-a",
  });
  await assert.rejects(
    () =>
      bridge.previewFrame({
        actorId: "alice",
        projectId: "",
        revisionId: "r7",
        frameIndex: 0,
        fps: { num: 30, den: 1 },
        fonts,
        requestKey: "k",
      }),
    HostContractError,
  );
  const malformed = createTauriBridge(
    async () => ({
      response: "preview_frame_started",
      content: { plan_id: "plan-preview-1", frame_index: 150 },
    }),
    { workspaceId: "ws-session" },
  );
  await assert.rejects(
    () =>
      malformed.previewFrame({
        actorId: "alice",
        projectId: "p1",
        revisionId: "r7",
        frameIndex: 150,
        fps: { num: 30, den: 1 },
        fonts,
        requestKey: "k",
      }),
    /preview frame response is missing plan or job/,
  );
  const wrongVariant = createTauriBridge(
    async () => ({
      response: "job_started",
      content: { job: { job_id: "job-1" }, created: true },
    }),
    { workspaceId: "ws-session" },
  );
  await assert.rejects(
    () =>
      wrongVariant.previewFrame({
        actorId: "alice",
        projectId: "p1",
        revisionId: "r7",
        frameIndex: 0,
        fps: { num: 30, den: 1 },
        fonts,
        requestKey: "k",
      }),
    /Host returned job_started, expected preview_frame_started/,
  );
});
