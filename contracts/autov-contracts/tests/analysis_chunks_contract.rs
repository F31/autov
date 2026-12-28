use autov_contracts::analysis::{
    AnalysisSourceRef, AnalysisTimeRange, CandidateReviewState, ClipCandidate, ClipCandidateSet,
    TranscriptArtifact, TranscriptCue, ANALYSIS_SCHEMA_VERSION,
};
use autov_contracts::analysis_chunks::{
    merge_clip_candidates, plan_analysis_chunks, resume_analysis_plan, AnalysisCoverageStatus,
    ChunkCheckpoint,
};
use autov_contracts::content::ContentHash;
use autov_contracts::ids::AssetId;

fn source() -> AnalysisSourceRef {
    AnalysisSourceRef {
        asset_id: AssetId::new("asset-chunks").expect("asset"),
        content_hash: ContentHash::from_bytes(b"source-chunks"),
    }
}

fn transcript() -> TranscriptArtifact {
    TranscriptArtifact {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "chunks-1".to_owned(),
        source: source(),
        language: "zh".to_owned(),
        cues: vec![TranscriptCue {
            cue_id: "cue-1".to_owned(),
            range: AnalysisTimeRange {
                start_ms: 0,
                end_ms: 1_000,
            },
            text: "第一句".to_owned(),
        }],
    }
}

#[test]
fn chunk_plan_covers_range_with_bounded_overlap() {
    let plan = plan_analysis_chunks(
        source(),
        "chunks-1",
        AnalysisTimeRange {
            start_ms: 0,
            end_ms: 25_000,
        },
        10_000,
        1_000,
        "chunk",
    )
    .expect("chunk plan");
    plan.validate().expect("valid plan");
    assert_eq!(plan.chunks.len(), 3);
    assert_eq!(plan.chunks[0].core_range.end_ms, 10_000);
    assert_eq!(plan.chunks[0].context_range.end_ms, 11_000);
    assert_eq!(plan.chunks[1].context_range.start_ms, 9_000);
    assert_eq!(plan.chunks[2].core_range.end_ms, 25_000);
    assert!(plan_analysis_chunks(
        source(),
        "chunks-1",
        AnalysisTimeRange {
            start_ms: 0,
            end_ms: 25_000
        },
        10_000,
        10_000,
        "chunk"
    )
    .is_err());
}

#[test]
fn checkpoint_resume_reports_partial_and_final_coverage() {
    let plan = plan_analysis_chunks(
        source(),
        "chunks-1",
        AnalysisTimeRange {
            start_ms: 0,
            end_ms: 25_000,
        },
        10_000,
        1_000,
        "chunk",
    )
    .expect("chunk plan");
    let checkpoint = |index: usize| ChunkCheckpoint {
        chunk_id: plan.chunks[index].chunk_id.clone(),
        chunk_index: plan.chunks[index].index,
        analysis_version: plan.analysis_version.clone(),
        source: plan.source.clone(),
        processed_range: plan.chunks[index].core_range.clone(),
        candidate_ids: vec!["candidate-1".to_owned()],
    };
    let partial = resume_analysis_plan(&plan, &[checkpoint(1)]).expect("partial resume");
    assert_eq!(partial.completed_chunks, vec![1]);
    assert_eq!(partial.pending_chunks, vec![0, 2]);
    assert_eq!(partial.status, AnalysisCoverageStatus::Partial);
    assert_eq!(partial.coverage_basis_points, 4_000);
    let final_report = resume_analysis_plan(&plan, &[checkpoint(0), checkpoint(1), checkpoint(2)])
        .expect("final resume");
    assert_eq!(final_report.status, AnalysisCoverageStatus::Final);
    assert!(final_report.pending_chunks.is_empty());
    assert_eq!(final_report.coverage_basis_points, 10_000);
    let mut bad = checkpoint(0);
    bad.analysis_version = "old".to_owned();
    assert!(resume_analysis_plan(&plan, &[bad]).is_err());
}

#[test]
fn merged_candidates_dedupe_and_sort_across_chunks() {
    let transcript = transcript();
    let candidate = |id: &str, score: f64| ClipCandidate {
        candidate_id: id.to_owned(),
        source: source(),
        analysis_version: "chunks-1".to_owned(),
        range: AnalysisTimeRange {
            start_ms: 0,
            end_ms: 1_000,
        },
        cue_ids: vec!["cue-1".to_owned()],
        score,
        reasons: vec!["chunk boundary".to_owned()],
        review_state: CandidateReviewState::Pending,
        requires_review: false,
    };
    let set = |id: &str, score: f64| ClipCandidateSet {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "chunks-1".to_owned(),
        source: source(),
        candidates: vec![candidate(id, score)],
    };
    let merged = merge_clip_candidates(&transcript, &[set("low", 0.3), set("high", 0.9)])
        .expect("merged candidates");
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].candidate_id, "high");
    assert_eq!(merged[0].score, 0.9);
}
