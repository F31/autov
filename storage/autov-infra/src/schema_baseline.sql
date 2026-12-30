CREATE TABLE project_projects (
    project_id TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL,
    name TEXT NOT NULL,
    goal_json TEXT NOT NULL,
    head_revision_id TEXT NOT NULL,
    head_revision_number INTEGER NOT NULL CHECK (head_revision_number >= 0),
    aggregate_version INTEGER NOT NULL CHECK (aggregate_version >= 0),
    state TEXT NOT NULL CHECK (state IN ('active', 'archived', 'recycled')),
    metadata_version INTEGER NOT NULL CHECK (metadata_version >= 0),
    recycled_from_state TEXT CHECK (
        recycled_from_state IS NULL OR recycled_from_state IN ('active', 'archived')
    ),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX project_projects_workspace_idx
    ON project_projects (workspace_id, created_at_ms, project_id);
CREATE INDEX project_projects_workspace_state_idx
    ON project_projects (workspace_id, state, created_at_ms, project_id);

CREATE TABLE project_revisions (
    revision_id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    revision_number INTEGER NOT NULL CHECK (revision_number >= 0),
    parent_revision_id TEXT,
    composition_json TEXT NOT NULL,
    adopted_artifacts_json TEXT NOT NULL,
    command_digest TEXT,
    idempotency_key TEXT,
    created_at_ms INTEGER NOT NULL,
    actor TEXT NOT NULL,
    pack_document_pins_json TEXT NOT NULL DEFAULT '[]',
    UNIQUE (project_id, revision_number)
);
CREATE INDEX project_revisions_project_idx
    ON project_revisions (project_id, revision_number);

CREATE TABLE project_idempotency (
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    request_digest TEXT NOT NULL CHECK (length(request_digest) = 64),
    revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, actor, idempotency_key)
);

CREATE TABLE project_named_versions (
    version_id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    label TEXT NOT NULL,
    created_by TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX project_named_versions_project_idx
    ON project_named_versions (project_id, created_at_ms, version_id);

CREATE TABLE project_origins (
    project_id TEXT PRIMARY KEY NOT NULL REFERENCES project_projects (project_id),
    source_project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    source_revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    source_kind TEXT NOT NULL CHECK (source_kind IN ('copy', 'named_version', 'backup')),
    source_named_version_id TEXT REFERENCES project_named_versions (version_id),
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX project_origins_source_idx
    ON project_origins (source_project_id, source_kind);

CREATE TABLE project_editing_drafts (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('brief', 'script', 'parameters', 'storyboard')),
    target_key TEXT NOT NULL,
    target_json TEXT NOT NULL,
    draft_id TEXT NOT NULL UNIQUE,
    base_revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    draft_seq INTEGER NOT NULL CHECK (draft_seq >= 1),
    schema_version INTEGER NOT NULL CHECK (schema_version > 0),
    payload_json TEXT NOT NULL,
    asset_refs_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, project_id, actor_id, kind, target_key)
);
CREATE INDEX project_editing_drafts_actor_idx
    ON project_editing_drafts (workspace_id, project_id, actor_id, updated_at_ms DESC);

CREATE TABLE project_draft_requests (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    request_key TEXT NOT NULL,
    request_digest TEXT NOT NULL CHECK (length(request_digest) = 64),
    draft_id TEXT NOT NULL,
    draft_seq INTEGER NOT NULL CHECK (draft_seq >= 1),
    schema_version INTEGER NOT NULL CHECK (schema_version > 0),
    saved_at_ms INTEGER NOT NULL,
    stale INTEGER NOT NULL CHECK (stale IN (0, 1)),
    content_digest TEXT NOT NULL CHECK (length(content_digest) = 64),
    PRIMARY KEY (workspace_id, project_id, actor_id, request_key)
);

CREATE TABLE project_resume_positions (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    view TEXT NOT NULL CHECK (view IN ('brief', 'storyboard', 'animation', 'timeline')),
    selection_json TEXT NOT NULL,
    playhead_json TEXT NOT NULL,
    schema_version INTEGER NOT NULL CHECK (schema_version > 0),
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, project_id, actor_id)
);

CREATE TABLE project_proposals (
    proposal_id TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    base_revision_id TEXT NOT NULL REFERENCES project_revisions (revision_id),
    targets_json TEXT NOT NULL,
    input_drafts_json TEXT NOT NULL,
    commands_json TEXT NOT NULL,
    command_digest TEXT NOT NULL CHECK (length(command_digest) = 64),
    changed_objects_json TEXT NOT NULL,
    affected_scene_ids_json TEXT NOT NULL,
    warnings_json TEXT NOT NULL,
    missing_requirements_json TEXT NOT NULL,
    disposition TEXT NOT NULL CHECK (
        disposition IN ('pending', 'adopted', 'dismissed', 'superseded')
    ),
    adopted_revision_id TEXT REFERENCES project_revisions (revision_id),
    adopted_unchanged INTEGER NOT NULL CHECK (adopted_unchanged IN (0, 1)),
    consumed_drafts_json TEXT NOT NULL,
    adopted_changed_objects_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    recipe_provenance_json TEXT
);
CREATE INDEX project_proposals_scope_idx
    ON project_proposals (workspace_id, project_id, actor_id, disposition, created_at_ms, proposal_id);

CREATE TABLE project_proposal_adoptions (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    request_digest TEXT NOT NULL CHECK (length(request_digest) = 64),
    proposal_id TEXT NOT NULL REFERENCES project_proposals (proposal_id),
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, project_id, actor_id, idempotency_key)
);

CREATE TABLE content_assets (
    asset_id TEXT PRIMARY KEY NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    media_type TEXT NOT NULL,
    byte_len INTEGER NOT NULL CHECK (byte_len >= 0),
    original_name TEXT,
    rights_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_assets_hash_idx ON content_assets (content_hash);

CREATE TABLE content_artifacts (
    artifact_id TEXT PRIMARY KEY NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    media_type TEXT NOT NULL,
    byte_len INTEGER NOT NULL CHECK (byte_len >= 0),
    kind TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_artifacts_hash_idx ON content_artifacts (content_hash);

CREATE TABLE plan_plans (
    plan_id TEXT PRIMARY KEY NOT NULL,
    plan_json TEXT NOT NULL
);

CREATE TABLE job_jobs (
    job_id TEXT PRIMARY KEY NOT NULL,
    plan_id TEXT NOT NULL REFERENCES plan_plans (plan_id),
    plan_hash TEXT NOT NULL CHECK (length(plan_hash) = 64),
    kind TEXT NOT NULL,
    state TEXT NOT NULL,
    progress_json TEXT NOT NULL,
    cancel_requested INTEGER NOT NULL CHECK (cancel_requested IN (0, 1)),
    aggregate_version INTEGER NOT NULL CHECK (aggregate_version >= 0),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    terminal_reason TEXT
);
CREATE INDEX job_jobs_plan_idx ON job_jobs (plan_id);

CREATE TABLE job_attempts (
    job_id TEXT NOT NULL REFERENCES job_jobs (job_id),
    plan_node_id TEXT NOT NULL,
    attempt_no INTEGER NOT NULL CHECK (attempt_no >= 0),
    state TEXT NOT NULL,
    lease_epoch INTEGER NOT NULL CHECK (lease_epoch >= 0),
    lease_ref TEXT,
    checkpoint_ref TEXT,
    result_refs_json TEXT NOT NULL,
    error_json TEXT,
    started_at_ms INTEGER,
    ended_at_ms INTEGER,
    PRIMARY KEY (job_id, plan_node_id, attempt_no)
);

CREATE TABLE job_leases (
    lease_id TEXT PRIMARY KEY NOT NULL,
    job_id TEXT NOT NULL REFERENCES job_jobs (job_id),
    plan_node_id TEXT NOT NULL,
    attempt_no INTEGER NOT NULL CHECK (attempt_no >= 0),
    lease_epoch INTEGER NOT NULL CHECK (lease_epoch >= 0),
    expires_at_ms INTEGER NOT NULL
);
CREATE INDEX job_leases_latest_idx
    ON job_leases (job_id, plan_node_id, lease_epoch DESC, attempt_no DESC);

CREATE TABLE policy_grants (
    grant_id TEXT PRIMARY KEY NOT NULL,
    grant_json TEXT NOT NULL
);

CREATE TABLE policy_budget_entries (
    entry_id TEXT PRIMARY KEY NOT NULL,
    entry_json TEXT NOT NULL
);


CREATE TABLE event_outbox (
    event_id TEXT PRIMARY KEY NOT NULL,
    event_type TEXT NOT NULL,
    occurred_at_ms INTEGER NOT NULL,
    event_json TEXT NOT NULL,
    dispatched_at_ms INTEGER
);
CREATE INDEX event_outbox_pending_idx
    ON event_outbox (dispatched_at_ms, occurred_at_ms, event_id);


CREATE TABLE event_deliveries (
    event_id TEXT NOT NULL REFERENCES event_outbox (event_id),
    consumer TEXT NOT NULL,
    consumed_at_ms INTEGER NOT NULL,
    PRIMARY KEY (event_id, consumer)
);
CREATE INDEX event_deliveries_consumer_idx
    ON event_deliveries (consumer, consumed_at_ms);


CREATE TABLE content_import_reports (
    job_id TEXT PRIMARY KEY NOT NULL REFERENCES job_jobs (job_id),
    import_id TEXT NOT NULL UNIQUE,
    plan_id TEXT NOT NULL,
    report_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_import_reports_plan_idx
    ON content_import_reports (plan_id);


ALTER TABLE content_assets
    ADD COLUMN asset_kind TEXT NOT NULL DEFAULT 'source_asset';

CREATE TABLE content_representations (
    representation_id TEXT PRIMARY KEY NOT NULL,
    asset_id TEXT NOT NULL REFERENCES content_assets (asset_id),
    artifact_id TEXT REFERENCES content_artifacts (artifact_id),
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    purpose TEXT NOT NULL,
    representation_kind TEXT NOT NULL,
    media_type TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_representations_asset_idx
    ON content_representations (asset_id);

CREATE TABLE content_asset_usages (
    usage_id TEXT PRIMARY KEY NOT NULL,
    asset_id TEXT NOT NULL REFERENCES content_assets (asset_id),
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    representation_id TEXT REFERENCES content_representations (representation_id),
    purpose TEXT NOT NULL,
    project_id TEXT REFERENCES project_projects (project_id),
    revision_id TEXT REFERENCES project_revisions (revision_id),
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_asset_usages_asset_idx
    ON content_asset_usages (asset_id);
CREATE INDEX content_asset_usages_revision_idx
    ON content_asset_usages (revision_id);

CREATE TABLE content_asset_relations (
    relation_id TEXT PRIMARY KEY NOT NULL,
    from_asset_id TEXT NOT NULL REFERENCES content_assets (asset_id),
    from_content_hash TEXT NOT NULL CHECK (length(from_content_hash) = 64),
    to_asset_id TEXT NOT NULL REFERENCES content_assets (asset_id),
    to_content_hash TEXT NOT NULL CHECK (length(to_content_hash) = 64),
    relation_kind TEXT NOT NULL,
    project_id TEXT REFERENCES project_projects (project_id),
    revision_id TEXT REFERENCES project_revisions (revision_id),
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX content_asset_relations_from_idx
    ON content_asset_relations (from_asset_id);
CREATE INDEX content_asset_relations_to_idx
    ON content_asset_relations (to_asset_id);

CREATE TABLE content_asset_access (
    asset_id TEXT PRIMARY KEY NOT NULL REFERENCES content_assets (asset_id),
    access_scope TEXT NOT NULL CHECK (access_scope IN ('workspace', 'project')),
    owner_project_id TEXT REFERENCES project_projects (project_id),
    updated_at_ms INTEGER NOT NULL,
    CHECK (
        (access_scope = 'workspace' AND owner_project_id IS NULL)
        OR (access_scope = 'project' AND owner_project_id IS NOT NULL)
    )
);
CREATE INDEX content_asset_access_owner_idx
    ON content_asset_access (owner_project_id);

CREATE TABLE content_asset_references (
    reference_id TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    asset_id TEXT NOT NULL REFERENCES content_assets (asset_id),
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    purpose TEXT NOT NULL CHECK (purpose IN ('editing', 'production')),
    access_scope TEXT NOT NULL CHECK (access_scope IN ('workspace', 'project')),
    owner_project_id TEXT REFERENCES project_projects (project_id),
    attached_by TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    UNIQUE (workspace_id, project_id, asset_id, content_hash, purpose)
);
CREATE INDEX content_asset_references_project_idx
    ON content_asset_references (workspace_id, project_id, created_at_ms, reference_id);
CREATE INDEX content_asset_references_asset_idx
    ON content_asset_references (asset_id);

CREATE TABLE content_asset_reference_requests (
    workspace_id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project_projects (project_id),
    actor_id TEXT NOT NULL,
    request_key TEXT NOT NULL,
    request_digest TEXT NOT NULL CHECK (length(request_digest) = 64),
    reference_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, project_id, actor_id, request_key)
);


CREATE TABLE content_import_sessions (
    import_id TEXT PRIMARY KEY NOT NULL,
    job_id TEXT NOT NULL REFERENCES job_jobs (job_id),
    plan_id TEXT NOT NULL REFERENCES plan_plans (plan_id),
    source_kind TEXT NOT NULL,
    source_name TEXT NOT NULL,
    purpose TEXT NOT NULL,
    state TEXT NOT NULL,
    asset_id TEXT REFERENCES content_assets (asset_id),
    content_hash TEXT CHECK (content_hash IS NULL OR length(content_hash) = 64),
    media_type TEXT,
    byte_len INTEGER CHECK (byte_len IS NULL OR byte_len >= 0),
    error TEXT,
    created_at_ms INTEGER NOT NULL,
    closed_at_ms INTEGER
);
CREATE INDEX content_import_sessions_job_idx
    ON content_import_sessions (job_id, created_at_ms);


CREATE TABLE content_knowledge_entries (
    knowledge_id TEXT PRIMARY KEY NOT NULL,
    kind TEXT NOT NULL,
    scope TEXT NOT NULL,
    project_id TEXT REFERENCES project_projects (project_id),
    source_ref TEXT NOT NULL,
    source_hash TEXT NOT NULL CHECK (length(source_hash) = 64),
    locator TEXT NOT NULL,
    version INTEGER NOT NULL CHECK (version > 0),
    status TEXT NOT NULL,
    trust_tier TEXT NOT NULL DEFAULT 'T2',
    applicability_json TEXT NOT NULL,
    rights_ref TEXT NOT NULL,
    review_ref TEXT,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    tags_json TEXT NOT NULL,
    keywords_json TEXT NOT NULL,
    search_text TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    CHECK (
        (scope = 'workspace' AND project_id IS NULL)
        OR (scope = 'project' AND project_id IS NOT NULL)
    )
);
CREATE INDEX content_knowledge_entries_project_idx
    ON content_knowledge_entries (project_id, status, knowledge_id);
CREATE INDEX content_knowledge_entries_status_idx
    ON content_knowledge_entries (status, knowledge_id);


CREATE TABLE content_retention_roots (
    target_kind TEXT NOT NULL CHECK (target_kind IN ('asset', 'artifact')),
    target_id TEXT NOT NULL,
    root_kind TEXT NOT NULL CHECK (root_kind IN ('user_lock', 'delivered_artifact')),
    reason TEXT NOT NULL,
    created_by TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (target_kind, target_id, root_kind),
    CHECK (
        root_kind != 'delivered_artifact'
        OR target_kind = 'artifact'
    )
);
CREATE INDEX content_retention_roots_target_idx
    ON content_retention_roots (target_kind, target_id);


CREATE TABLE policy_epochs (
    workspace_id TEXT PRIMARY KEY NOT NULL,
    epoch INTEGER NOT NULL CHECK (epoch > 0)
);


CREATE TABLE delivery_acceptance_reports (
    acceptance_id TEXT PRIMARY KEY NOT NULL,
    job_id TEXT NOT NULL UNIQUE REFERENCES job_jobs (job_id),
    report_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);


CREATE TABLE delivery_export_receipts (
    receipt_id TEXT PRIMARY KEY NOT NULL,
    job_id TEXT NOT NULL REFERENCES job_jobs (job_id),
    receipt_json TEXT NOT NULL,
    exported_at_ms INTEGER NOT NULL
);

CREATE INDEX delivery_export_receipts_job_idx
    ON delivery_export_receipts (job_id, exported_at_ms);


CREATE TABLE plan_estimates (
    estimate_id TEXT PRIMARY KEY NOT NULL,
    plan_id TEXT NOT NULL,
    estimate_json TEXT NOT NULL,
    observed_at_ms INTEGER NOT NULL
);

CREATE INDEX plan_estimates_plan_idx
    ON plan_estimates (plan_id, observed_at_ms);

CREATE TABLE plan_route_decisions (
    decision_id TEXT PRIMARY KEY NOT NULL,
    plan_id TEXT NOT NULL,
    decision_json TEXT NOT NULL,
    observed_at_ms INTEGER NOT NULL
);

CREATE INDEX plan_route_decisions_plan_idx
    ON plan_route_decisions (plan_id, observed_at_ms);


CREATE TABLE capability_registry_snapshots (
    snapshot_hash TEXT PRIMARY KEY NOT NULL,
    snapshot_json TEXT NOT NULL,
    captured_at_ms INTEGER NOT NULL
);

CREATE INDEX capability_registry_snapshots_captured_idx
    ON capability_registry_snapshots (captured_at_ms);


CREATE TABLE job_remote_operations (
    operation_id TEXT PRIMARY KEY NOT NULL,
    job_id TEXT NOT NULL REFERENCES job_jobs (job_id),
    plan_node_id TEXT NOT NULL,
    attempt_no INTEGER NOT NULL CHECK (attempt_no > 0),
    lease_epoch INTEGER NOT NULL CHECK (lease_epoch >= 0),
    provider TEXT NOT NULL,
    request_fingerprint TEXT NOT NULL CHECK (length(request_fingerprint) = 64),
    provider_task_id TEXT,
    state TEXT NOT NULL,
    budget_entry_id TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    resolved_at_ms INTEGER,
    error_json TEXT,
    FOREIGN KEY (job_id, plan_node_id, attempt_no)
        REFERENCES job_attempts (job_id, plan_node_id, attempt_no)
);
CREATE INDEX job_remote_operations_job_idx
    ON job_remote_operations (job_id, created_at_ms);
CREATE INDEX job_remote_operations_unknown_idx
    ON job_remote_operations (state, updated_at_ms);


CREATE TABLE content_component_packs (
    pack_id TEXT NOT NULL,
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    manifest_json TEXT NOT NULL,
    review_ref TEXT NOT NULL,
    registered_at_ms INTEGER NOT NULL CHECK (registered_at_ms > 0),
    lifecycle_state TEXT NOT NULL DEFAULT 'enabled'
        CHECK (lifecycle_state IN ('enabled', 'disabled', 'uninstalled')),
    lifecycle_updated_at_ms INTEGER NOT NULL DEFAULT 0
        CHECK (lifecycle_updated_at_ms >= 0),
    PRIMARY KEY (pack_id, version),
    UNIQUE (content_hash)
);
CREATE INDEX content_component_packs_registered_idx
    ON content_component_packs (registered_at_ms, pack_id, version);

CREATE TABLE content_host_skills (
    skill_id TEXT NOT NULL,
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    license_identifier TEXT NOT NULL,
    license_notice TEXT,
    sbom_hash TEXT NOT NULL CHECK (length(sbom_hash) = 64),
    lifecycle_state TEXT NOT NULL DEFAULT 'enabled'
        CHECK (lifecycle_state IN ('enabled', 'disabled', 'uninstalled')),
    installed_at_ms INTEGER NOT NULL CHECK (installed_at_ms > 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= installed_at_ms),
    PRIMARY KEY (skill_id, version),
    UNIQUE (content_hash)
);
CREATE INDEX content_host_skills_installed_idx
    ON content_host_skills (installed_at_ms, skill_id, version);

CREATE TABLE workspace_settings (
    singleton_id INTEGER PRIMARY KEY NOT NULL CHECK (singleton_id = 1),
    settings_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= 0)
);

CREATE TABLE analysis_artifacts (
    analysis_version TEXT NOT NULL,
    artifact_kind TEXT NOT NULL CHECK (artifact_kind IN (
        'transcript', 'content_outline', 'clip_candidate_set',
        'reframe_plan', 'visual_tag_set', 'publish_metadata_draft'
    )),
    artifact_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
    PRIMARY KEY (analysis_version, artifact_kind)
);
CREATE INDEX analysis_artifacts_created_idx
    ON analysis_artifacts (created_at_ms, analysis_version, artifact_kind);

CREATE TABLE analysis_chunk_plans (
    analysis_version TEXT PRIMARY KEY NOT NULL,
    chunk_plan_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0)
);

CREATE TABLE analysis_chunk_checkpoints (
    analysis_version TEXT NOT NULL,
    chunk_index INTEGER NOT NULL CHECK (chunk_index >= 0),
    checkpoint_json TEXT NOT NULL,
    saved_at_ms INTEGER NOT NULL CHECK (saved_at_ms >= 0),
    PRIMARY KEY (analysis_version, chunk_index)
);

CREATE TABLE delivery_profiles (
    profile_id TEXT NOT NULL,
    version TEXT NOT NULL,
    profile_hash TEXT NOT NULL UNIQUE CHECK (length(profile_hash) = 64),
    profile_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
    PRIMARY KEY (profile_id, version)
);

CREATE TABLE delivery_revisions (
    delivery_revision_id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL,
    revision_id TEXT NOT NULL,
    profile_id TEXT NOT NULL,
    profile_version TEXT NOT NULL,
    revision_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= created_at_ms)
);
CREATE INDEX delivery_revisions_revision_idx
    ON delivery_revisions (project_id, revision_id, created_at_ms, delivery_revision_id);

CREATE TABLE agent_runs (
    run_id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL,
    revision_id TEXT NOT NULL,
    run_json TEXT NOT NULL,
    started_at_ms INTEGER NOT NULL CHECK (started_at_ms > 0),
    updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= started_at_ms)
);
CREATE INDEX agent_runs_project_idx
    ON agent_runs (project_id, updated_at_ms, run_id);

CREATE TABLE content_pack_documents (
    pack_kind TEXT NOT NULL CHECK (pack_kind IN ('template', 'brand', 'scenario_kit', 'recipe')),
    pack_id TEXT NOT NULL,
    version TEXT NOT NULL,
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    document_json TEXT NOT NULL,
    review_ref TEXT NOT NULL,
    registered_at_ms INTEGER NOT NULL CHECK (registered_at_ms > 0),
    PRIMARY KEY (pack_kind, pack_id, version),
    UNIQUE (content_hash)
);
CREATE INDEX content_pack_documents_registered_idx
    ON content_pack_documents (pack_kind, registered_at_ms, pack_id, version);

CREATE TABLE segment_cache (
    cache_key TEXT PRIMARY KEY NOT NULL CHECK (length(cache_key) = 64),
    dependency_json TEXT NOT NULL,
    job_id TEXT NOT NULL,
    artifact_id TEXT NOT NULL REFERENCES content_artifacts (artifact_id),
    content_hash TEXT NOT NULL CHECK (length(content_hash) = 64),
    plan_node_id TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0)
);

CREATE INDEX segment_cache_created_idx
    ON segment_cache (created_at_ms);

CREATE TABLE job_execution_records (
    job_id TEXT NOT NULL,
    plan_hash TEXT NOT NULL CHECK (length(plan_hash) = 64),
    node_id TEXT NOT NULL,
    attempt_no INTEGER NOT NULL CHECK (attempt_no >= 0),
    lease_epoch INTEGER NOT NULL CHECK (lease_epoch >= 0),
    actual_provider TEXT NOT NULL,
    actual_route TEXT NOT NULL,
    actual_cache_hit INTEGER NOT NULL CHECK (actual_cache_hit IN (0, 1)),
    input_output_hashes_json TEXT NOT NULL,
    actual_duration_ms INTEGER,
    resource_use TEXT,
    billed_or_unknown_cost INTEGER NOT NULL,
    cost_unknown INTEGER NOT NULL CHECK (cost_unknown IN (0, 1)),
    diagnostic_refs_json TEXT NOT NULL,
    observed_dependencies_json TEXT NOT NULL DEFAULT '[]',
    cache_undeclared INTEGER NOT NULL DEFAULT 0 CHECK (cache_undeclared IN (0, 1)),
    recorded_at_ms INTEGER NOT NULL CHECK (recorded_at_ms > 0),
    PRIMARY KEY (job_id, node_id, attempt_no, lease_epoch, actual_cache_hit)
);

CREATE INDEX job_execution_records_job_idx
    ON job_execution_records (job_id, recorded_at_ms);
