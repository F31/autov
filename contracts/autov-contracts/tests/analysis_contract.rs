use autov_contracts::analysis::{
    AnalysisArtifact, AnalysisSourceRef, AnalysisTimeRange, ClipCandidate, ClipCandidateSet,
    ContentOutline, NormalizedRect, OutlineSection, PublishMetadataDraft, ReframeAspect,
    ReframePlan, ReframePreset, TranscriptArtifact, TranscriptCue, VisualContentKind, VisualTag,
    VisualTagSet, ANALYSIS_SCHEMA_VERSION,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::AssetId;

fn source() -> AnalysisSourceRef {
    AnalysisSourceRef {
        asset_id: AssetId::new("asset-analysis").expect("asset id"),
        content_hash: ContentHash::from_bytes(b"source-v1"),
    }
}

fn transcript() -> TranscriptArtifact {
    TranscriptArtifact {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "analysis-1".to_owned(),
        source: source(),
        language: "zh".to_owned(),
        cues: vec![
            TranscriptCue {
                cue_id: "cue-1".to_owned(),
                range: AnalysisTimeRange {
                    start_ms: 0,
                    end_ms: 1_000,
                },
                text: "第一句".to_owned(),
            },
            TranscriptCue {
                cue_id: "cue-2".to_owned(),
                range: AnalysisTimeRange {
                    start_ms: 1_100,
                    end_ms: 2_000,
                },
                text: "第二句".to_owned(),
            },
        ],
    }
}

fn candidate(id: &str, state: autov_contracts::analysis::CandidateReviewState) -> ClipCandidate {
    ClipCandidate {
        candidate_id: id.to_owned(),
        source: source(),
        analysis_version: "analysis-1".to_owned(),
        range: AnalysisTimeRange {
            start_ms: 0,
            end_ms: 2_000,
        },
        cue_ids: vec!["cue-1".to_owned(), "cue-2".to_owned()],
        score: 0.8,
        reasons: vec!["complete semantic boundary".to_owned()],
        review_state: state,
        requires_review: false,
    }
}

#[test]
fn transcript_and_clip_candidates_are_traceable_to_cues() {
    let transcript = transcript();
    transcript.validate().expect("valid transcript");
    let set = ClipCandidateSet {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "analysis-1".to_owned(),
        source: source(),
        candidates: vec![candidate(
            "candidate-1",
            autov_contracts::analysis::CandidateReviewState::Pending,
        )],
    };
    set.validate_against(&transcript)
        .expect("valid candidate set");

    let mut invalid = set.clone();
    invalid.candidates[0].cue_ids = vec!["missing-cue".to_owned()];
    assert_eq!(
        invalid
            .validate_against(&transcript)
            .expect_err("unknown cue rejected")
            .code,
        ErrorCode::ValidationFailed
    );
    let mut invalid = set.clone();
    invalid.candidates[0].source.content_hash = ContentHash::from_bytes(b"other-source");
    assert_eq!(
        invalid
            .validate_against(&transcript)
            .expect_err("source mismatch rejected")
            .code,
        ErrorCode::ValidationFailed
    );
    let mut invalid = set.clone();
    invalid.candidates[0].score = f64::NAN;
    assert_eq!(
        invalid
            .validate_against(&transcript)
            .expect_err("non-finite score rejected")
            .code,
        ErrorCode::ValidationFailed
    );
}

#[test]
fn analysis_source_revision_change_marks_stale_and_protects_adopted() {
    use autov_contracts::analysis::CandidateReviewState;
    let mut set = ClipCandidateSet {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "analysis-1".to_owned(),
        source: source(),
        candidates: vec![
            candidate("pending", CandidateReviewState::Pending),
            candidate("adopted", CandidateReviewState::Adopted),
        ],
    };
    let changed = set.mark_source_changed(&ContentHash::from_bytes(b"source-v2"), "analysis-2");
    assert_eq!(changed, 2);
    assert_eq!(set.candidates[0].review_state, CandidateReviewState::Stale);
    assert_eq!(
        set.candidates[1].review_state,
        CandidateReviewState::Adopted
    );
    assert!(set.candidates[1].requires_review);
    assert_eq!(
        set.mark_source_changed(&ContentHash::from_bytes(b"source-v2"), "analysis-2"),
        0
    );
}

#[test]
fn outline_visual_tag_reframe_and_publish_metadata_validate() {
    let transcript = transcript();
    let outline = ContentOutline {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "analysis-1".to_owned(),
        source: source(),
        sections: vec![OutlineSection {
            title: "Opening".to_owned(),
            range: AnalysisTimeRange {
                start_ms: 0,
                end_ms: 2_000,
            },
            cue_ids: vec!["cue-1".to_owned(), "cue-2".to_owned()],
        }],
    };
    outline
        .validate_against(&transcript)
        .expect("valid outline");
    let tags = VisualTagSet {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        source: source(),
        analysis_version: "analysis-1".to_owned(),
        tags: vec![VisualTag {
            kind: VisualContentKind::Person,
            range: AnalysisTimeRange {
                start_ms: 0,
                end_ms: 2_000,
            },
            confidence: 0.9,
            reason: "presenter on screen".to_owned(),
        }],
    };
    tags.validate().expect("valid visual tags");
    let reframe = ReframePlan {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        source: source(),
        analysis_version: "analysis-1".to_owned(),
        aspect: ReframeAspect::Portrait9x16,
        preset: ReframePreset::Person,
        crop: NormalizedRect {
            x: 0.25,
            y: 0.0,
            width: 0.5,
            height: 1.0,
        },
    };
    reframe.validate().expect("valid reframe");
    let mut bad_crop = reframe;
    bad_crop.crop.width = 0.9;
    assert_eq!(
        bad_crop
            .validate()
            .expect_err("crop outside frame rejected")
            .code,
        ErrorCode::ValidationFailed
    );
    let metadata = PublishMetadataDraft {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        source: source(),
        analysis_version: "analysis-1".to_owned(),
        title: "Lesson clip".to_owned(),
        description: "Draft metadata for review".to_owned(),
        tags: vec!["education".to_owned()],
        review_state: autov_contracts::analysis::CandidateReviewState::Pending,
    };
    metadata.validate().expect("valid metadata draft");
}

#[test]
fn analysis_artifact_envelope_round_trips_and_validates() {
    let transcript = transcript();
    let artifact = AnalysisArtifact::Transcript(transcript.clone());
    artifact.validate().expect("valid transcript envelope");
    let json = serde_json::to_vec(&artifact).expect("serialize analysis artifact");
    let decoded: AnalysisArtifact = serde_json::from_slice(&json).expect("decode");
    assert_eq!(decoded, artifact);
    let set = AnalysisArtifact::ClipCandidateSet(ClipCandidateSet {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "analysis-1".to_owned(),
        source: source(),
        candidates: vec![candidate(
            "candidate-1",
            autov_contracts::analysis::CandidateReviewState::Pending,
        )],
    });
    set.validate().expect("valid candidate envelope");
    let json = serde_json::to_string(&set).expect("serialize candidate");
    assert!(json.contains("\"kind\":\"clip_candidate_set\""));
}

#[test]
fn pending_candidate_adoption_snapshot_preserves_traceability() {
    use autov_contracts::analysis::CandidateReviewState;
    let set = ClipCandidateSet {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "analysis-1".to_owned(),
        source: source(),
        candidates: vec![
            candidate("pending", CandidateReviewState::Pending),
            candidate("adopted", CandidateReviewState::Adopted),
            candidate("stale", CandidateReviewState::Stale),
        ],
    };
    let adoption = set.prepare_adoption("pending").expect("pending adopts");
    assert_eq!(adoption.candidate_id, "pending");
    assert_eq!(adoption.source, source());
    assert_eq!(adoption.analysis_version, "analysis-1");
    assert_eq!(adoption.score, 0.8);
    assert_eq!(adoption.cue_ids, vec!["cue-1", "cue-2"]);
    assert!(!adoption.reasons.is_empty());
    assert_eq!(
        set.prepare_adoption("adopted")
            .expect_err("already adopted cannot be re-adopted")
            .code,
        ErrorCode::ValidationFailed
    );
    assert_eq!(
        set.prepare_adoption("stale")
            .expect_err("stale requires review")
            .code,
        ErrorCode::ValidationFailed
    );
}
