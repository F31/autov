use autov_contracts::analysis::{
    AnalysisArtifact, AnalysisArtifactKind, AnalysisArtifactRecord, AnalysisSourceRef,
    AnalysisTimeRange, TranscriptArtifact, TranscriptCue, ANALYSIS_SCHEMA_VERSION,
};
use autov_contracts::analysis_chunks::{
    plan_analysis_chunks, AnalysisCoverageStatus, ChunkCheckpoint,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::AssetId;
use autov_infra::SqliteUnitOfWork;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("autov-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(path.join(".autov"))?;
        Ok(Self { path })
    }

    fn database(&self) -> PathBuf {
        self.path.join(".autov").join("autov.db")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn record() -> AnalysisArtifactRecord {
    let source = AnalysisSourceRef {
        asset_id: AssetId::new("asset-analysis").expect("asset id"),
        content_hash: ContentHash::from_bytes(b"source-v1"),
    };
    let transcript = TranscriptArtifact {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "analysis-1".to_owned(),
        source: source.clone(),
        language: "zh".to_owned(),
        cues: vec![TranscriptCue {
            cue_id: "cue-1".to_owned(),
            range: AnalysisTimeRange {
                start_ms: 0,
                end_ms: 1_000,
            },
            text: "第一句".to_owned(),
        }],
    };
    AnalysisArtifactRecord {
        analysis_version: "analysis-1".to_owned(),
        source,
        artifact: AnalysisArtifact::Transcript(transcript),
        created_at_ms: 1_000,
    }
}

#[test]
fn analysis_artifact_record_round_trips_and_rejects_payload_mismatch(
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("analysis-artifact")?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let stored = autov_core::analysis::store_analysis_artifact(&mut uow, &record())?;
    assert_eq!(stored, record());
    drop(uow);

    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let found = autov_core::analysis::get_analysis_artifact(
        &mut uow,
        "analysis-1",
        AnalysisArtifactKind::Transcript,
    )?
    .expect("transcript persisted");
    assert_eq!(found, record());
    assert_eq!(
        autov_core::analysis::list_analysis_artifacts(&mut uow)?.len(),
        1
    );
    let mut invalid = record();
    invalid.analysis_version = "analysis-other".to_owned();
    let error = autov_core::analysis::store_analysis_artifact(&mut uow, &invalid)
        .expect_err("record/artifact version mismatch rejected");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(
        autov_core::analysis::list_analysis_artifacts(&mut uow)?.len(),
        1
    );
    Ok(())
}

#[test]
fn chunk_plan_and_checkpoint_resume_survive_reopen() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = TestDir::new("analysis-chunks-persist")?;
    let source = record().source;
    let plan = plan_analysis_chunks(
        source.clone(),
        "chunks-persist-1",
        AnalysisTimeRange {
            start_ms: 0,
            end_ms: 25_000,
        },
        10_000,
        1_000,
        "chunk",
    )?;
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    let saved_plan = autov_core::analysis::save_analysis_chunk_plan(&mut uow, &plan, 1_000)?;
    assert_eq!(saved_plan, plan);
    assert_eq!(
        autov_core::analysis::get_analysis_chunk_plan(&mut uow, "chunks-persist-1")?,
        Some(plan.clone())
    );
    let checkpoint = ChunkCheckpoint {
        chunk_id: plan.chunks[1].chunk_id.clone(),
        chunk_index: 1,
        analysis_version: "chunks-persist-1".to_owned(),
        source,
        processed_range: plan.chunks[1].core_range.clone(),
        candidate_ids: vec!["candidate-1".to_owned()],
    };
    autov_core::analysis::save_chunk_checkpoint(&mut uow, &checkpoint, 2_000)?;
    drop(uow);
    let mut uow = SqliteUnitOfWork::open(workspace.database())?;
    assert_eq!(
        autov_core::analysis::get_analysis_chunk_plan(&mut uow, "chunks-persist-1")?,
        Some(plan.clone())
    );
    let report =
        autov_core::analysis::resume_persisted_analysis_plan(&mut uow, "chunks-persist-1")?
            .expect("persisted plan");
    assert_eq!(report.completed_chunks, vec![1]);
    assert_eq!(report.pending_chunks, vec![0, 2]);
    assert_eq!(report.coverage_basis_points, 4_000);
    assert_eq!(report.status, AnalysisCoverageStatus::Partial);
    let mut changed = plan;
    changed.total_range.end_ms = 30_000;
    changed.chunks[2].core_range.end_ms = 30_000;
    changed.chunks[2].context_range.end_ms = 30_000;
    assert_eq!(
        autov_core::analysis::save_analysis_chunk_plan(&mut uow, &changed, 3_000)
            .expect_err("different plan conflicts")
            .code,
        ErrorCode::AlreadyExists
    );
    Ok(())
}
