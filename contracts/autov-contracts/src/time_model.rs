use crate::composition::DurationSpec;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{AnimationId, CueId, SceneId};
use crate::time::{compare_time, PlaybackSpeed, RationalTime, TimeError, TimeInterval};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimeConstraintCode {
    TimelineConstraintViolation,
    AutoDurationUnresolved,
    TransitionOverlapExceedsScene,
    LockedDurationConflict,
    UnresolvedCue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TimeConstraintIssue {
    pub code: TimeConstraintCode,
    pub pointer: String,
    pub targets: Vec<String>,
    pub message: String,
}

impl TimeConstraintIssue {
    pub fn to_core_error(&self) -> CoreError {
        CoreError::new(ErrorCode::ValidationFailed, self.message.clone())
            .with_stage("time.model")
            .with_details(serde_json::to_value(self).unwrap_or(serde_json::Value::Null))
    }
}

pub fn resolve_scene_duration(
    scene_id: &SceneId,
    spec: &DurationSpec,
    measured_content: Option<RationalTime>,
    locked_duration: Option<RationalTime>,
) -> Result<RationalTime, TimeConstraintIssue> {
    let pointer = format!("/scenes/{}/duration", scene_id.as_str());
    let targets = vec![scene_id.as_str().to_owned()];
    spec.validate().map_err(|error| {
        constraint_issue(
            TimeConstraintCode::TimelineConstraintViolation,
            &pointer,
            &targets,
            error.to_string(),
        )
    })?;
    if let Some(locked) = locked_duration {
        locked.validate().map_err(|error| {
            constraint_issue(
                TimeConstraintCode::LockedDurationConflict,
                &pointer,
                &targets,
                error.to_string(),
            )
        })?;
        if locked.ticks == 0 {
            return Err(constraint_issue(
                TimeConstraintCode::LockedDurationConflict,
                &pointer,
                &targets,
                "manual duration lock must be positive",
            ));
        }
        if let Some(measured) = measured_content {
            if compare_time(measured, locked).map_err(time_error_issue(&pointer, &targets))?
                == Ordering::Greater
            {
                return Err(constraint_issue(
                    TimeConstraintCode::LockedDurationConflict,
                    &pointer,
                    &targets,
                    "content duration exceeds the manual duration lock; refusing to truncate",
                ));
            }
        }
        return Ok(locked);
    }
    match spec {
        DurationSpec::Fixed { duration } => {
            if let Some(measured) = measured_content {
                if compare_time(measured, *duration)
                    .map_err(time_error_issue(&pointer, &targets))?
                    == Ordering::Greater
                {
                    return Err(constraint_issue(
                        TimeConstraintCode::TimelineConstraintViolation,
                        &pointer,
                        &targets,
                        "content duration exceeds the fixed scene duration; refusing to truncate",
                    ));
                }
            }
            Ok(*duration)
        }
        DurationSpec::Auto { min, max } => {
            let Some(measured) = measured_content else {
                return Err(constraint_issue(
                    TimeConstraintCode::AutoDurationUnresolved,
                    &pointer,
                    &targets,
                    "automatic duration requires a measured content duration",
                ));
            };
            let mut duration = measured;
            if let Some(min) = min {
                if compare_time(duration, *min).map_err(time_error_issue(&pointer, &targets))?
                    == Ordering::Less
                {
                    duration = *min;
                }
            }
            if let Some(max) = max {
                if compare_time(duration, *max).map_err(time_error_issue(&pointer, &targets))?
                    == Ordering::Greater
                {
                    return Err(constraint_issue(
                        TimeConstraintCode::TimelineConstraintViolation,
                        &pointer,
                        &targets,
                        "measured content exceeds the automatic duration maximum",
                    ));
                }
            }
            if duration.ticks == 0 {
                return Err(constraint_issue(
                    TimeConstraintCode::TimelineConstraintViolation,
                    &pointer,
                    &targets,
                    "automatic duration resolved to zero",
                ));
            }
            Ok(duration)
        }
    }
}

pub fn validate_transition_overlap(
    previous_scene: &SceneId,
    next_scene: &SceneId,
    previous_duration: RationalTime,
    next_duration: RationalTime,
    overlap: RationalTime,
) -> Result<(), TimeConstraintIssue> {
    let pointer = format!(
        "/primary_scene_track/transitions/{}/{}",
        previous_scene.as_str(),
        next_scene.as_str()
    );
    let targets = vec![
        previous_scene.as_str().to_owned(),
        next_scene.as_str().to_owned(),
    ];
    previous_duration
        .validate()
        .map_err(time_error_issue(&pointer, &targets))?;
    next_duration
        .validate()
        .map_err(time_error_issue(&pointer, &targets))?;
    overlap
        .validate()
        .map_err(time_error_issue(&pointer, &targets))?;
    if overlap.ticks == 0 {
        return Err(constraint_issue(
            TimeConstraintCode::TimelineConstraintViolation,
            &pointer,
            &targets,
            "transition overlap must be positive",
        ));
    }
    if compare_time(overlap, previous_duration).map_err(time_error_issue(&pointer, &targets))?
        != Ordering::Less
        || compare_time(overlap, next_duration).map_err(time_error_issue(&pointer, &targets))?
            != Ordering::Less
    {
        return Err(constraint_issue(
            TimeConstraintCode::TransitionOverlapExceedsScene,
            &pointer,
            &targets,
            "transition overlap must be shorter than both adjacent scenes",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SceneTimeMapping {
    pub global: TimeInterval,
    #[serde(default)]
    pub source: Option<TimeInterval>,
    pub speed: PlaybackSpeed,
}

impl SceneTimeMapping {
    pub fn new(
        global: TimeInterval,
        source: Option<TimeInterval>,
        speed: PlaybackSpeed,
    ) -> Result<Self, TimeConstraintIssue> {
        let duration = global.duration().map_err(|error| {
            constraint_issue(
                TimeConstraintCode::TimelineConstraintViolation,
                "/timeline/mapping",
                &[],
                error.to_string(),
            )
        })?;
        speed.validate().map_err(|error| {
            constraint_issue(
                TimeConstraintCode::TimelineConstraintViolation,
                "/timeline/mapping/speed",
                &[],
                error.to_string(),
            )
        })?;
        if let Some(source) = source {
            let expected = speed.timeline_duration(source).map_err(|error| {
                constraint_issue(
                    TimeConstraintCode::TimelineConstraintViolation,
                    "/timeline/mapping/source",
                    &[],
                    error.to_string(),
                )
            })?;
            if compare_time(expected, duration).map_err(|error| {
                constraint_issue(
                    TimeConstraintCode::TimelineConstraintViolation,
                    "/timeline/mapping",
                    &[],
                    error.to_string(),
                )
            })? != Ordering::Equal
            {
                return Err(constraint_issue(
                    TimeConstraintCode::TimelineConstraintViolation,
                    "/timeline/mapping",
                    &[],
                    "source range and speed do not match the timeline duration",
                ));
            }
        }
        Ok(Self {
            global,
            source,
            speed,
        })
    }

    pub fn local_to_global(&self, local: RationalTime) -> Result<Option<RationalTime>, TimeError> {
        let duration = self.global.duration()?;
        if compare_time(local, duration)? != Ordering::Less {
            return Ok(None);
        }
        Ok(Some(self.global.start.checked_add(local)?))
    }

    pub fn global_to_local(&self, global: RationalTime) -> Result<Option<RationalTime>, TimeError> {
        if compare_time(global, self.global.start)? == Ordering::Less
            || compare_time(global, self.global.end)? != Ordering::Less
        {
            return Ok(None);
        }
        Ok(Some(global.checked_sub(self.global.start)?))
    }

    pub fn source_to_global(
        &self,
        source: RationalTime,
    ) -> Result<Option<RationalTime>, TimeError> {
        let Some(range) = self.source else {
            return Ok(None);
        };
        if compare_time(source, range.start)? == Ordering::Less
            || compare_time(source, range.end)? != Ordering::Less
        {
            return Ok(None);
        }
        let elapsed = source.checked_sub(range.start)?;
        let timeline_elapsed = self.speed.source_elapsed_to_timeline(elapsed)?;
        Ok(Some(self.global.start.checked_add(timeline_elapsed)?))
    }

    pub fn global_to_source(
        &self,
        global: RationalTime,
    ) -> Result<Option<RationalTime>, TimeError> {
        let Some(range) = self.source else {
            return Ok(None);
        };
        let Some(local) = self.global_to_local(global)? else {
            return Ok(None);
        };
        let source_elapsed = self.speed.timeline_elapsed_to_source(local)?;
        Ok(Some(range.start.checked_add(source_elapsed)?))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CueTimeBinding {
    pub binding_id: String,
    pub scene_id: SceneId,
    pub cue_id: CueId,
    pub target_id: AnimationId,
    pub offset: RationalTime,
    #[serde(default)]
    pub locked_absolute: Option<RationalTime>,
}

impl CueTimeBinding {
    pub fn validate(&self) -> CoreResult<()> {
        if self.binding_id.trim().is_empty() {
            return Err(CoreError::validation(
                "cue binding requires a non-empty binding_id",
            ));
        }
        self.offset.validate()?;
        if let Some(locked) = self.locked_absolute {
            locked.validate()?;
        }
        Ok(())
    }
}

pub fn resolve_cue_binding(
    binding: &CueTimeBinding,
    cue_anchor: Option<RationalTime>,
) -> Result<RationalTime, TimeConstraintIssue> {
    let pointer = format!(
        "/cue_bindings/{}",
        binding.binding_id.replace('~', "~0").replace('/', "~1")
    );
    let targets = vec![
        binding.cue_id.as_str().to_owned(),
        binding.target_id.as_str().to_owned(),
    ];
    binding.validate().map_err(|error| {
        constraint_issue(
            TimeConstraintCode::TimelineConstraintViolation,
            &pointer,
            &targets,
            error.to_string(),
        )
    })?;
    if let Some(locked) = binding.locked_absolute {
        locked
            .validate()
            .map_err(time_error_issue(&pointer, &targets))?;
        return Ok(locked);
    }
    let Some(anchor) = cue_anchor else {
        return Err(constraint_issue(
            TimeConstraintCode::UnresolvedCue,
            &pointer,
            &targets,
            "cue binding references an unresolved cue",
        ));
    };
    anchor
        .checked_add(binding.offset)
        .map_err(time_error_issue(&pointer, &targets))
}

fn constraint_issue(
    code: TimeConstraintCode,
    pointer: &str,
    targets: &[String],
    message: impl Into<String>,
) -> TimeConstraintIssue {
    TimeConstraintIssue {
        code,
        pointer: pointer.to_owned(),
        targets: targets.to_vec(),
        message: message.into(),
    }
}

fn time_error_issue<'a>(
    pointer: &'a str,
    targets: &'a [String],
) -> impl Fn(TimeError) -> TimeConstraintIssue + 'a {
    move |error| {
        constraint_issue(
            TimeConstraintCode::TimelineConstraintViolation,
            pointer,
            targets,
            error.to_string(),
        )
    }
}
