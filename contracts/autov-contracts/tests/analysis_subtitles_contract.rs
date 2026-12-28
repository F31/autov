use autov_contracts::analysis::{
    generate_clip_candidates_from_seeds, AnalysisSourceRef, AnalysisTimeRange, CandidateSeed,
    CandidateSeedKind, TranscriptArtifact, ANALYSIS_SCHEMA_VERSION,
};
use autov_contracts::analysis_subtitles::{
    parse_subtitles, plan_transcript_input, SubtitleFormat, TranscriptCueSource,
    TranscriptInputLimitation,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::AssetId;

#[test]
fn author_srt_parses_multiline_cues_with_traceable_timecodes() {
    let input = "1\r\n00:00:00,000 --> 00:00:01,500\r\n第一行\r\n第二行\r\n\r\n2\r\n00:00:02,000 --> 00:00:03,000\r\n下一句\r\n";
    let cues = parse_subtitles(input, SubtitleFormat::Srt).expect("valid SRT");
    assert_eq!(cues.len(), 2);
    assert_eq!(cues[0].cue_id, "srt-1");
    assert_eq!(cues[0].range.start_ms, 0);
    assert_eq!(cues[0].range.end_ms, 1_500);
    assert_eq!(cues[0].text, "第一行\n第二行");
    assert_eq!(cues[1].cue_id, "srt-2");
    assert_eq!(cues[1].range.start_ms, 2_000);
}

#[test]
fn author_vtt_parses_notes_identifiers_and_cue_settings() {
    let input = "WEBVTT\n\nNOTE ignore this\n\nintro\n00:01.000 --> 00:02.500 align:start\nHello\n\n00:03.000 --> 00:04.000\nWorld\n";
    let cues = parse_subtitles(input, SubtitleFormat::Vtt).expect("valid VTT");
    assert_eq!(cues.len(), 2);
    assert_eq!(cues[0].cue_id, "intro");
    assert_eq!(cues[0].range.end_ms, 2_500);
    assert_eq!(cues[0].text, "Hello");
    assert_eq!(cues[1].cue_id, "vtt-3");
    assert_eq!(cues[1].range.start_ms, 3_000);
}

#[test]
fn malformed_or_unordered_subtitles_are_rejected() {
    let bad_time = "1\n00:00:02,000 --> 00:00:01,000\nnope\n";
    assert_eq!(
        parse_subtitles(bad_time, SubtitleFormat::Srt)
            .expect_err("end before start rejected")
            .code,
        ErrorCode::ValidationFailed
    );
    let overlap = "1\n00:00:00,000 --> 00:00:02,000\na\n\n2\n00:00:01,000 --> 00:00:03,000\nb\n";
    assert_eq!(
        parse_subtitles(overlap, SubtitleFormat::Srt)
            .expect_err("overlap rejected")
            .code,
        ErrorCode::ValidationFailed
    );
    let no_header = "00:01.000 --> 00:02.000\nhello\n";
    assert_eq!(
        parse_subtitles(no_header, SubtitleFormat::Vtt)
            .expect_err("missing WEBVTT rejected")
            .code,
        ErrorCode::ValidationFailed
    );
}

#[test]
fn author_subtitles_are_preferred_and_missing_transcript_is_not_fabricated() {
    let cues = parse_subtitles(
        "1\n00:00:00,000 --> 00:00:01,000\n作者字幕\n",
        SubtitleFormat::Srt,
    )
    .expect("author subtitle");
    let plan = plan_transcript_input(Some(&cues), true, true).expect("author plan");
    assert_eq!(plan.source, Some(TranscriptCueSource::AuthorSubtitle));
    assert_eq!(plan.cues, cues);
    assert!(!plan.should_run_asr);
    assert_eq!(plan.limitation, None);

    let missing = plan_transcript_input(None, false, true).expect("missing plan");
    assert_eq!(missing.source, None);
    assert!(missing.cues.is_empty());
    assert!(!missing.should_run_asr);
    assert_eq!(
        missing.limitation,
        Some(TranscriptInputLimitation::AsrUnavailable)
    );

    let disabled = plan_transcript_input(None, true, false).expect("disabled plan");
    assert_eq!(disabled.source, None);
    assert_eq!(
        disabled.limitation,
        Some(TranscriptInputLimitation::AsrDisabled)
    );
    let ready = plan_transcript_input(None, true, true).expect("asr-ready plan");
    assert_eq!(ready.source, Some(TranscriptCueSource::Asr));
    assert!(ready.should_run_asr);
    assert!(ready.cues.is_empty());
}

#[test]
fn basic_candidate_seeds_bind_transcript_cues_and_report_skips() {
    let cues = parse_subtitles(
        "1\n00:00:00,000 --> 00:00:01,000\n第一句\n\n2\n00:00:01,500 --> 00:00:02,500\n第二句\n",
        SubtitleFormat::Srt,
    )
    .expect("author subtitle");
    let transcript = TranscriptArtifact {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        analysis_version: "analysis-seeds-1".to_owned(),
        source: AnalysisSourceRef {
            asset_id: AssetId::new("asset-seeds").expect("asset id"),
            content_hash: ContentHash::from_bytes(b"source-seeds"),
        },
        language: "zh".to_owned(),
        cues,
    };
    let seeds = vec![
        CandidateSeed {
            kind: CandidateSeedKind::UserMarker,
            range: AnalysisTimeRange {
                start_ms: 0,
                end_ms: 1_000,
            },
            label: Some("opening".to_owned()),
        },
        CandidateSeed {
            kind: CandidateSeedKind::Chapter,
            range: AnalysisTimeRange {
                start_ms: 0,
                end_ms: 2_500,
            },
            label: Some("chapter 1".to_owned()),
        },
        CandidateSeed {
            kind: CandidateSeedKind::Silence,
            range: AnalysisTimeRange {
                start_ms: 1_500,
                end_ms: 2_500,
            },
            label: None,
        },
        CandidateSeed {
            kind: CandidateSeedKind::TimeWindow,
            range: AnalysisTimeRange {
                start_ms: 4_000,
                end_ms: 5_000,
            },
            label: None,
        },
        CandidateSeed {
            kind: CandidateSeedKind::TimeWindow,
            range: AnalysisTimeRange {
                start_ms: 0,
                end_ms: 1_600,
            },
            label: None,
        },
    ];
    let report = generate_clip_candidates_from_seeds(&transcript, &seeds, "seed")
        .expect("seeded candidates");
    assert_eq!(report.candidate_set.candidates.len(), 4);
    assert_eq!(report.skipped_seeds.len(), 1);
    assert_eq!(report.candidate_set.candidates[0].cue_ids, vec!["srt-1"]);
    assert_eq!(
        report.candidate_set.candidates[1].cue_ids,
        vec!["srt-1", "srt-2"]
    );
    assert_eq!(report.candidate_set.candidates[3].cue_ids, vec!["srt-1"]);
    assert_eq!(
        report.candidate_set.candidates[0].review_state,
        autov_contracts::analysis::CandidateReviewState::Pending
    );
    assert!(report.candidate_set.candidates[0].reasons[0].contains("user marker"));
    report
        .candidate_set
        .validate_against(&transcript)
        .expect("seeded candidates remain traceable");
}
