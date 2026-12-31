use autov_contracts::capability::{CapabilityHealth, CapabilityId};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{ProjectId, WorkspaceId};
use autov_contracts::observation::{
    CapabilityContractRef, CapabilityDisclosure, CapabilityDisclosureBody,
    CapabilityDisclosureLevel, CapabilityDisclosureRequest, CompactObservation, ObservationIssue,
    ObservationScope, ObservationSubjectKind,
};

fn contract_ref() -> CapabilityContractRef {
    CapabilityContractRef {
        capability_id: CapabilityId::Scene2DRender,
        version: "1".to_owned(),
        build_hash: ContentHash::from_bytes(b"scene2d-build-1"),
        health: CapabilityHealth::Available,
    }
}

fn disclosure(level: CapabilityDisclosureLevel) -> CapabilityDisclosure {
    let body = match level {
        CapabilityDisclosureLevel::L0 => CapabilityDisclosureBody::L0 {
            purpose: "Render a reviewed 2D scene composition".to_owned(),
        },
        CapabilityDisclosureLevel::L1 => CapabilityDisclosureBody::L1 {
            summary: "Deterministic scene frames with cancel support".to_owned(),
            input_type: "RenderSpec".to_owned(),
            output_type: "RenderedFrames".to_owned(),
            supports_cancel: true,
            reviewed_recipes: Vec::new(),
            reviewed_recipes_truncated: false,
        },
        CapabilityDisclosureLevel::L2 => CapabilityDisclosureBody::L2 {
            full_schema: serde_json::json!({
                "type": "object",
                "required": ["scene", "frame_range"]
            }),
        },
    };
    CapabilityDisclosure {
        contract: contract_ref(),
        body,
    }
}

fn disclosure_request(
    level: CapabilityDisclosureLevel,
    expected_version: Option<&str>,
    expected_build_hash: Option<ContentHash>,
) -> CapabilityDisclosureRequest {
    CapabilityDisclosureRequest {
        capability_id: CapabilityId::Scene2DRender,
        level,
        expected_version: expected_version.map(str::to_owned),
        expected_build_hash,
    }
}

fn observation() -> CompactObservation {
    CompactObservation {
        scope: ObservationScope {
            actor: "local-user".to_owned(),
            workspace_id: WorkspaceId::default_workspace().expect("workspace"),
            project_id: ProjectId::new("project-1").ok(),
        },
        subject_kind: ObservationSubjectKind::AcceptanceReport,
        subject_id: "acceptance-1".to_owned(),
        domain_status: "pending_review".to_owned(),
        summary: "Output rendered; two blocking issues remain".to_owned(),
        object_refs: vec!["scene-1".to_owned(), "artifact-render-1".to_owned()],
        blocking_issues: vec![ObservationIssue {
            code: "subtitle_overflow".to_owned(),
            message: "caption extends beyond the safe area".to_owned(),
        }],
        authorization_gaps: vec!["voice-license-pending".to_owned()],
        unchecked_gaps: vec!["third-party-asset-provenance".to_owned()],
        review_state: Some("pending".to_owned()),
        evidence_refs: vec!["evidence:acceptance-1".to_owned()],
        full_report_ref: Some("artifact:acceptance-1".to_owned()),
        truncated: true,
        omitted_count: 42,
    }
}

#[test]
fn capability_disclosure_levels_have_distinct_minimal_shapes() {
    for level in [
        CapabilityDisclosureLevel::L0,
        CapabilityDisclosureLevel::L1,
        CapabilityDisclosureLevel::L2,
    ] {
        let disclosure = disclosure(level);
        assert_eq!(disclosure.level(), level);
        disclosure.validate().expect("valid disclosure");
        disclosure_request(
            level,
            Some("1"),
            Some(ContentHash::from_bytes(b"scene2d-build-1")),
        )
        .validate_against(&disclosure)
        .expect("request matches current contract");
    }

    let mut empty_purpose = disclosure(CapabilityDisclosureLevel::L0);
    if let CapabilityDisclosureBody::L0 { purpose } = &mut empty_purpose.body {
        purpose.clear();
    }
    assert_eq!(
        empty_purpose
            .validate()
            .expect_err("empty L0 purpose must fail")
            .code,
        ErrorCode::ValidationFailed
    );

    let mut non_object_schema = disclosure(CapabilityDisclosureLevel::L2);
    if let CapabilityDisclosureBody::L2 { full_schema } = &mut non_object_schema.body {
        *full_schema = serde_json::json!(["not", "an", "object"]);
    }
    assert_eq!(
        non_object_schema
            .validate()
            .expect_err("non-object L2 schema must fail")
            .code,
        ErrorCode::ValidationFailed
    );
}

#[test]
fn capability_disclosure_l1_validates_reviewed_recipe_slots() {
    let mut disclosure = disclosure(CapabilityDisclosureLevel::L1);
    let CapabilityDisclosureBody::L1 {
        reviewed_recipes, ..
    } = &mut disclosure.body
    else {
        panic!("expected L1 body");
    };
    reviewed_recipes.push(autov_contracts::observation::CapabilityReviewedRecipe {
        recipe_id: "recipe.reviewed".to_owned(),
        version: "1.0.0".to_owned(),
        content_hash: ContentHash::from_bytes(b"reviewed-recipe"),
        title: "Reviewed recipe".to_owned(),
        summary: "Reviewed slots for a capability".to_owned(),
        scenario_tags: vec!["training".to_owned()],
        required_inputs: vec!["script".to_owned()],
        allowed_features: vec!["2d".to_owned()],
        available: true,
        slots: vec![autov_contracts::observation::CapabilitySlotSummary {
            component_id: "card".to_owned(),
            version: "1.0.0".to_owned(),
            slot_name: "title".to_owned(),
            kind: autov_contracts::component_pack::ComponentSlotKind::Text,
            required: true,
            has_default: true,
            max_text_bytes: Some(32),
            minimum: None,
            maximum: None,
            unit: None,
        }],
    });
    disclosure
        .validate()
        .expect("valid reviewed recipe summary");

    if let CapabilityDisclosureBody::L1 {
        reviewed_recipes, ..
    } = &mut disclosure.body
    {
        reviewed_recipes[0].slots[0].minimum = Some(5.0);
        reviewed_recipes[0].slots[0].maximum = Some(1.0);
    }
    assert_eq!(
        disclosure
            .validate()
            .expect_err("reversed slot bounds must fail")
            .code,
        ErrorCode::ValidationFailed
    );
}

#[test]
fn capability_disclosure_rejects_stale_version_hash_and_level() {
    let disclosure = disclosure(CapabilityDisclosureLevel::L2);
    let stale_version = disclosure_request(
        CapabilityDisclosureLevel::L2,
        Some("2"),
        Some(ContentHash::from_bytes(b"scene2d-build-1")),
    )
    .validate_against(&disclosure)
    .expect_err("stale version must fail");
    assert_eq!(
        stale_version
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("stale_version"))
    );

    let stale_hash = disclosure_request(
        CapabilityDisclosureLevel::L2,
        Some("1"),
        Some(ContentHash::from_bytes(b"scene2d-build-2")),
    )
    .validate_against(&disclosure)
    .expect_err("stale hash must fail");
    assert_eq!(
        stale_hash
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("stale_build_hash"))
    );

    let wrong_level = disclosure_request(
        CapabilityDisclosureLevel::L1,
        Some("1"),
        Some(ContentHash::from_bytes(b"scene2d-build-1")),
    )
    .validate_against(&disclosure)
    .expect_err("wrong level must fail");
    assert_eq!(
        wrong_level
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("disclosure_mismatch"))
    );
}

#[test]
fn truncated_observation_keeps_blocking_gaps_and_review_state() {
    let observation = observation();
    observation.validate().expect("valid truncated observation");
    assert!(observation.truncated);
    assert_eq!(observation.blocking_issues.len(), 1);
    assert_eq!(observation.authorization_gaps.len(), 1);
    assert_eq!(observation.unchecked_gaps.len(), 1);
    assert_eq!(observation.review_state.as_deref(), Some("pending"));
    assert!(observation.full_report_ref.is_some());
    assert_eq!(observation.omitted_count, 42);
}

#[test]
fn truncation_and_observation_invariants_are_enforced() {
    let mut missing_report = observation();
    missing_report.full_report_ref = None;
    let error = missing_report
        .validate()
        .expect_err("truncated observation needs full report ref");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("incomplete_truncation"))
    );

    let mut inconsistent_omitted = observation();
    inconsistent_omitted.truncated = false;
    let error = inconsistent_omitted
        .validate()
        .expect_err("non-truncated observation cannot omit items");
    assert_eq!(
        error
            .details
            .as_ref()
            .and_then(|details| details.get("reason")),
        Some(&serde_json::json!("inconsistent_truncation"))
    );

    let mut empty_issue_code = observation();
    empty_issue_code.blocking_issues[0].code.clear();
    assert_eq!(
        empty_issue_code
            .validate()
            .expect_err("empty issue code must fail")
            .code,
        ErrorCode::ValidationFailed
    );

    let mut empty_actor = observation();
    empty_actor.scope.actor.clear();
    assert_eq!(
        empty_actor
            .validate()
            .expect_err("empty actor must fail")
            .code,
        ErrorCode::ValidationFailed
    );
}
