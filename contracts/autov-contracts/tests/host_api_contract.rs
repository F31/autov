use autov_contracts::api::{
    CreateLocalImportPlanRequest, HostRequest, HostResponse, RegisterComponentPackRequest,
};
use autov_contracts::capability::SourceFetchPurpose;
use autov_contracts::checks::{
    CheckCounts, CheckCoverage, CheckScope, CheckScopeStatus, CheckSnapshot, CheckTarget,
    ListChecksRequest, RecheckRequest, RevalidateCheckIssueRequest, CHECK_RULE_SET_VERSION,
};
use autov_contracts::content::ContentHash;
use autov_contracts::content_library::{
    AssetAccess, AssetAccessScope, AssetReferencePurpose, AttachAssetRequest, DetachAssetRequest,
    ListProjectAssetsRequest, RevokeAssetAccessRequest, SearchAssetLibraryRequest,
    SetAssetAccessScopeRequest,
};
use autov_contracts::draft::{DraftKind, DraftTarget, SaveDraftRequest};
use autov_contracts::editor::{EditorSelection, EditorView, SaveResumePositionRequest};
use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::export_binding::{ConfirmExportRequest, ExportBinding, PrepareExportRequest};
use autov_contracts::ids::{
    AssetId, DraftId, PackId, ProjectId, ProposalId, RevisionId, SceneId, WorkspaceId,
};
use autov_contracts::job::CancelOutcome;
use autov_contracts::project::{
    CompositionCommand, CreateProjectRequest, NameRevisionRequest, ProjectState,
    RenameProjectRequest, SetProjectStateRequest, VideoGoalSpec,
};
use autov_contracts::project_backup::ProjectBackupRequest;
use autov_contracts::project_cards::{ListProjectsRequest, ResumeProjectRequest};
use autov_contracts::proposal::{
    AdoptProposalRequest, DismissProposalRequest, PreviewChangeRequest,
};
use autov_contracts::time::RationalTime;

#[test]
fn problematic_host_responses_round_trip_through_json() {
    let responses = vec![
        HostResponse::Projects(Vec::new()),
        HostResponse::ProjectCards(Vec::new()),
        HostResponse::ProjectCard(None),
        HostResponse::EditingDraft(None),
        HostResponse::EditingDrafts(Vec::new()),
        HostResponse::ResumePosition(None),
        HostResponse::NamedVersions(Vec::new()),
        HostResponse::ProjectOrigin(None),
        HostResponse::AssetLibrary(Vec::new()),
        HostResponse::ProjectAssets(Vec::new()),
        HostResponse::Checks(CheckSnapshot {
            snapshot_id: "check-1".to_owned(),
            workspace_id: WorkspaceId::default_workspace().expect("workspace id"),
            project_id: ProjectId::new("project-1").expect("project id"),
            revision_id: RevisionId::new("revision-1").expect("revision id"),
            head_revision_id: RevisionId::new("revision-1").expect("revision id"),
            stale: false,
            stale_reason: None,
            rule_set_version: CHECK_RULE_SET_VERSION.to_owned(),
            input_digest: ContentHash::new("a".repeat(64)).expect("content hash"),
            generated_at_ms: 1,
            scopes: vec![CheckScopeStatus {
                scope: CheckScope::Composition,
                coverage: CheckCoverage::Executed,
                reason: None,
                issue_count: 0,
            }],
            issues: Vec::new(),
            counts: CheckCounts::default(),
            draft_issues: Vec::new(),
            draft_counts: CheckCounts::default(),
            complete: true,
            passed: true,
        }),
        HostResponse::Project(None),
        HostResponse::Revision(None),
        HostResponse::Job(None),
        HostResponse::Artifact(None),
        HostResponse::Asset(None),
        HostResponse::Assets(Vec::new()),
        HostResponse::ComponentPack(None),
        HostResponse::ComponentPacks(Vec::new()),
        HostResponse::ImportSession(None),
        HostResponse::Cancel(CancelOutcome::Requested),
        HostResponse::Error(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "not available",
        )),
    ];
    for response in responses {
        let json = serde_json::to_string(&response).expect("response serializes");
        let decoded: HostResponse = serde_json::from_str(&json).expect("response deserializes");
        assert_eq!(decoded, response);
    }
}

#[test]
fn check_requests_round_trip() {
    let workspace_id = WorkspaceId::default_workspace().expect("workspace id");
    let project_id = ProjectId::new("project-1").expect("project id");
    for request in [
        HostRequest::ListChecks(ListChecksRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
            revision_id: Some(RevisionId::new("revision-1").expect("revision id")),
            scopes: vec![CheckScope::Composition, CheckScope::Drafts],
        }),
        HostRequest::Recheck(RecheckRequest {
            workspace_id,
            project_id,
            actor_id: "test".to_owned(),
            revision_id: None,
            scopes: Vec::new(),
        }),
    ] {
        let json = serde_json::to_string(&request).expect("request serializes");
        let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
        assert_eq!(decoded, request);
    }
}

#[test]
fn revalidate_check_issue_request_round_trip() {
    let workspace_id = WorkspaceId::default_workspace().expect("workspace id");
    let project_id = ProjectId::new("project-1").expect("project id");
    let request = HostRequest::RevalidateCheckIssue(RevalidateCheckIssueRequest {
        workspace_id,
        project_id: project_id.clone(),
        actor_id: "test".to_owned(),
        revision_id: None,
        issue_id: "issue-1".to_owned(),
        target: CheckTarget::Project { project_id },
    });
    let json = serde_json::to_string(&request).expect("request serializes");
    let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
    assert_eq!(decoded, request);
}

#[test]
fn export_binding_requests_round_trip() {
    let workspace_id = WorkspaceId::default_workspace().expect("workspace id");
    let project_id = ProjectId::new("project-1").expect("project id");
    let revision_id = RevisionId::new("revision-1").expect("revision id");
    for request in [
        HostRequest::PrepareExport(PrepareExportRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
        }),
        HostRequest::ConfirmExport(ConfirmExportRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
            revision_id: revision_id.clone(),
            expected_head_revision_id: revision_id.clone(),
            continue_with_drafts: true,
        }),
    ] {
        let json = serde_json::to_string(&request).expect("request serializes");
        let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
        assert_eq!(decoded, request);
    }
    let binding = ExportBinding {
        binding_id: "export-binding-1".to_owned(),
        workspace_id,
        project_id,
        actor_id: "test".to_owned(),
        revision_id,
        revision_number: 1,
        head_revision_id: RevisionId::new("revision-1").expect("revision id"),
        ignored_draft_ids: Vec::new(),
        drafts_acknowledged: false,
        created_at_ms: 1,
    };
    let json = serde_json::to_string(&HostResponse::ExportBound(binding.clone()))
        .expect("response serializes");
    let decoded: HostResponse = serde_json::from_str(&json).expect("response deserializes");
    assert_eq!(decoded, HostResponse::ExportBound(binding));
}

#[test]
fn list_project_acceptance_reports_request_round_trips() {
    let request = HostRequest::ListProjectAcceptanceReports {
        workspace_id: WorkspaceId::default_workspace().expect("workspace id"),
        project_id: ProjectId::new("project-1").expect("project id"),
    };
    let json = serde_json::to_string(&request).expect("request serializes");
    let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
    assert_eq!(decoded, request);
}

#[test]
fn list_project_jobs_request_round_trips() {
    let request = HostRequest::ListProjectJobs {
        workspace_id: WorkspaceId::default_workspace().expect("workspace id"),
        project_id: ProjectId::new("project-1").expect("project id"),
    };
    let json = serde_json::to_string(&request).expect("request serializes");
    let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
    assert_eq!(decoded, request);
}

#[test]
fn asset_library_requests_round_trip() {
    let workspace_id = WorkspaceId::default_workspace().expect("workspace id");
    let project_id = ProjectId::new("project-1").expect("project id");
    let asset_id = AssetId::new("asset-1").expect("asset id");
    let content_hash = ContentHash::new("a".repeat(64)).expect("content hash");
    let requests = vec![
        HostRequest::SearchAssetLibrary(SearchAssetLibraryRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            query: "shot.png".to_owned(),
            include_unavailable: true,
        }),
        HostRequest::AttachAsset(AttachAssetRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            asset_id: asset_id.clone(),
            content_hash: content_hash.clone(),
            purpose: AssetReferencePurpose::Editing,
            actor: "test".to_owned(),
            request_key: "attach-1".to_owned(),
        }),
        HostRequest::DetachAsset(DetachAssetRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            asset_id: asset_id.clone(),
            content_hash: content_hash.clone(),
            purpose: AssetReferencePurpose::Production,
            actor: "test".to_owned(),
        }),
        HostRequest::ListProjectAssets(ListProjectAssetsRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
        }),
        HostRequest::SetAssetAccessScope(SetAssetAccessScopeRequest {
            workspace_id: workspace_id.clone(),
            asset_id: asset_id.clone(),
            scope: AssetAccessScope::Project,
            owner_project_id: Some(project_id.clone()),
            actor: "test".to_owned(),
        }),
        HostRequest::RevokeAssetAccess(RevokeAssetAccessRequest {
            workspace_id: workspace_id.clone(),
            asset_id,
            actor: "test".to_owned(),
        }),
    ];
    for request in requests {
        let json = serde_json::to_string(&request).expect("request serializes");
        let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
        assert_eq!(decoded, request);
    }
    let access = AssetAccess {
        asset_id: AssetId::new("asset-1").expect("asset id"),
        scope: AssetAccessScope::Workspace,
        owner_project_id: None,
        updated_at_ms: 1,
    };
    let json = serde_json::to_string(&HostResponse::AssetAccess(access.clone()))
        .expect("response serializes");
    let decoded: HostResponse = serde_json::from_str(&json).expect("response deserializes");
    assert_eq!(decoded, HostResponse::AssetAccess(access));
}

#[test]
fn r4_project_editing_and_backup_requests_round_trip() {
    let workspace_id = WorkspaceId::new("default").expect("workspace id");
    let project_id = ProjectId::new("project-1").expect("project id");
    let base_revision_id = RevisionId::new("revision-1").expect("revision id");
    let requests = vec![
        HostRequest::ListProjects(ListProjectsRequest {
            workspace_id: workspace_id.clone(),
            actor_id: "test".to_owned(),
            states: vec![ProjectState::Active, ProjectState::Archived],
            drafts_only: true,
        }),
        HostRequest::ResumeProject(ResumeProjectRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
        }),
        HostRequest::SaveDraft(SaveDraftRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
            kind: DraftKind::Script,
            target: DraftTarget::ProjectRoot,
            base_revision_id: base_revision_id.clone(),
            expected_seq: 0,
            payload: serde_json::json!({"text": "draft"}),
            asset_refs: Vec::new(),
            request_key: "draft-1".to_owned(),
        }),
        HostRequest::ListEditingDrafts {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
        },
        HostRequest::SaveResumePosition(SaveResumePositionRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
            revision_id: base_revision_id.clone(),
            view: EditorView::Brief,
            selection: EditorSelection::ProjectRoot,
            playhead: RationalTime::new(0, 1, 30).expect("playhead"),
        }),
        HostRequest::GetResumePosition {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
        },
        HostRequest::PreviewChange(PreviewChangeRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
            base_revision_id: base_revision_id.clone(),
            targets: vec![DraftTarget::ProjectRoot],
            input_drafts: vec![DraftId::new("draft-1").expect("draft id")],
            commands: Vec::new(),
        }),
        HostRequest::AdoptProposal(AdoptProposalRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
            proposal_id: ProposalId::new("proposal-1").expect("proposal id"),
            expected_base_revision_id: base_revision_id.clone(),
            expected_input_drafts: Vec::new(),
            idempotency_key: "adopt-1".to_owned(),
        }),
        HostRequest::DismissProposal(DismissProposalRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            actor_id: "test".to_owned(),
            proposal_id: ProposalId::new("proposal-1").expect("proposal id"),
        }),
        HostRequest::RenameProject(RenameProjectRequest {
            project_id: project_id.clone(),
            expected_metadata_version: 1,
            name: "Renamed".to_owned(),
            actor: "test".to_owned(),
        }),
        HostRequest::NameRevision(NameRevisionRequest {
            project_id: project_id.clone(),
            revision_id: Some(base_revision_id),
            label: "v1".to_owned(),
            actor: "test".to_owned(),
        }),
        HostRequest::SetProjectState(SetProjectStateRequest {
            project_id: project_id.clone(),
            expected_metadata_version: 1,
            target_state: ProjectState::Archived,
            actor: "test".to_owned(),
        }),
        HostRequest::ListNamedVersions {
            project_id: project_id.clone(),
        },
        HostRequest::GetProjectOrigin {
            project_id: project_id.clone(),
        },
        HostRequest::CreateProjectBackup(ProjectBackupRequest {
            workspace_id: workspace_id.clone(),
            project_id: project_id.clone(),
            selected_draft_ids: vec![DraftId::new("draft-1").expect("draft id")],
            actor: "test".to_owned(),
        }),
        HostRequest::ListProjects(ListProjectsRequest {
            workspace_id: workspace_id.clone(),
            actor_id: "test".to_owned(),
            states: Vec::new(),
            drafts_only: false,
        }),
        HostRequest::ResumeProject(ResumeProjectRequest {
            workspace_id,
            project_id,
            actor_id: "test".to_owned(),
        }),
        HostRequest::SaveDraft(SaveDraftRequest {
            workspace_id: WorkspaceId::default_workspace().expect("workspace id"),
            project_id: ProjectId::new("project-2").expect("project id"),
            actor_id: "test".to_owned(),
            kind: DraftKind::Brief,
            target: DraftTarget::ProjectRoot,
            base_revision_id: RevisionId::new("revision-2").expect("revision id"),
            expected_seq: 1,
            payload: serde_json::json!({"text": "draft"}),
            asset_refs: Vec::new(),
            request_key: "draft-2".to_owned(),
        }),
        HostRequest::PreviewChange(PreviewChangeRequest {
            workspace_id: WorkspaceId::default_workspace().expect("workspace id"),
            project_id: ProjectId::new("project-2").expect("project id"),
            actor_id: "test".to_owned(),
            base_revision_id: RevisionId::new("revision-2").expect("revision id"),
            targets: vec![DraftTarget::ProjectRoot],
            input_drafts: Vec::new(),
            commands: vec![CompositionCommand::AddScene {
                scene_id: SceneId::new("scene-1").expect("scene id"),
                duration: RationalTime::new(1, 1, 1).expect("duration"),
            }],
        }),
        HostRequest::AdoptProposal(AdoptProposalRequest {
            workspace_id: WorkspaceId::default_workspace().expect("workspace id"),
            project_id: ProjectId::new("project-2").expect("project id"),
            actor_id: "test".to_owned(),
            proposal_id: ProposalId::new("proposal-2").expect("proposal id"),
            expected_base_revision_id: RevisionId::new("revision-2").expect("revision id"),
            expected_input_drafts: Vec::new(),
            idempotency_key: "adopt-2".to_owned(),
        }),
        HostRequest::GetProjectOrigin {
            project_id: ProjectId::new("project-2").expect("project id"),
        },
        HostRequest::ListNamedVersions {
            project_id: ProjectId::new("project-2").expect("project id"),
        },
    ];
    for request in requests {
        let value = serde_json::to_value(&request).expect("request serializes");
        let method = value["method"].as_str().expect("method name");
        assert!(
            !method.is_empty() && method.chars().all(|character| character != '-'),
            "method {method} must use snake_case"
        );
        let decoded: HostRequest = serde_json::from_value(value).expect("request deserializes");
        assert_eq!(decoded, request);
    }
    let method = serde_json::to_value(HostRequest::ListProjects(ListProjectsRequest {
        workspace_id: WorkspaceId::default_workspace().expect("workspace id"),
        actor_id: "test".to_owned(),
        states: Vec::new(),
        drafts_only: false,
    }))
    .expect("request serializes")["method"]
        .as_str()
        .expect("method name")
        .to_owned();
    assert_eq!(method, "list_projects");
    let method = serde_json::to_value(HostRequest::NameRevision(NameRevisionRequest {
        project_id: ProjectId::new("project-1").expect("project id"),
        revision_id: None,
        label: "v1".to_owned(),
        actor: "test".to_owned(),
    }))
    .expect("request serializes")["method"]
        .as_str()
        .expect("method name")
        .to_owned();
    assert_eq!(method, "name_revision");
}

#[test]
fn component_pack_requests_round_trip() {
    for request in [
        HostRequest::RegisterComponentPack(RegisterComponentPackRequest {
            source_path: "C:/packs/card.json".to_owned(),
            review_ref: "review:pack-card@1.0.0".to_owned(),
        }),
        HostRequest::GetComponentPack {
            pack_id: PackId::new("pack-card").expect("pack id"),
            version: "1.0.0".to_owned(),
        },
        HostRequest::ListComponentPacks,
    ] {
        let json = serde_json::to_string(&request).expect("request serializes");
        let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
        assert_eq!(decoded, request);
    }
}

#[test]
fn content_hub_asset_requests_round_trip() {
    for request in [
        HostRequest::ListAssets,
        HostRequest::GetAsset {
            asset_id: AssetId::new("asset-1").expect("id"),
        },
    ] {
        let json = serde_json::to_string(&request).expect("request serializes");
        let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
        assert_eq!(decoded, request);
    }
}

#[test]
fn local_import_plan_request_round_trips() {
    let request = HostRequest::CreateLocalImportPlan(CreateLocalImportPlanRequest {
        source_path: "C:/media/example.png".to_owned(),
        purpose: SourceFetchPurpose::ImportForEditing,
        access_right_confirmed: true,
        use_right_confirmed: true,
        declarant: "test-user".to_owned(),
        max_bytes: 1024,
        acquired_at_ms: 1,
        dataset: None,
    });
    let json = serde_json::to_string(&request).expect("request serializes");
    let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
    assert_eq!(decoded, request);
}

#[test]
fn project_create_request_round_trips_as_an_internally_tagged_request() {
    let request = HostRequest::ProjectCreate(Box::new(CreateProjectRequest {
        workspace_id: WorkspaceId::new("default").expect("id"),
        project_id: None,
        name: "demo".to_owned(),
        goal: VideoGoalSpec::new("demo"),
        initial_composition: None,
        actor: "test".to_owned(),
    }));
    let json = serde_json::to_string(&request).expect("request serializes");
    let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
    assert_eq!(decoded, request);
}

#[test]
fn preview_frame_request_round_trips_and_validates_inputs() {
    let request = HostRequest::PreviewFrame(autov_contracts::api::PreviewFrameRequest {
        project_id: ProjectId::new("project-1").expect("project id"),
        revision_id: RevisionId::new("revision-1").expect("revision id"),
        frame_index: 12,
        fps: autov_contracts::time::Fps::new(30, 1).expect("fps"),
        fonts: vec![autov_contracts::capability::FontResource {
            family: "Noto Sans SC".to_owned(),
            path: "C:/media/font.ttf".to_owned(),
            sha256: ContentHash::new("c".repeat(64)).expect("content hash"),
        }],
        actor_id: "test".to_owned(),
        request_key: "preview:review-1:12".to_owned(),
    });
    let json = serde_json::to_string(&request).expect("request serializes");
    let decoded: HostRequest = serde_json::from_str(&json).expect("request deserializes");
    assert_eq!(decoded, request);

    let mut blank_actor = match &request {
        HostRequest::PreviewFrame(request) => request.clone(),
        other => panic!("unexpected request: {other:?}"),
    };
    blank_actor.actor_id = "  ".to_owned();
    assert_eq!(
        blank_actor.validate().expect_err("blank actor").code,
        ErrorCode::ValidationFailed
    );

    let mut bad_key = match &request {
        HostRequest::PreviewFrame(request) => request.clone(),
        other => panic!("unexpected request: {other:?}"),
    };
    bad_key.request_key = "has spaces".to_owned();
    assert_eq!(
        bad_key.validate().expect_err("bad key").code,
        ErrorCode::ValidationFailed
    );
}
