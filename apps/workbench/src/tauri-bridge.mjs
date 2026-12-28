import { HostContractError, HostUnavailableError } from "./host-adapter.mjs";
import { durationSeconds } from "./format.mjs";

export class HostRpcError extends Error {
  constructor(error) {
    super(error?.message ?? "Host request failed");
    this.name = "HostRpcError";
    this.code = error?.code ?? "unknown";
    this.details = error?.details ?? null;
    this.retryable = error?.retryable ?? false;
  }
}

function selectionToHost(selection) {
  if (!selection || selection.kind === "none") return { kind: "project_root" };
  if (selection.kind === "scene")
    return { kind: "scene", scene_id: selection.sceneId };
  if (selection.kind === "object") {
    return {
      kind: "object",
      scene_id: selection.sceneId,
      object_id: selection.objectId,
    };
  }
  if (selection.kind === "segment")
    return { kind: "segment", segment_id: selection.segmentId };
  if (selection.kind === "clip") {
    return {
      kind: "clip",
      track_id: selection.trackId,
      clip_id: selection.clipId ?? null,
    };
  }
  throw new HostContractError(
    `Unsupported editor selection kind: ${String(selection.kind)}`,
  );
}

function selectionFromHost(selection) {
  if (!selection || selection.kind === "project_root") return { kind: "none" };
  if (selection.kind === "scene")
    return { kind: "scene", sceneId: selection.scene_id };
  if (selection.kind === "object") {
    return {
      kind: "object",
      sceneId: selection.scene_id,
      objectId: selection.object_id,
    };
  }
  if (selection.kind === "segment")
    return { kind: "segment", segmentId: selection.segment_id };
  if (selection.kind === "clip") {
    return {
      kind: "clip",
      trackId: selection.track_id,
      clipId: selection.clip_id ?? null,
    };
  }
  return { kind: "none" };
}

function normalizeResumePosition(content) {
  return {
    revisionId: content.revision_id,
    view: content.view,
    selection: selectionFromHost(content.selection),
    playheadMs: Math.max(0, durationSeconds(content.playhead) * 1000),
    updatedAtMs: content.updated_at_ms ?? null,
  };
}

/**
 * Unwraps the HostResponse envelope: { response, content }.
 * Tauri's only desktop command is `host_request`; this module never builds
 * filesystem, shell or network access.
 */
async function invokeHost(invoke, request) {
  if (typeof invoke !== "function") {
    throw new HostUnavailableError("Tauri invoke is not available");
  }
  let envelope;
  try {
    envelope = await invoke("host_request", { request });
  } catch (error) {
    throw new HostUnavailableError(
      error instanceof Error ? error.message : "Host request failed",
    );
  }
  if (!envelope || typeof envelope.response !== "string") {
    throw new HostContractError("Host response envelope is malformed");
  }
  if (envelope.response === "error") {
    throw new HostRpcError(envelope.content);
  }
  return envelope;
}

/**
 * Maps UI bridge calls to existing HostRequest JSON tagged by `method`.
 * Workspace and actor ids must be injected from the desktop session; they are
 * never hardcoded or defaulted here.
 */
export function createTauriBridge(invoke, options = {}) {
  if (typeof invoke !== "function") {
    throw new HostUnavailableError("Tauri invoke is not available");
  }
  const { workspaceId } = options;
  if (typeof workspaceId !== "string" || !workspaceId) {
    throw new HostContractError("Tauri bridge requires workspaceId");
  }
  const invokeFn = (command, args) => invoke(command, args);
  async function call(request, expectedResponse) {
    const envelope = await invokeHost(invokeFn, request);
    if (envelope.response !== expectedResponse) {
      throw new HostContractError(
        `Host returned ${envelope.response}, expected ${expectedResponse}`,
      );
    }
    return envelope.content;
  }
  function requireActor(actorId) {
    if (typeof actorId !== "string" || !actorId) {
      throw new HostContractError("Actor id is required");
    }
    return actorId;
  }
  function requireProject(projectId) {
    if (typeof projectId !== "string" || !projectId) {
      throw new HostContractError("Project id is required");
    }
    return projectId;
  }
  return {
    async getWorkspaceSettings() {
      const content = await call(
        { method: "get_workspace_settings" },
        "workspace_settings",
      );
      if (
        !content ||
        typeof content !== "object" ||
        !content.privacy ||
        !content.model_connection ||
        !content.diagnostics ||
        !content.paths ||
        !Array.isArray(content.capability_pack_dirs)
      ) {
        throw new HostContractError(
          "Host workspace settings response is incomplete",
        );
      }
      return content;
    },
    async listProjects({ actorId, states = [], draftsOnly = false }) {
      const content = await call(
        {
          method: "list_projects",
          workspace_id: workspaceId,
          actor_id: requireActor(actorId),
          states,
          drafts_only: draftsOnly,
        },
        "project_cards",
      );
      if (!Array.isArray(content)) {
        throw new HostContractError("Host projects response must be an array");
      }
      return { projects: content };
    },
    async getRevision({ revisionId }) {
      const content = await call(
        {
          method: "revision_get",
          revision_id: revisionId,
        },
        "revision",
      );
      if (
        content !== null &&
        (typeof content !== "object" ||
          !content.composition ||
          !Array.isArray(content.composition.scenes))
      ) {
        throw new HostContractError(
          "Host revision response is missing composition.scenes",
        );
      }
      return content;
    },
    async resolveTimeline({ actorId, projectId, revisionId = null }) {
      const request = {
        method: "resolve_timeline",
        workspace_id: workspaceId,
        project_id: requireProject(projectId),
        actor_id: requireActor(actorId),
      };
      if (revisionId) request.revision_id = revisionId;
      const content = await call(request, "resolved_timeline");
      if (
        !content ||
        !content.revision_id ||
        !content.primary_scene_track ||
        !Array.isArray(content.tracks)
      ) {
        throw new HostContractError(
          "Host resolved timeline response is incomplete",
        );
      }
      return content;
    },
    async saveResumePosition({
      actorId,
      projectId,
      revisionId,
      view,
      selection,
      playheadMs,
    }) {
      const content = await call(
        {
          method: "save_resume_position",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          actor_id: requireActor(actorId),
          revision_id: revisionId,
          view,
          selection: selectionToHost(selection),
          playhead: {
            ticks: Math.max(
              0,
              Math.max(0, Math.round(Number(playheadMs) || 0)),
            ),
            timebase_num: 1,
            timebase_den: 1000,
          },
        },
        "resume_position",
      );
      return content ? normalizeResumePosition(content) : null;
    },
    async getResumePosition({ actorId, projectId }) {
      const content = await call(
        {
          method: "get_resume_position",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          actor_id: requireActor(actorId),
        },
        "resume_position",
      );
      return content ? normalizeResumePosition(content) : null;
    },
    async listEditingDrafts({ actorId, projectId }) {
      const content = await call(
        {
          method: "list_editing_drafts",
          workspace_id: workspaceId,
          project_id: projectId,
          actor_id: requireActor(actorId),
        },
        "editing_drafts",
      );
      if (!Array.isArray(content)) {
        throw new HostContractError("Host drafts response must be an array");
      }
      return content;
    },
    async saveDraft({
      actorId,
      projectId,
      kind,
      target,
      baseRevisionId,
      expectedSeq,
      payload,
      assetRefs = [],
      requestKey,
    }) {
      return await call(
        {
          method: "save_draft",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          actor_id: requireActor(actorId),
          kind,
          target,
          base_revision_id: baseRevisionId,
          expected_seq: expectedSeq,
          payload,
          asset_refs: assetRefs,
          request_key: requestKey,
        },
        "draft_saved",
      );
    },
    async previewChange({
      actorId,
      projectId,
      baseRevisionId,
      targets,
      inputDrafts = [],
      commands,
    }) {
      return await call(
        {
          method: "preview_change",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          actor_id: requireActor(actorId),
          base_revision_id: baseRevisionId,
          targets,
          input_drafts: inputDrafts,
          commands,
        },
        "proposal_preview",
      );
    },
    async adoptProposal({
      actorId,
      projectId,
      proposalId,
      expectedBaseRevisionId,
      expectedInputDrafts = [],
      idempotencyKey,
    }) {
      return await call(
        {
          method: "adopt_proposal",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          actor_id: requireActor(actorId),
          proposal_id: proposalId,
          expected_base_revision_id: expectedBaseRevisionId,
          expected_input_drafts: expectedInputDrafts,
          idempotency_key: idempotencyKey,
        },
        "proposal_adopted",
      );
    },
    async dismissProposal({ actorId, projectId, proposalId }) {
      return await call(
        {
          method: "dismiss_proposal",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          actor_id: requireActor(actorId),
          proposal_id: proposalId,
        },
        "proposal_dismissed",
      );
    },
    async listNamedVersions({ projectId }) {
      const content = await call(
        {
          method: "list_named_versions",
          project_id: requireProject(projectId),
        },
        "named_versions",
      );
      if (!Array.isArray(content)) {
        throw new HostContractError(
          "Host named versions response must be an array",
        );
      }
      return content;
    },
    async nameRevision({ actorId, projectId, revisionId = null, label }) {
      return await call(
        {
          method: "name_revision",
          project_id: requireProject(projectId),
          revision_id: revisionId,
          label,
          actor: requireActor(actorId),
        },
        "named_version",
      );
    },
    async restoreNamedVersion({ actorId, projectId, versionId, name = null }) {
      const request = {
        method: "restore_named_version",
        workspace_id: workspaceId,
        source_project_id: requireProject(projectId),
        version_id: versionId,
        actor: requireActor(actorId),
      };
      if (typeof name === "string" && name.trim().length > 0)
        request.name = name;
      return await call(request, "project_copied");
    },
    async renameProject({ actorId, projectId, expectedMetadataVersion, name }) {
      return await call(
        {
          method: "rename_project",
          project_id: requireProject(projectId),
          expected_metadata_version: expectedMetadataVersion,
          name,
          actor: requireActor(actorId),
        },
        "project",
      );
    },
    async updateProjectGoal({
      actorId,
      projectId,
      expectedMetadataVersion,
      goal,
    }) {
      return await call(
        {
          method: "update_project_goal",
          project_id: requireProject(projectId),
          expected_metadata_version: expectedMetadataVersion,
          goal,
          actor: requireActor(actorId),
        },
        "project",
      );
    },
    async forkProject({
      actorId,
      projectId,
      name = null,
      newProjectId = null,
    }) {
      return await call(
        {
          method: "fork_project",
          workspace_id: workspaceId,
          source_project_id: requireProject(projectId),
          project_id: newProjectId,
          name,
          actor: requireActor(actorId),
        },
        "project_copied",
      );
    },
    async setProjectState({
      actorId,
      projectId,
      expectedMetadataVersion,
      targetState,
    }) {
      return await call(
        {
          method: "set_project_state",
          project_id: requireProject(projectId),
          expected_metadata_version: expectedMetadataVersion,
          target_state: targetState,
          actor: requireActor(actorId),
        },
        "project",
      );
    },
    async createProject({
      actorId,
      name,
      goal,
      projectId = null,
      initialComposition = null,
    }) {
      return await call(
        {
          method: "project_create",
          workspace_id: workspaceId,
          project_id: projectId,
          name,
          goal,
          initial_composition: initialComposition,
          actor: requireActor(actorId),
        },
        "project_created",
      );
    },
    async createProjectBackup({ actorId, projectId, selectedDraftIds = [] }) {
      return await call(
        {
          method: "create_project_backup",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          selected_draft_ids: selectedDraftIds,
          actor: requireActor(actorId),
        },
        "project_backup",
      );
    },
    async restoreProjectBackup({ actorId, backup }) {
      return await call(
        {
          method: "restore_project_backup",
          workspace_id: workspaceId,
          backup,
          actor: requireActor(actorId),
        },
        "project_backup_restored",
      );
    },
    async recordAcceptanceReview({ actorId, jobId, decision, note = null }) {
      return await call(
        {
          method: "record_acceptance_review",
          job_id: jobId,
          decision,
          actor: requireActor(actorId),
          note,
        },
        "acceptance_report",
      );
    },
    async listProjectDeliveries({ projectId }) {
      const content = await call(
        {
          method: "list_project_acceptance_reports",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
        },
        "acceptance_reports",
      );
      if (!Array.isArray(content)) {
        throw new HostContractError("Host delivery response must be an array");
      }
      return content;
    },
    async searchAssetLibrary({
      projectId,
      query = "",
      includeUnavailable = false,
    }) {
      const content = await call(
        {
          method: "search_asset_library",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          query,
          include_unavailable: includeUnavailable,
        },
        "asset_library",
      );
      if (!Array.isArray(content)) {
        throw new HostContractError(
          "Host asset library response must be an array",
        );
      }
      return content;
    },
    async getAsset({ assetId }) {
      return await call(
        {
          method: "get_asset",
          asset_id: assetId,
        },
        "asset",
      );
    },
    async listProjectJobs({ projectId }) {
      const content = await call(
        {
          method: "list_project_jobs",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
        },
        "jobs",
      );
      if (!Array.isArray(content)) {
        throw new HostContractError("Host jobs response must be an array");
      }
      return content;
    },
    async cancelJob({ jobId }) {
      return await call(
        {
          method: "cancel_job",
          job_id: jobId,
        },
        "cancel",
      );
    },
    async getJobResult({ jobId }) {
      const content = await call(
        {
          method: "get_job_result",
          job_id: jobId,
        },
        "job_result",
      );
      if (
        !content ||
        typeof content !== "object" ||
        !Array.isArray(content.artifacts)
      ) {
        throw new HostContractError(
          "Host job result response is missing artifacts",
        );
      }
      return content;
    },
    async previewFrame({
      actorId,
      projectId,
      revisionId,
      frameIndex,
      fps,
      fonts = [],
      requestKey,
    }) {
      const content = await call(
        {
          method: "preview_frame",
          project_id: requireProject(projectId),
          revision_id: revisionId,
          frame_index: frameIndex,
          fps,
          fonts,
          actor_id: requireActor(actorId),
          request_key: requestKey,
        },
        "preview_frame_started",
      );
      if (
        !content ||
        typeof content !== "object" ||
        typeof content.plan_id !== "string" ||
        !content.job ||
        typeof content.job.job_id !== "string"
      ) {
        throw new HostContractError(
          "Host preview frame response is missing plan or job",
        );
      }
      return content;
    },
    async listProjectAssets({ projectId }) {
      const content = await call(
        {
          method: "list_project_assets",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
        },
        "project_assets",
      );
      if (!Array.isArray(content)) {
        throw new HostContractError(
          "Host project assets response must be an array",
        );
      }
      return content;
    },
    async attachAsset({
      actorId,
      projectId,
      assetId,
      contentHash,
      purpose = "editing",
      requestKey,
    }) {
      return await call(
        {
          method: "attach_asset",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          asset_id: assetId,
          content_hash: contentHash,
          purpose,
          actor: requireActor(actorId),
          request_key: requestKey,
        },
        "asset_attached",
      );
    },
    async detachAsset({
      actorId,
      projectId,
      assetId,
      contentHash,
      purpose = "editing",
    }) {
      return await call(
        {
          method: "detach_asset",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          asset_id: assetId,
          content_hash: contentHash,
          purpose,
          actor: requireActor(actorId),
        },
        "asset_detached",
      );
    },
    async listChecks({ actorId, projectId, revisionId = null }) {
      return await call(
        {
          method: "list_checks",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          actor_id: requireActor(actorId),
          revision_id: revisionId,
          scopes: [],
        },
        "checks",
      );
    },
    async revalidateCheckIssue({
      actorId,
      projectId,
      revisionId = null,
      issueId,
      target,
    }) {
      return await call(
        {
          method: "revalidate_check_issue",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          actor_id: requireActor(actorId),
          revision_id: revisionId,
          issue_id: issueId,
          target,
        },
        "check_issue_revalidated",
      );
    },
    async prepareExport({ actorId, projectId }) {
      return await call(
        {
          method: "prepare_export",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          actor_id: requireActor(actorId),
        },
        "export_prepared",
      );
    },
    async confirmExport({
      actorId,
      projectId,
      revisionId,
      expectedHeadRevisionId,
      continueWithDrafts = false,
    }) {
      return await call(
        {
          method: "confirm_export",
          workspace_id: workspaceId,
          project_id: requireProject(projectId),
          actor_id: requireActor(actorId),
          revision_id: revisionId,
          expected_head_revision_id: expectedHeadRevisionId,
          continue_with_drafts: continueWithDrafts,
        },
        "export_bound",
      );
    },
    workspaceId,
  };
}
