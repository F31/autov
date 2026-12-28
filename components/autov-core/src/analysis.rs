use crate::project::apply_commands_in_current_transaction;
use crate::transaction::within_transaction;
use autov_contracts::analysis::generate_clip_candidates_from_seeds;
use autov_contracts::analysis::{
    AdoptClipCandidateRequest, AnalysisArtifact, AnalysisArtifactKind, AnalysisArtifactRecord,
    AnalysisSourceRef, CandidateReviewState, ClipCandidateAdoption, ClipCandidateGenerationOutcome,
    GenerateClipCandidatesRequest, RegisterAuthorSubtitleRequest, TranscriptArtifact,
};
use autov_contracts::analysis_chunks::{
    resume_analysis_plan, AnalysisChunkPlan, AnalysisResumeReport, ChunkCheckpoint,
};
use autov_contracts::analysis_subtitles::parse_subtitles;
use autov_contracts::composition::{TrackItem, TrackItemSource};
use autov_contracts::content::AssetRef;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::{Repositories, UnitOfWork};
use autov_contracts::project::{ApplyCommandsRequest, CommandResult, CompositionCommand};
use autov_contracts::time::{RationalTime, TimeInterval};

pub fn get_analysis_artifact(
    uow: &mut dyn UnitOfWork,
    analysis_version: &str,
    kind: AnalysisArtifactKind,
) -> CoreResult<Option<AnalysisArtifactRecord>> {
    within_transaction(uow, |repositories| {
        repositories
            .analysis()
            .get_analysis_artifact(analysis_version, kind)
    })
}

pub fn list_analysis_artifacts(
    uow: &mut dyn UnitOfWork,
) -> CoreResult<Vec<AnalysisArtifactRecord>> {
    within_transaction(uow, |repositories| {
        repositories.analysis().list_analysis_artifacts()
    })
}

pub fn store_analysis_artifact(
    uow: &mut dyn UnitOfWork,
    record: &AnalysisArtifactRecord,
) -> CoreResult<AnalysisArtifactRecord> {
    record.validate()?;
    within_transaction(uow, |repositories| {
        repositories.analysis().insert_analysis_artifact(record)?;
        Ok(record.clone())
    })
}

pub fn adopt_clip_candidate(
    uow: &mut dyn UnitOfWork,
    request: &AdoptClipCandidateRequest,
    now_ms: i64,
) -> CoreResult<CommandResult> {
    request.validate()?;
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "clip candidate adoption time must be positive",
        ));
    }
    within_transaction(uow, |repositories| {
        let mut record = repositories
            .analysis()
            .get_analysis_artifact(
                &request.analysis_version,
                AnalysisArtifactKind::ClipCandidateSet,
            )?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "clip candidate set {} was not found",
                    request.analysis_version
                ))
            })?;
        let AnalysisArtifact::ClipCandidateSet(mut set) = record.artifact.clone() else {
            return Err(CoreError::validation(
                "analysis artifact is not a clip candidate set",
            ));
        };
        let candidate = set
            .candidates
            .iter()
            .find(|candidate| candidate.candidate_id == request.candidate_id)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::NotFound,
                    format!("clip candidate {:?} was not found", request.candidate_id),
                )
            })?;
        let already_adopted = candidate.review_state == CandidateReviewState::Adopted;
        if already_adopted
            && repositories
                .idempotency()
                .get(
                    &request.project_id,
                    &request.actor,
                    &request.idempotency_key,
                )?
                .is_none()
        {
            return Err(CoreError::new(
                ErrorCode::AlreadyExists,
                "clip candidate was already adopted",
            ));
        }
        let adoption = if already_adopted {
            ClipCandidateAdoption {
                candidate_id: candidate.candidate_id.clone(),
                source: candidate.source.clone(),
                analysis_version: candidate.analysis_version.clone(),
                range: candidate.range.clone(),
                cue_ids: candidate.cue_ids.clone(),
                score: candidate.score,
                reasons: candidate.reasons.clone(),
            }
        } else {
            set.prepare_adoption(&request.candidate_id)?
        };
        let range_start_ms = i64::try_from(adoption.range.start_ms)
            .map_err(|_| CoreError::validation("candidate range start is out of range"))?;
        let range_end_ms = i64::try_from(adoption.range.end_ms)
            .map_err(|_| CoreError::validation("candidate range end is out of range"))?;
        let duration_ms = range_end_ms
            .checked_sub(range_start_ms)
            .filter(|value| *value > 0)
            .ok_or_else(|| CoreError::validation("candidate range duration is invalid"))?;
        let timeline_start_ms = i64::try_from(request.timeline_start_ms)
            .map_err(|_| CoreError::validation("timeline start is out of range"))?;
        let source_start = RationalTime::from_millis(range_start_ms).map_err(|error| {
            CoreError::validation(format!("invalid candidate start: {error:?}"))
        })?;
        let source_end = RationalTime::from_millis(range_end_ms)
            .map_err(|error| CoreError::validation(format!("invalid candidate end: {error:?}")))?;
        let source_range = TimeInterval::new(source_start, source_end).map_err(|error| {
            CoreError::validation(format!("invalid candidate range: {error:?}"))
        })?;
        let item = TrackItem {
            id: request.item_id.clone(),
            source: TrackItemSource::Asset {
                asset: AssetRef {
                    asset_id: adoption.source.asset_id.clone(),
                    content_hash: adoption.source.content_hash.clone(),
                },
            },
            start: RationalTime::from_millis(timeline_start_ms).map_err(|error| {
                CoreError::validation(format!("invalid timeline start: {error:?}"))
            })?,
            duration: RationalTime::from_millis(duration_ms).map_err(|error| {
                CoreError::validation(format!("invalid clip duration: {error:?}"))
            })?,
            source_range: Some(source_range),
            speed: Default::default(),
        };
        let command_request = ApplyCommandsRequest {
            project_id: request.project_id.clone(),
            base_revision_id: request.base_revision_id.clone(),
            idempotency_key: request.idempotency_key.clone(),
            commands: vec![CompositionCommand::AddTrackItem {
                track_id: request.track_id.clone(),
                item,
            }],
            actor: request.actor.clone(),
        };
        let result = apply_commands_in_current_transaction(repositories, &command_request, now_ms)?;
        if !already_adopted {
            set.mark_adopted(&request.candidate_id)?;
            record.artifact = AnalysisArtifact::ClipCandidateSet(set);
            repositories.analysis().update_analysis_artifact(&record)?;
        }
        Ok(result)
    })
}

pub fn register_author_subtitle_artifact(
    uow: &mut dyn UnitOfWork,
    request: &RegisterAuthorSubtitleRequest,
    now_ms: i64,
) -> CoreResult<AnalysisArtifactRecord> {
    request.validate()?;
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "subtitle registration time must be positive",
        ));
    }
    let cues = parse_subtitles(&request.content, request.format)?;
    let transcript = TranscriptArtifact {
        schema_version: autov_contracts::analysis::ANALYSIS_SCHEMA_VERSION,
        analysis_version: request.analysis_version.clone(),
        source: request.source.clone(),
        language: request.language.clone(),
        cues,
    };
    transcript.validate()?;
    let record = AnalysisArtifactRecord {
        analysis_version: request.analysis_version.clone(),
        source: request.source.clone(),
        artifact: AnalysisArtifact::Transcript(transcript),
        created_at_ms: now_ms,
    };
    record.validate()?;
    within_transaction(uow, |repositories| {
        let saved = if let Some(existing) = repositories
            .analysis()
            .get_analysis_artifact(&request.analysis_version, AnalysisArtifactKind::Transcript)?
        {
            if existing.source == record.source && existing.artifact == record.artifact {
                existing
            } else {
                return Err(CoreError::new(
                    ErrorCode::AlreadyExists,
                    "author transcript already exists with different source/content",
                ));
            }
        } else {
            repositories.analysis().insert_analysis_artifact(&record)?;
            record
        };
        mark_older_candidate_sets_stale(repositories, &request.source, &request.analysis_version)?;
        Ok(saved)
    })
}

fn mark_older_candidate_sets_stale(
    repositories: &mut dyn Repositories,
    source: &AnalysisSourceRef,
    current_analysis_version: &str,
) -> CoreResult<()> {
    for mut record in repositories.analysis().list_analysis_artifacts()? {
        let AnalysisArtifact::ClipCandidateSet(mut set) = record.artifact.clone() else {
            continue;
        };
        if set.source.asset_id != source.asset_id {
            continue;
        }
        let changed = set.mark_source_changed(&source.content_hash, current_analysis_version);
        if changed == 0 {
            continue;
        }
        record.artifact = AnalysisArtifact::ClipCandidateSet(set);
        repositories.analysis().update_analysis_artifact(&record)?;
    }
    Ok(())
}

pub fn generate_author_clip_candidates(
    uow: &mut dyn UnitOfWork,
    request: &GenerateClipCandidatesRequest,
    now_ms: i64,
) -> CoreResult<ClipCandidateGenerationOutcome> {
    request.validate()?;
    if now_ms <= 0 {
        return Err(CoreError::validation(
            "candidate generation time must be positive",
        ));
    }
    within_transaction(uow, |repositories| {
        let transcript_record = repositories
            .analysis()
            .get_analysis_artifact(&request.analysis_version, AnalysisArtifactKind::Transcript)?
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "transcript for analysis version {} was not found",
                    request.analysis_version
                ))
            })?;
        let AnalysisArtifact::Transcript(transcript) = transcript_record.artifact else {
            return Err(CoreError::validation(
                "analysis artifact is not a transcript",
            ));
        };
        let report = generate_clip_candidates_from_seeds(
            &transcript,
            &request.seeds,
            &request.candidate_prefix,
        )?;
        let record = AnalysisArtifactRecord {
            analysis_version: request.analysis_version.clone(),
            source: transcript.source,
            artifact: AnalysisArtifact::ClipCandidateSet(report.candidate_set),
            created_at_ms: now_ms,
        };
        record.validate()?;
        if let Some(existing) = repositories.analysis().get_analysis_artifact(
            &request.analysis_version,
            AnalysisArtifactKind::ClipCandidateSet,
        )? {
            if existing.artifact == record.artifact {
                return Ok(ClipCandidateGenerationOutcome {
                    record: existing,
                    skipped_seeds: report.skipped_seeds,
                });
            }
            return Err(CoreError::new(
                ErrorCode::AlreadyExists,
                "clip candidate set already exists with different candidates",
            ));
        }
        repositories.analysis().insert_analysis_artifact(&record)?;
        Ok(ClipCandidateGenerationOutcome {
            record,
            skipped_seeds: report.skipped_seeds,
        })
    })
}

pub fn save_analysis_chunk_plan(
    uow: &mut dyn UnitOfWork,
    plan: &AnalysisChunkPlan,
    now_ms: i64,
) -> CoreResult<AnalysisChunkPlan> {
    plan.validate()?;
    within_transaction(uow, |repositories| {
        repositories
            .analysis()
            .save_analysis_chunk_plan(plan, now_ms)?;
        Ok(plan.clone())
    })
}

pub fn get_analysis_chunk_plan(
    uow: &mut dyn UnitOfWork,
    analysis_version: &str,
) -> CoreResult<Option<AnalysisChunkPlan>> {
    within_transaction(uow, |repositories| {
        repositories
            .analysis()
            .get_analysis_chunk_plan(analysis_version)
    })
}

pub fn save_chunk_checkpoint(
    uow: &mut dyn UnitOfWork,
    checkpoint: &ChunkCheckpoint,
    saved_at_ms: i64,
) -> CoreResult<ChunkCheckpoint> {
    checkpoint.validate()?;
    within_transaction(uow, |repositories| {
        repositories
            .analysis()
            .upsert_chunk_checkpoint(checkpoint, saved_at_ms)?;
        Ok(checkpoint.clone())
    })
}

pub fn resume_persisted_analysis_plan(
    uow: &mut dyn UnitOfWork,
    analysis_version: &str,
) -> CoreResult<Option<AnalysisResumeReport>> {
    within_transaction(uow, |repositories| {
        let Some(plan) = repositories
            .analysis()
            .get_analysis_chunk_plan(analysis_version)?
        else {
            return Ok(None);
        };
        let checkpoints = repositories
            .analysis()
            .list_chunk_checkpoints(analysis_version)?;
        Ok(Some(resume_analysis_plan(&plan, &checkpoints)?))
    })
}
