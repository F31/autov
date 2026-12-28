use autov_contracts::checks::{
    CheckCounts, CheckCoverage, CheckIssue, CheckScope, CheckScopeStatus, CheckSeverity,
    CheckSnapshot, CheckTarget, CHECK_RULE_SET_VERSION,
};
use autov_contracts::content::ContentHash;
use autov_contracts::ids::ProjectId;
use autov_contracts::quality_checks::{
    EvaluateQualityChecksRequest, Q0MediaCheckInput, Q1LimitedCheckInput,
};
use autov_core::checks::{
    evaluate_q0_media_checks, evaluate_q1_limited_checks, evaluate_quality_check_report,
    merge_quality_check_report,
};
use std::collections::BTreeSet;

fn target() -> CheckTarget {
    CheckTarget::Project {
        project_id: ProjectId::new("project-quality").expect("project"),
    }
}

fn q0_valid() -> Q0MediaCheckInput {
    Q0MediaCheckInput {
        target: target(),
        evidence_refs: vec![ContentHash::from_bytes(b"quality-evidence")],
        decode_ok: true,
        frame_count: 300,
        expected_frame_count: 300,
        duration_ms: 10_000,
        expected_duration_ms: 10_000,
        stream_count: 2,
        expected_stream_count: 2,
        subtitle_stream_count: 1,
        expected_subtitle_stream_count: 1,
        has_audio: true,
        integrated_lufs: Some(-16.0),
        true_peak_dbfs: Some(-2.0),
        silence_ratio: 0.1,
        sync_offset_ms: 0,
        color_valid: true,
    }
}

fn rules(issues: &[CheckIssue]) -> BTreeSet<String> {
    issues.iter().map(|issue| issue.rule_id.clone()).collect()
}

#[test]
fn q0_valid_media_has_no_issues_and_severe_failures_block() {
    assert!(evaluate_q0_media_checks(&q0_valid()).is_empty());
    let mut bad = q0_valid();
    bad.decode_ok = false;
    bad.frame_count = 299;
    bad.duration_ms = 10_500;
    bad.stream_count = 1;
    bad.subtitle_stream_count = 0;
    bad.integrated_lufs = Some(-10.0);
    bad.true_peak_dbfs = Some(0.0);
    bad.silence_ratio = 0.5;
    bad.sync_offset_ms = 250;
    bad.color_valid = false;
    let issues = evaluate_q0_media_checks(&bad);
    let ids = rules(&issues);
    for expected in [
        "q0.decode",
        "q0.frame_count",
        "q0.duration",
        "q0.stream_count",
        "q0.subtitle_streams",
        "q0.loudness",
        "q0.true_peak",
        "q0.silence",
        "q0.sync",
        "q0.color",
    ] {
        assert!(ids.contains(expected), "missing rule {expected}");
    }
    for issue in &issues {
        assert_eq!(issue.scope, CheckScope::Delivery);
        assert!(!issue.evidence_refs.is_empty());
    }
    assert!(issues
        .iter()
        .any(|issue| issue.rule_id == "q0.decode" && issue.severity == CheckSeverity::Error));
    let mut invalid = q0_valid();
    invalid.silence_ratio = f32::NAN;
    let issues = evaluate_q0_media_checks(&invalid);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].rule_id, "q0.measurement_invalid");
    assert_eq!(issues[0].severity, CheckSeverity::Error);
    assert!(issues[0].missing_evidence);
}

#[test]
fn q1_limited_diagnostics_preserve_rule_target_and_severity() {
    let input = Q1LimitedCheckInput {
        target: target(),
        evidence_refs: vec![ContentHash::from_bytes(b"q1-evidence")],
        missing_fonts: vec!["Noto Sans SC".to_owned()],
        overflow_objects: vec!["headline".to_owned()],
        occlusion_risks: vec!["portrait presenter".to_owned()],
        missing_items: vec!["asset-123".to_owned()],
        unresolved_parameters: vec!["component slot title".to_owned()],
    };
    let issues = evaluate_q1_limited_checks(&input);
    let ids = rules(&issues);
    assert_eq!(ids.len(), 5);
    for expected in [
        "q1.missing_font",
        "q1.overflow",
        "q1.occlusion_risk",
        "q1.missing_item",
        "q1.unresolved_parameter",
    ] {
        assert!(ids.contains(expected), "missing rule {expected}");
    }
    let missing_item = issues
        .iter()
        .find(|issue| issue.rule_id == "q1.missing_item")
        .expect("missing item issue");
    assert_eq!(missing_item.severity, CheckSeverity::Error);
    assert!(missing_item.message.contains("asset-123"));
    assert_eq!(missing_item.target, target());
    assert_eq!(missing_item.scope, CheckScope::Composition);
    assert!(issues
        .iter()
        .all(|issue| issue.rule_version == "v096-check-v1"));
}

#[test]
fn quality_report_aggregates_counts_and_blocks_on_errors() {
    let report = evaluate_quality_check_report(&EvaluateQualityChecksRequest {
        q0: vec![q0_valid()],
        q1: vec![Q1LimitedCheckInput {
            target: target(),
            evidence_refs: Vec::new(),
            missing_fonts: vec!["Noto".to_owned()],
            overflow_objects: Vec::new(),
            occlusion_risks: Vec::new(),
            missing_items: vec!["asset-1".to_owned()],
            unresolved_parameters: Vec::new(),
        }],
    })
    .expect("quality report");
    assert_eq!(report.issues.len(), 2);
    assert_eq!(report.counts.total, 2);
    assert_eq!(report.counts.error, 1);
    assert_eq!(report.counts.warning, 1);
    assert_eq!(report.counts.blocking, 1);
    assert!(report.blocking);
    let valid = evaluate_quality_check_report(&EvaluateQualityChecksRequest {
        q0: vec![q0_valid()],
        q1: Vec::new(),
    })
    .expect("valid report");
    assert!(valid.issues.is_empty());
    assert!(!valid.blocking);
    assert_eq!(valid.counts.total, 0);
}

fn empty_snapshot() -> CheckSnapshot {
    let project_id = ProjectId::new("project-quality").expect("project");
    let revision_id = autov_contracts::ids::RevisionId::new("revision-quality").expect("revision");
    CheckSnapshot {
        snapshot_id: "snapshot-quality".to_owned(),
        workspace_id: autov_contracts::ids::WorkspaceId::default_workspace().expect("workspace"),
        project_id,
        revision_id: revision_id.clone(),
        head_revision_id: revision_id,
        stale: false,
        stale_reason: None,
        rule_set_version: CHECK_RULE_SET_VERSION.to_owned(),
        input_digest: ContentHash::from_bytes(b"quality-snapshot"),
        generated_at_ms: 1_000,
        scopes: vec![
            CheckScopeStatus {
                scope: CheckScope::Composition,
                coverage: CheckCoverage::Executed,
                reason: None,
                issue_count: 0,
            },
            CheckScopeStatus {
                scope: CheckScope::Delivery,
                coverage: CheckCoverage::Executed,
                reason: None,
                issue_count: 0,
            },
        ],
        issues: Vec::new(),
        counts: CheckCounts::default(),
        draft_issues: Vec::new(),
        draft_counts: CheckCounts::default(),
        complete: true,
        passed: true,
    }
}

#[test]
fn merged_quality_issues_block_and_a_fresh_post_fix_snapshot_recovers() {
    let report = evaluate_quality_check_report(&EvaluateQualityChecksRequest {
        q0: Vec::new(),
        q1: vec![Q1LimitedCheckInput {
            target: target(),
            evidence_refs: Vec::new(),
            missing_fonts: Vec::new(),
            overflow_objects: Vec::new(),
            occlusion_risks: Vec::new(),
            missing_items: vec!["asset-1".to_owned()],
            unresolved_parameters: Vec::new(),
        }],
    })
    .expect("report");
    let mut snapshot = empty_snapshot();
    merge_quality_check_report(&mut snapshot, &report).expect("merge");
    assert!(!snapshot.passed);
    assert_eq!(snapshot.counts.blocking, 1);
    assert_eq!(snapshot.scopes[0].issue_count, 1);
    let mut fixed = empty_snapshot();
    let clean = evaluate_quality_check_report(&EvaluateQualityChecksRequest {
        q0: Vec::new(),
        q1: Vec::new(),
    })
    .expect("clean report");
    merge_quality_check_report(&mut fixed, &clean).expect("merge clean");
    assert!(fixed.passed);
    assert_eq!(fixed.counts.total, 0);
}
