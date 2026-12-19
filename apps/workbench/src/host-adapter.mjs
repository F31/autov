export class HostUnavailableError extends Error {
  constructor(message) {
    super(message);
    this.name = "HostUnavailableError";
  }
}

export class HostContractError extends Error {
  constructor(message) {
    super(message);
    this.name = "HostContractError";
  }
}

/**
 * The Tauri IPC proxy implements this small bridge. It is the only source of
 * projects, drafts and checks; the UI has no sample-data fallback.
 * Expected mapping: listProjects -> HostRequest::ListProjects.
 */
export function createHostBridge(bridge) {
  if (!bridge || typeof bridge.listProjects !== "function") {
    throw new HostUnavailableError("Host bridge is not connected");
  }
  return bridge;
}

export function normalizeProject(record) {
  const project = record?.project ?? record;
  if (!project || typeof project.project_id !== "string" || !project.project_id) {
    throw new HostContractError("Project response is missing project_id");
  }
  if (typeof project.name !== "string" || !project.name) {
    throw new HostContractError("Project response is missing name");
  }
  return Object.freeze({
    projectId: project.project_id,
    name: project.name,
    goal: project.goal ?? null,
    revisionId: project.head_revision_id ?? null,
    revisionNumber: project.head_revision_number ?? null,
    state: project.state ?? null,
    metadataVersion: project.metadata_version ?? null,
    updatedAtMs: project.updated_at_ms ?? null,
    writable: record?.writable ?? project.writable ?? null,
    draftSummary: record?.draft_summary ?? null,
    resumePosition: record?.resume_position ?? null
  });
}

export async function loadWorkbench(bridge, actorId) {
  const host = createHostBridge(bridge);
  if (typeof actorId !== "string" || !actorId.trim()) {
    throw new HostContractError("Actor id is required to read project cards");
  }
  let response;
  try {
    response = await host.listProjects({ actorId, states: [], draftsOnly: false });
  } catch (error) {
    throw new HostUnavailableError(
      error instanceof Error ? error.message : "Host project request failed"
    );
  }
  const records = Array.isArray(response)
    ? response
    : response?.projects ?? response?.value?.projects;
  if (!Array.isArray(records)) {
    throw new HostContractError("Host project response must contain projects");
  }
  return Object.freeze(records.map(normalizeProject));
}
