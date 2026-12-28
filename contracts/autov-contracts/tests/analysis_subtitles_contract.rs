use autov_contracts::analysis_subtitles::{parse_subtitles, SubtitleFormat};
use autov_contracts::error::ErrorCode;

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
