use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::source_evidence::{
    ClaimBasis, ClaimLocation, ClaimRecord, ClaimReviewStatus, ReviewBurnInStrategy,
    ReviewMarkingPolicy, SourceEvidenceRef,
};

fn evidence(basis: ClaimBasis, hash: bool) -> SourceEvidenceRef {
    SourceEvidenceRef {
        evidence_id: "evidence-1".to_owned(),
        basis,
        source_hash: hash.then(|| ContentHash::from_bytes(b"source evidence")),
        note: Some("evidence note".to_owned()),
    }
}

fn claim(basis: ClaimBasis, status: ClaimReviewStatus) -> ClaimRecord {
    ClaimRecord {
        claim_id: "claim-1".to_owned(),
        text: "A factual or illustrative statement".to_owned(),
        basis,
        evidence_refs: vec![evidence(basis, true)],
        location: ClaimLocation {
            page: Some(2),
            segment_id: Some("seg-1".to_owned()),
            timecode_ms: Some(1_250),
        },
        review_status: status,
    }
}

#[test]
fn evidence_basis_requires_matching_source_hash_and_user_accept_is_not_verification() {
    let sourced = claim(ClaimBasis::Sourced, ClaimReviewStatus::Pending);
    sourced.validate().expect("sourced proof");
    assert!(sourced.is_fact_verified());
    let illustrative = claim(ClaimBasis::Illustrative, ClaimReviewStatus::Accepted);
    illustrative.validate().expect("illustrative");
    assert!(!illustrative.is_fact_verified());
    let no_hash = ClaimRecord {
        evidence_refs: vec![evidence(ClaimBasis::Measured, false)],
        ..claim(ClaimBasis::Measured, ClaimReviewStatus::Accepted)
    };
    assert_eq!(
        no_hash
            .validate()
            .expect_err("no source hash rejected")
            .code,
        ErrorCode::ValidationFailed
    );
    assert!(!no_hash.is_fact_verified());
    let unsupported = ClaimRecord {
        evidence_refs: Vec::new(),
        ..claim(ClaimBasis::Sourced, ClaimReviewStatus::Accepted)
    };
    assert_eq!(
        unsupported
            .validate()
            .expect_err("no evidence real structure rejected")
            .code,
        ErrorCode::ValidationFailed
    );
}

#[test]
fn claim_locations_and_review_burn_in_mark_pending_or_illustrative_claims() {
    let mut location = ClaimLocation {
        page: None,
        segment_id: None,
        timecode_ms: None,
    };
    assert!(location.validate().is_err());
    location.page = Some(1);
    location.validate().expect("page location");
    location.page = None;
    location.segment_id = Some("seg-1".to_owned());
    location.validate().expect("segment location");
    location.segment_id = None;
    location.timecode_ms = Some(10);
    location.validate().expect("timecode location");
    let policy = ReviewMarkingPolicy {
        strategy: ReviewBurnInStrategy::PendingAndIllustrative,
    };
    let pending = claim(ClaimBasis::Sourced, ClaimReviewStatus::Pending);
    let accepted = claim(ClaimBasis::Measured, ClaimReviewStatus::Accepted);
    let illustrative = claim(ClaimBasis::Illustrative, ClaimReviewStatus::Accepted);
    assert!(policy.should_burn_in(&pending));
    assert!(policy
        .mark_text(&pending)
        .expect("pending mark")
        .contains("sourced"));
    assert!(!policy.should_burn_in(&accepted));
    assert!(policy.should_burn_in(&illustrative));
    assert!(policy
        .mark_text(&illustrative)
        .expect("illustrative mark")
        .contains("illustrative"));
    assert_eq!(
        ReviewMarkingPolicy {
            strategy: ReviewBurnInStrategy::None
        }
        .mark_text(&illustrative),
        None
    );
}
