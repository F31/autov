use crate::transaction::within_transaction;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::UnitOfWork;
use autov_contracts::time::{compare_time, RationalTime};
use autov_contracts::timeline::{
    ResolveTimelineRequest, ResolvedPrimaryTimelineTrack, ResolvedTimelineClip,
    ResolvedTimelineGap, ResolvedTimelineTrack, ResolvedTimelineView,
};
use std::cmp::Ordering;

pub fn resolve_timeline(
    uow: &mut dyn UnitOfWork,
    request: &ResolveTimelineRequest,
) -> CoreResult<ResolvedTimelineView> {
    request.validate()?;
    within_transaction(uow, |repositories| {
        let project = repositories
            .projects()
            .get_project(&request.project_id)?
            .ok_or_else(|| {
                CoreError::not_found(format!("project {} not found", request.project_id))
            })?;
        if project.workspace_id != request.workspace_id {
            return Err(CoreError::new(
                ErrorCode::WorkspaceMismatch,
                "timeline targets a different workspace",
            ));
        }
        let revision_id = request
            .revision_id
            .clone()
            .unwrap_or_else(|| project.head_revision_id.clone());
        let revision = repositories
            .revisions()
            .get_revision(&revision_id)?
            .ok_or_else(|| CoreError::not_found(format!("revision {revision_id} not found")))?;
        if revision.project_id != project.project_id {
            return Err(CoreError::validation(
                "timeline revision belongs to a different project",
            ));
        }

        let composition = &revision.composition;
        let resolved = composition.resolve_primary_timeline()?;
        let mut placements = resolved.placements;
        placements.sort_by(|left, right| {
            compare_time(left.start, right.start)
                .unwrap_or(Ordering::Equal)
                .then_with(|| left.placement_index.cmp(&right.placement_index))
        });
        let mut gaps = Vec::new();
        if let Some(first) = placements.first() {
            let mut covered_end = first.end;
            let mut covered_scene = first.scene_id.clone();
            for placement in placements.iter().skip(1) {
                match compare_time(placement.start, covered_end)? {
                    Ordering::Greater => {
                        gaps.push(ResolvedTimelineGap {
                            after_scene: covered_scene,
                            start: covered_end,
                            end: placement.start,
                            duration: placement.start.checked_sub(covered_end)?,
                        });
                        covered_end = placement.end;
                        covered_scene = placement.scene_id.clone();
                    }
                    Ordering::Less | Ordering::Equal => {
                        if compare_time(placement.end, covered_end)? == Ordering::Greater {
                            covered_end = placement.end;
                            covered_scene = placement.scene_id.clone();
                        }
                    }
                }
            }
        }

        let mut total_duration: RationalTime = resolved.total_duration;
        let mut tracks = Vec::with_capacity(composition.tracks.len());
        for track in &composition.tracks {
            let mut clips = Vec::with_capacity(track.items.len());
            for item in &track.items {
                let end = item.start.checked_add(item.duration)?;
                if compare_time(total_duration, end)? == Ordering::Less {
                    total_duration = end;
                }
                clips.push(ResolvedTimelineClip {
                    item_id: item.id.clone(),
                    source: item.source.clone(),
                    start: item.start,
                    end,
                    duration: item.duration,
                    source_range: item.source_range,
                    speed: item.speed,
                });
            }
            tracks.push(ResolvedTimelineTrack {
                id: track.id.clone(),
                kind: track.kind,
                z_order: track.z_order,
                muted: track.muted,
                locked: track.locked,
                clips,
            });
        }

        Ok(ResolvedTimelineView {
            revision_id,
            total_duration,
            primary_scene_track: ResolvedPrimaryTimelineTrack {
                id: composition.primary_scene_track.id.clone(),
                muted: composition.primary_scene_track.muted,
                locked: composition.primary_scene_track.locked,
                placements,
                gaps,
            },
            tracks,
        })
    })
}
