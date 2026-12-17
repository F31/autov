use autov_contracts::api::{
    CreateLocalImportPlanRequest, HostRequest, HostResponse, RegisterComponentPackRequest,
};
use autov_contracts::capability::SourceFetchPurpose;
use autov_contracts::error::{CoreError, ErrorCode};
use autov_contracts::ids::{AssetId, PackId, WorkspaceId};
use autov_contracts::job::CancelOutcome;
use autov_contracts::project::CreateProjectRequest;
use autov_contracts::project::VideoGoalSpec;

#[test]
fn problematic_host_responses_round_trip_through_json() {
    let responses = vec![
        HostResponse::Projects(Vec::new()),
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
