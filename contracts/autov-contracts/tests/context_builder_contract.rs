use autov_contracts::content::ContentHash;
use autov_contracts::context_builder::{
    build_context_bundle, ContextAuthority, ContextCandidate, ContextSourceRef,
};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{ProjectId, RevisionId};

fn candidate(
    id: &str,
    project_id: &ProjectId,
    tokens: u32,
    hard: bool,
    priority: u8,
) -> ContextCandidate {
    let content = format!("content-{id}");
    ContextCandidate {
        item_id: id.to_owned(),
        source: ContextSourceRef {
            source_kind: ContextAuthority::Policy,
            trust_tier: None,
            source_id: format!("src-{id}"),
            version: "1.0.0".to_owned(),
            reason: "current project policy".to_owned(),
            content_hash: ContentHash::from_bytes(content.as_bytes()),
            project_id: Some(project_id.clone()),
        },
        content,
        token_count: tokens,
        hard_constraint: hard,
        authorized: true,
        priority,
    }
}

#[test]
fn context_builder_excludes_other_project_items_and_keeps_provenance() {
    let project = ProjectId::new("context-project").unwrap();
    let other = ProjectId::new("other-project").unwrap();
    let revision = RevisionId::new("context-revision").unwrap();
    let bundle = build_context_bundle(
        project.clone(),
        revision,
        100,
        vec![
            candidate("hard", &project, 20, true, 0),
            candidate("private", &other, 10, false, 100),
        ],
    )
    .expect("bundle");
    assert_eq!(bundle.items.len(), 1);
    assert_eq!(bundle.items[0].item_id, "hard");
    assert_eq!(bundle.excluded_unauthorized_items, 1);
    assert_eq!(bundle.omitted_authorized_items, 0);
    assert!(!bundle.truncated);
    assert_eq!(bundle.items[0].source.version, "1.0.0");
    assert!(!bundle.items[0].source.reason.is_empty());
    assert_eq!(
        bundle.items[0].source.content_hash,
        ContentHash::from_bytes(b"content-hard")
    );
    assert!(bundle.items.iter().all(|item| item.item_id != "private"));
    bundle.validate().expect("bundle validates");
}

#[test]
fn token_budget_truncates_optional_items_but_never_hard_constraints() {
    let project = ProjectId::new("context-project").unwrap();
    let revision = RevisionId::new("context-revision").unwrap();
    let bundle = build_context_bundle(
        project.clone(),
        revision,
        45,
        vec![
            candidate("hard", &project, 20, true, 0),
            candidate("low", &project, 15, false, 1),
            candidate("high", &project, 25, false, 9),
        ],
    )
    .expect("bundle");
    assert_eq!(bundle.items[0].item_id, "hard");
    assert!(bundle.items.iter().any(|item| item.item_id == "hard"));
    assert!(bundle.items.iter().any(|item| item.item_id == "high"));
    assert!(!bundle.items.iter().any(|item| item.item_id == "low"));
    assert_eq!(bundle.used_tokens, 45);
    assert_eq!(bundle.omitted_authorized_items, 1);
    assert!(bundle.truncated);
    assert!(bundle.hard_constraints_preserved);
    bundle.validate().expect("bundle validates");
    let too_small = build_context_bundle(
        project,
        RevisionId::new("context-revision-2").unwrap(),
        19,
        vec![candidate(
            "hard",
            &project_id("context-project"),
            20,
            true,
            0,
        )],
    );
    assert_eq!(
        too_small
            .expect_err("hard constraints cannot be truncated")
            .code,
        ErrorCode::ValidationFailed
    );
}

fn project_id(value: &str) -> ProjectId {
    ProjectId::new(value).expect("project id")
}
