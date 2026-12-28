use crate::analysis::{AnalysisTimeRange, TranscriptCue};
use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtitleFormat {
    Srt,
    Vtt,
}

pub fn parse_subtitles(input: &str, format: SubtitleFormat) -> CoreResult<Vec<TranscriptCue>> {
    let cues = match format {
        SubtitleFormat::Srt => parse_srt(input)?,
        SubtitleFormat::Vtt => parse_vtt(input)?,
    };
    validate_ordered_cues(&cues)?;
    Ok(cues)
}

fn parse_srt(input: &str) -> CoreResult<Vec<TranscriptCue>> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let blocks = normalized
        .split("\n\n")
        .filter(|block| !block.trim().is_empty());
    let mut cues = Vec::new();
    for (index, block) in blocks.enumerate() {
        let lines: Vec<&str> = block.lines().map(str::trim).collect();
        if lines.is_empty() {
            continue;
        }
        let (time_index, timing) = if lines[0].contains("-->") {
            (0, lines[0])
        } else {
            if lines.len() < 2 || !lines[1].contains("-->") {
                return Err(CoreError::validation(
                    "SRT cue block is missing its timing line",
                ));
            }
            (1, lines[1])
        };
        let (start_ms, end_ms) = parse_timing_line(timing, false)?;
        let text = lines
            .iter()
            .skip(time_index + 1)
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        if text.trim().is_empty() {
            return Err(CoreError::validation("SRT cue text must not be empty"));
        }
        cues.push(TranscriptCue {
            cue_id: format!("srt-{}", index + 1),
            range: AnalysisTimeRange { start_ms, end_ms },
            text,
        });
    }
    if cues.is_empty() {
        return Err(CoreError::validation("SRT input did not contain any cues"));
    }
    Ok(cues)
}

fn parse_vtt(input: &str) -> CoreResult<Vec<TranscriptCue>> {
    let normalized = input
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let blocks: Vec<&str> = normalized
        .split("\n\n")
        .filter(|block| !block.trim().is_empty())
        .collect();
    if blocks.is_empty() || !blocks[0].trim_start().starts_with("WEBVTT") {
        return Err(CoreError::validation(
            "VTT input must begin with a WEBVTT header",
        ));
    }
    let mut cues = Vec::new();
    for (index, block) in blocks.iter().enumerate().skip(1) {
        let lines: Vec<&str> = block.lines().map(str::trim).collect();
        if lines.is_empty()
            || lines[0].starts_with("NOTE")
            || lines[0].starts_with("STYLE")
            || lines[0].starts_with("REGION")
        {
            continue;
        }
        let Some(time_index) = lines.iter().position(|line| line.contains("-->")) else {
            return Err(CoreError::validation(
                "VTT cue block is missing its timing line",
            ));
        };
        let (start_ms, end_ms) = parse_timing_line(lines[time_index], true)?;
        let text = lines
            .iter()
            .skip(time_index + 1)
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        if text.trim().is_empty() {
            return Err(CoreError::validation("VTT cue text must not be empty"));
        }
        let cue_id = if time_index == 1 && !lines[0].is_empty() {
            lines[0].to_owned()
        } else {
            format!("vtt-{}", index)
        };
        cues.push(TranscriptCue {
            cue_id,
            range: AnalysisTimeRange { start_ms, end_ms },
            text,
        });
    }
    if cues.is_empty() {
        return Err(CoreError::validation("VTT input did not contain any cues"));
    }
    Ok(cues)
}

fn parse_timing_line(line: &str, allow_settings: bool) -> CoreResult<(u64, u64)> {
    let (left, right) = line
        .split_once("-->")
        .ok_or_else(|| CoreError::validation("subtitle timing line is missing -->"))?;
    let start = parse_timestamp(left.trim())?;
    let right = right.trim();
    let end_token = if allow_settings {
        right.split_whitespace().next().unwrap_or(right)
    } else {
        right
    };
    let end = parse_timestamp(end_token.trim())?;
    if end <= start {
        return Err(CoreError::validation(
            "subtitle cue must end after it starts",
        ));
    }
    Ok((start, end))
}

fn parse_timestamp(token: &str) -> CoreResult<u64> {
    let parts: Vec<&str> = token.trim().split(':').collect();
    let (hours, minutes, seconds_token) = match parts.as_slice() {
        [hours, minutes, seconds] => (
            hours
                .parse::<u64>()
                .map_err(|_| CoreError::validation("invalid subtitle hour"))?,
            minutes
                .parse::<u64>()
                .map_err(|_| CoreError::validation("invalid subtitle minute"))?,
            *seconds,
        ),
        [minutes, seconds] => (
            0,
            minutes
                .parse::<u64>()
                .map_err(|_| CoreError::validation("invalid subtitle minute"))?,
            *seconds,
        ),
        _ => {
            return Err(CoreError::validation(
                "subtitle timestamp must have HH:MM:SS.mmm or MM:SS.mmm form",
            ))
        }
    };
    if minutes >= 60 {
        return Err(CoreError::validation("subtitle minute must be below 60"));
    }
    let seconds_token = seconds_token.replace(',', ".");
    let (seconds, millis) = seconds_token
        .split_once('.')
        .ok_or_else(|| CoreError::validation("subtitle timestamp is missing milliseconds"))?;
    let seconds = seconds
        .parse::<u64>()
        .map_err(|_| CoreError::validation("invalid subtitle second"))?;
    if seconds >= 60
        || millis.is_empty()
        || millis.len() > 3
        || !millis.chars().all(|c| c.is_ascii_digit())
    {
        return Err(CoreError::validation(
            "subtitle seconds or milliseconds are invalid",
        ));
    }
    let millis = millis
        .parse::<u64>()
        .map_err(|_| CoreError::validation("invalid subtitle milliseconds"))?;
    Ok(hours
        .checked_mul(3_600_000)
        .and_then(|v| v.checked_add(minutes * 60_000))
        .and_then(|v| v.checked_add(seconds * 1_000))
        .and_then(|v| v.checked_add(millis))
        .ok_or_else(|| CoreError::validation("subtitle timestamp overflows"))?)
}

fn validate_ordered_cues(cues: &[TranscriptCue]) -> CoreResult<()> {
    let mut ids = BTreeSet::new();
    let mut previous_end = 0;
    for cue in cues {
        cue.validate()?;
        if !ids.insert(cue.cue_id.as_str()) {
            return Err(CoreError::validation("subtitle cue ids must be unique"));
        }
        if cue.range.start_ms < previous_end {
            return Err(CoreError::validation(
                "subtitle cues must be ordered and non-overlapping",
            ));
        }
        previous_end = cue.range.end_ms;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptCueSource {
    AuthorSubtitle,
    Asr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptInputLimitation {
    AsrUnavailable,
    AsrDisabled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptInputPlan {
    pub source: Option<TranscriptCueSource>,
    pub cues: Vec<TranscriptCue>,
    pub should_run_asr: bool,
    pub limitation: Option<TranscriptInputLimitation>,
}

pub fn plan_transcript_input(
    author_cues: Option<&[TranscriptCue]>,
    asr_available: bool,
    asr_enabled: bool,
) -> CoreResult<TranscriptInputPlan> {
    if let Some(cues) = author_cues.filter(|cues| !cues.is_empty()) {
        validate_ordered_cues(cues)?;
        return Ok(TranscriptInputPlan {
            source: Some(TranscriptCueSource::AuthorSubtitle),
            cues: cues.to_vec(),
            should_run_asr: false,
            limitation: None,
        });
    }
    if asr_available && asr_enabled {
        return Ok(TranscriptInputPlan {
            source: Some(TranscriptCueSource::Asr),
            cues: Vec::new(),
            should_run_asr: true,
            limitation: None,
        });
    }
    Ok(TranscriptInputPlan {
        source: None,
        cues: Vec::new(),
        should_run_asr: false,
        limitation: Some(if asr_available {
            TranscriptInputLimitation::AsrDisabled
        } else {
            TranscriptInputLimitation::AsrUnavailable
        }),
    })
}
