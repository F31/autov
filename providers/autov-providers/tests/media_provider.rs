//! Media provider tests. Frame-set and error tests run without external
//! tools. Real FFmpeg probe/compose tests require `AUTOV_FFMPEG` and
//! `AUTOV_FFPROBE` and explicitly report `not_run` when they are unavailable.

use autov_contracts::canonical::sha256_hex;
use autov_contracts::capability::{
    FileSource, MediaAudioInput, MediaComposeRequest, MediaProbeRequest, MediaVideoInput,
    RenderSpec,
};
use autov_contracts::composition::{
    Canvas, Color as ContractColor, Composition, DurationSpec, Layer, LayerContent, PlacementMode,
    PrimarySceneTrack, RectLayer, Scene, Transform, COMPOSITION_SCHEMA_VERSION,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{LayerId, RevisionId, SceneId, TrackId};
use autov_contracts::media_concat::MediaConcatRequest;
use autov_contracts::media_cut::{MediaCutMode, MediaCutRequest};
use autov_contracts::media_decode::MediaDecodeRequest;
use autov_contracts::media_encoder::{VideoEncoderKind, VideoEncoderSelectionReason};
use autov_contracts::media_ops::{MediaOpRequest, MediaOpResult};
use autov_contracts::media_overlay::MediaOverlayRequest;
use autov_contracts::media_subtitle::{MediaSubtitleCue, MediaSubtitleRequest};
use autov_contracts::media_time::mux_timestamp_plan;
use autov_contracts::media_transition::{MediaTransitionKind, MediaTransitionRequest};
use autov_contracts::ports::{
    CancelToken, MediaComposeProvider, MediaConcatProvider, MediaCutProvider, MediaDecodeProvider,
    MediaOpsProvider, MediaOverlayProvider, MediaProbeProvider, MediaSubtitleProvider,
    MediaTransitionProvider, Scene2DRenderer,
};
use autov_contracts::time::{sample_range, Fps, FrameRange, RationalTime, TimeInterval};
use autov_providers::scene2d::SkiaSceneRenderer;
use autov_providers::FfmpegMediaProvider;
use skia_safe::{
    surfaces, AlphaType, Color as SkiaColor, ColorSpace, ColorType, Data, EncodedImageFormat,
    Image, ImageInfo,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "autov-providers-media-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test temp directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn missing_provider() -> FfmpegMediaProvider {
    FfmpegMediaProvider::new(
        PathBuf::from("autov-test-missing-ffmpeg-executable"),
        PathBuf::from("autov-test-missing-ffprobe-executable"),
    )
}

fn write_png(path: &Path, width: i32, height: i32) {
    let mut surface = surfaces::raster_n32_premul((width, height)).expect("test surface");
    surface
        .canvas()
        .clear(SkiaColor::from_argb(255, 10, 20, 30));
    let image = surface.image_snapshot();
    let data = image
        .encode(
            None::<&mut skia_safe::gpu::DirectContext>,
            EncodedImageFormat::PNG,
            100,
        )
        .expect("encode test PNG");
    fs::write(path, data.as_bytes()).expect("write test PNG");
}

fn png_pixel(path: &Path, x: usize, y: usize) -> [u8; 4] {
    let bytes = fs::read(path).expect("read PNG frame");
    let image = Image::from_encoded(Data::new_copy(&bytes)).expect("decode PNG frame");
    let width = usize::try_from(image.width()).expect("positive PNG width");
    let height = usize::try_from(image.height()).expect("positive PNG height");
    let info = ImageInfo::new(
        (image.width(), image.height()),
        ColorType::RGBA8888,
        AlphaType::Unpremul,
        None::<ColorSpace>,
    );
    let mut pixels = vec![0_u8; width * height * 4];
    assert!(image.read_pixels(
        &info,
        &mut pixels,
        width * 4,
        (0, 0),
        skia_safe::image::CachingHint::Disallow,
    ));
    let offset = (y * width + x) * 4;
    [
        pixels[offset],
        pixels[offset + 1],
        pixels[offset + 2],
        pixels[offset + 3],
    ]
}

fn compose_request(
    frames_dir: &Path,
    output_path: &Path,
    first_frame: u64,
    frame_count: u64,
    width: u32,
    height: u32,
    codec: &str,
) -> MediaComposeRequest {
    MediaComposeRequest {
        frames_dir: frames_dir.to_string_lossy().into_owned(),
        frame_pattern: "frame_%06d.png".to_owned(),
        first_frame,
        frame_count,
        fps: Fps::new(30, 1).expect("fps"),
        width,
        height,
        output_path: output_path.to_string_lossy().into_owned(),
        video_codec: codec.to_owned(),

        mux_timing: None,

        audio_input_path: None,

        audio_gain_db: None,

        audio_mix_inputs: Vec::new(),

        audio_fade_in_samples: None,

        audio_fade_out_samples: None,

        audio_loudness_target_lufs: None,

        audio_true_peak_db: None,

        audio_lra_lu: None,
        video_inputs: Vec::new(),
    }
}

fn file_source(path: &Path) -> (FileSource, Vec<u8>) {
    let bytes = fs::read(path).expect("read source fixture");
    let source = FileSource {
        path: path.to_string_lossy().into_owned(),
        content_hash: ContentHash::new(sha256_hex(&bytes)).expect("valid hash"),
        byte_len: bytes.len() as u64,
    };
    (source, bytes)
}

#[test]
fn probe_validates_hash_length_and_presence_before_running_ffprobe() {
    let dir = TempDir::new("probe-integrity");
    let path = dir.path().join("source.bin");
    fs::write(&path, b"some source bytes").expect("write source");
    let (source, bytes) = file_source(&path);
    let provider = missing_provider();

    let request = MediaProbeRequest {
        source: source.clone(),
    };
    // A valid hash/len reaches the binary check, which is UnsupportedCapability
    // for the deliberately missing executable.
    let error = provider
        .probe(&request, &CancelToken::new())
        .expect_err("missing ffprobe executable must fail");
    assert_eq!(error.code, ErrorCode::UnsupportedCapability);

    let mut wrong_hash = source.clone();
    wrong_hash.content_hash = ContentHash::new(sha256_hex(b"other bytes")).expect("valid hash");
    let error = provider
        .probe(
            &MediaProbeRequest { source: wrong_hash },
            &CancelToken::new(),
        )
        .expect_err("hash mismatch must fail before ffprobe");
    assert_eq!(error.code, ErrorCode::BlobCorrupt);
    assert_eq!(error.stage.as_deref(), Some("media.probe"));

    let mut wrong_len = source.clone();
    wrong_len.byte_len = u64::try_from(bytes.len()).expect("length") + 1;
    let error = provider
        .probe(
            &MediaProbeRequest { source: wrong_len },
            &CancelToken::new(),
        )
        .expect_err("length mismatch must fail before ffprobe");
    assert_eq!(error.code, ErrorCode::BlobCorrupt);

    let error = provider
        .probe(
            &MediaProbeRequest {
                source: FileSource {
                    path: dir.path().join("absent.bin").to_string_lossy().into_owned(),
                    content_hash: source.content_hash.clone(),
                    byte_len: source.byte_len,
                },
            },
            &CancelToken::new(),
        )
        .expect_err("absent source must fail");
    assert_eq!(error.code, ErrorCode::MissingInput);
}

#[test]
fn probe_rejects_pre_cancelled_work_before_starting_ffprobe() {
    let dir = TempDir::new("probe-cancel");
    let path = dir.path().join("source.bin");
    fs::write(&path, b"some source bytes").expect("write source");
    let (source, _) = file_source(&path);
    let provider = missing_provider();
    let cancel = CancelToken::new();
    cancel.cancel();
    let error = provider
        .probe(&MediaProbeRequest { source }, &cancel)
        .expect_err("pre-cancelled probe must fail");
    assert_eq!(error.code, ErrorCode::Cancelled);
}

#[test]
fn compose_rejects_unapproved_codec_and_pre_cancelled_work() {
    let dir = TempDir::new("compose-precheck");
    let provider = missing_provider();
    let request = compose_request(
        dir.path(),
        &dir.path().join("out.mp4"),
        0,
        1,
        64,
        64,
        "libx264",
    );
    let error = provider
        .compose_frames(&request, &CancelToken::new())
        .expect_err("unapproved encoder must fail");
    assert_eq!(error.code, ErrorCode::UnsupportedCapability);
    assert_eq!(error.stage.as_deref(), Some("media.compose"));

    let token = CancelToken::new();
    token.cancel();
    let request = compose_request(
        dir.path(),
        &dir.path().join("out.mp4"),
        0,
        1,
        64,
        64,
        "libopenh264",
    );
    let error = provider
        .compose_frames(&request, &token)
        .expect_err("pre-cancelled compose must fail");
    assert_eq!(error.code, ErrorCode::Cancelled);
}

#[test]
fn compose_rejects_mux_timing_that_does_not_match_request_fps_before_ffmpeg() {
    let dir = TempDir::new("compose-mux-timing");
    let provider = missing_provider();
    let request = compose_request(
        dir.path(),
        &dir.path().join("out.mp4"),
        0,
        1,
        64,
        64,
        "libopenh264",
    );
    let frames = FrameRange {
        first_frame: 0,
        end_frame_exclusive: 1,
        frame_count: 1,
    };
    let samples = sample_range(
        TimeInterval::new(
            RationalTime::zero(),
            RationalTime::new(1, 1, 30).expect("time"),
        )
        .expect("interval"),
        48_000,
    )
    .expect("samples");
    let timing =
        mux_timestamp_plan(frames, samples, request.fps, 48_000, 1024, 288).expect("mux timing");
    let mut misplaced = request;
    misplaced.mux_timing = Some(timing);
    misplaced.fps = Fps::new(60, 1).expect("fps");
    let error = provider
        .compose_frames(&misplaced, &CancelToken::new())
        .expect_err("mismatched mux timing must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
    assert_eq!(error.stage.as_deref(), Some("media.compose"));
}

#[test]
fn compose_rejects_bad_patterns_and_inexact_frame_sets_before_running_ffmpeg() {
    let dir = TempDir::new("compose-frame-set");
    let frames = dir.path().join("frames");
    fs::create_dir_all(&frames).expect("create frames dir");
    write_png(&frames.join("frame_000000.png"), 8, 8);
    write_png(&frames.join("frame_000001.png"), 8, 8);
    let output = dir.path().join("out.mp4");
    let provider = missing_provider();

    let mut bad_pattern = compose_request(&frames, &output, 0, 2, 8, 8, "libopenh264");
    bad_pattern.frame_pattern = "../frame_%06d.png".to_owned();
    let error = provider
        .compose_frames(&bad_pattern, &CancelToken::new())
        .expect_err("path traversal pattern must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let missing = compose_request(&frames, &output, 0, 3, 8, 8, "libopenh264");
    let error = provider
        .compose_frames(&missing, &CancelToken::new())
        .expect_err("missing frame must fail");
    assert_eq!(error.code, ErrorCode::MissingInput);

    let wrong_dimensions = compose_request(&frames, &output, 0, 2, 16, 8, "libopenh264");
    let error = provider
        .compose_frames(&wrong_dimensions, &CancelToken::new())
        .expect_err("dimension mismatch must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    // Ensure the frame-set checks happen before the deliberately missing
    // ffmpeg executable is consulted.
    let valid = compose_request(&frames, &output, 0, 2, 8, 8, "libopenh264");
    let error = provider
        .compose_frames(&valid, &CancelToken::new())
        .expect_err("valid frame set reaches missing ffmpeg");
    assert_eq!(error.code, ErrorCode::UnsupportedCapability);

    write_png(&frames.join("frame_000002.png"), 8, 8);
    let error = provider
        .compose_frames(&valid, &CancelToken::new())
        .expect_err("extra frame must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let misnamed_frames = dir.path().join("misnamed");
    fs::create_dir_all(&misnamed_frames).expect("create misnamed frames dir");
    write_png(&misnamed_frames.join("frame_000000.png"), 8, 8);
    write_png(&misnamed_frames.join("frame_000001.png"), 8, 8);
    write_png(&misnamed_frames.join("frame_2.png"), 8, 8);
    let misnamed = compose_request(&misnamed_frames, &output, 0, 2, 8, 8, "libopenh264");
    let error = provider
        .compose_frames(&misnamed, &CancelToken::new())
        .expect_err("misnamed frame must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let not_png_frames = dir.path().join("not-png");
    fs::create_dir_all(&not_png_frames).expect("create not-png frames dir");
    fs::write(not_png_frames.join("frame_000000.png"), vec![0x42_u8; 32]).expect("write non-png");
    let not_png = compose_request(&not_png_frames, &output, 0, 1, 8, 8, "libopenh264");
    let error = provider
        .compose_frames(&not_png, &CancelToken::new())
        .expect_err("non-PNG frame must fail");
    assert_eq!(error.code, ErrorCode::UnsupportedOperation);
}

fn scene_fixture(width: u32, height: u32) -> RenderSpec {
    let scene_id = SceneId::new("s1").expect("scene id");
    let layer_id = LayerId::new("box").expect("layer id");
    let layer = Layer {
        id: layer_id,
        parent: None,
        transform: Transform {
            x: 10.0,
            y: 10.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_deg: 0.0,
        },
        opacity: 1.0,
        content: LayerContent::Rect(RectLayer {
            width: 20.0,
            height: 20.0,
            color: ContractColor::opaque(220, 30, 30),
            corner_radius: 0.0,
        }),

        clip_rect: None,

        overlay_role: None,

        overlay_target: None,
    };
    let composition = Composition {
        schema_version: COMPOSITION_SCHEMA_VERSION,
        canvas: Canvas::new(width, height, ContractColor::opaque(10, 20, 40)).expect("canvas"),
        scenes: vec![Scene {
            id: scene_id.clone(),
            duration: DurationSpec::Fixed {
                duration: RationalTime::from_seconds(1),
            },
            layers: vec![layer],
            animations: Vec::new(),
        }],
        primary_scene_track: PrimarySceneTrack {
            id: TrackId::new("primary").expect("track id"),
            muted: false,
            locked: false,
            placement: PlacementMode::Sequential {
                ordered_refs: vec![scene_id],
                constraints: Vec::new(),
            },
        },
        tracks: Vec::new(),
        components: Vec::new(),
        manual_locks: Vec::new(),
        illustration: None,

        cue_bindings: Vec::new(),
    };
    let timeline = composition
        .resolve_primary_timeline()
        .expect("fixture timeline resolves");
    RenderSpec {
        schema_version: 1,
        revision_id: RevisionId::new("rev-media-test").expect("revision id"),
        composition,
        timeline,
        fps: Fps::new(30, 1).expect("fps"),
        frame_range: FrameRange {
            first_frame: 0,
            end_frame_exclusive: 6,
            frame_count: 6,
        },
        width,
        height,
        fonts: Vec::new(),
    }
}

fn write_pcm_wav(path: &Path, sample_rate: u32, sample_count: u32) {
    let data_len = sample_count * 2;
    let mut bytes = Vec::with_capacity((data_len + 44) as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36_u32 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.resize(bytes.len() + data_len as usize, 0);
    fs::write(path, bytes).expect("write wav fixture");
}

fn first_version_line(program: &Path) -> String {
    let output = Command::new(program)
        .arg("-version")
        .output()
        .expect("run tool -version");
    assert!(output.status.success(), "{program:?} -version failed");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn run_ffprobe_frame_count(ffprobe: &Path, media: &Path) -> u64 {
    let output = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=nb_read_frames",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(media)
        .output()
        .expect("run ffprobe frame count");
    assert!(
        output.status.success(),
        "ffprobe frame count failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<u64>()
        .expect("ffprobe reported an integer frame count")
}

fn real_ffmpeg_paths() -> Option<(PathBuf, PathBuf)> {
    let ffmpeg = std::env::var_os("AUTOV_FFMPEG").filter(|value| !value.is_empty());
    let ffprobe = std::env::var_os("AUTOV_FFPROBE").filter(|value| !value.is_empty());
    match (ffmpeg, ffprobe) {
        (Some(ffmpeg), Some(ffprobe)) => Some((PathBuf::from(ffmpeg), PathBuf::from(ffprobe))),
        _ => None,
    }
}

#[test]
fn real_skia_compose_probe_ffmpeg_pipeline() {
    let Some((ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!(
            "not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping real FFmpeg probe/encode integration test"
        );
        return;
    };
    assert!(
        ffmpeg_path.is_file(),
        "AUTOV_FFMPEG points to a missing file: {ffmpeg_path:?}"
    );
    assert!(
        ffprobe_path.is_file(),
        "AUTOV_FFPROBE points to a missing file: {ffprobe_path:?}"
    );
    let ffmpeg_version = first_version_line(&ffmpeg_path);
    let ffprobe_version = first_version_line(&ffprobe_path);
    println!("ffmpeg version: {ffmpeg_version}");
    println!("ffprobe version: {ffprobe_version}");

    let dir = TempDir::new("real-pipeline");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render real frames");
    println!(
        "skia: frame_pattern={}, frames={}, {}x{}",
        rendered.frame_pattern, rendered.frame_count, rendered.width, rendered.height
    );

    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let output_path = dir.path().join("out.mp4");
    let compose = MediaComposeRequest {
        frames_dir: rendered.output_dir.clone(),
        frame_pattern: rendered.frame_pattern.clone(),
        first_frame: rendered.first_frame,
        frame_count: rendered.frame_count,
        fps: Fps::new(30, 1).expect("fps"),
        width: rendered.width,
        height: rendered.height,
        output_path: output_path.to_string_lossy().into_owned(),
        video_codec: "libopenh264".to_owned(),

        mux_timing: None,

        audio_input_path: None,

        audio_gain_db: None,

        audio_mix_inputs: Vec::new(),

        audio_fade_in_samples: None,

        audio_fade_out_samples: None,

        audio_loudness_target_lufs: None,

        audio_true_peak_db: None,

        audio_lra_lu: None,
        video_inputs: Vec::new(),
    };
    let composed = provider
        .compose_frames(&compose, &CancelToken::new())
        .expect("compose frames into mp4");
    assert_eq!(composed.output_path, compose.output_path);
    assert_eq!(composed.media_type, "video/mp4");
    assert_eq!(composed.frame_count, 6);
    assert_eq!(composed.width, 64);
    assert_eq!(composed.height, 64);
    let output_bytes = fs::read(&output_path).expect("read composed mp4");
    assert!(!output_bytes.is_empty(), "composed mp4 must not be empty");

    let (source, _) = file_source(&output_path);
    let probed = provider
        .probe(&MediaProbeRequest { source }, &CancelToken::new())
        .expect("probe composed mp4");
    assert!(probed.has_video);
    assert!(!probed.has_audio);
    assert_eq!(probed.width, Some(64));
    assert_eq!(probed.height, Some(64));
    assert_eq!(probed.frame_rate, Fps::new(30, 1).ok());
    assert_eq!(probed.avg_frame_rate, Fps::new(30, 1).ok());
    assert_eq!(probed.nominal_frame_rate, Fps::new(30, 1).ok());
    assert!(!probed.frame_rate_is_variable);
    assert!(probed.video_time_base.is_some());
    assert!(probed.audio_time_base.is_none());
    assert!(!probed.video_keyframe_pts.is_empty());
    assert!(probed
        .video_keyframe_pts
        .windows(2)
        .all(|pair| pair[0] <= pair[1]));
    assert!(!probed.video_keyframe_pts_truncated);
    assert_eq!(probed.video_pts.len(), 6);
    assert!(probed.video_pts.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(!probed.video_pts_truncated);
    assert!(probed
        .video_keyframe_pts
        .iter()
        .all(|pts| probed.video_pts.contains(pts)));
    let display_frames = probed.vfr_display_frames().expect("display frames");
    assert_eq!(display_frames.len(), 6);
    assert_eq!(
        probed
            .map_time_to_vfr_frame(RationalTime::zero())
            .expect("frame mapping"),
        0
    );
    let boundary = probed
        .stream_copy_boundary_report(
            TimeInterval::new(
                RationalTime::zero(),
                RationalTime::new(1, 1, 5).expect("time"),
            )
            .expect("interval"),
            false,
        )
        .expect("stream-copy boundary report");
    assert!(boundary.start_is_keyframe);
    assert!(boundary.exact);
    assert_ne!(boundary.mode, MediaCutMode::StreamCopyApproximate);
    assert_eq!(probed.video_codec.as_deref(), Some("h264"));
    assert!(
        (190..=210).contains(&probed.duration_ms),
        "composed duration_ms={} should be about six frames at 30 fps",
        probed.duration_ms
    );
    let independent_frame_count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(independent_frame_count, 6, "exact encoded frame count");
    println!(
        "probe: frames={independent_frame_count}, duration_ms={}, codec={:?}, fps={:?}",
        probed.duration_ms, probed.video_codec, probed.frame_rate
    );

    // Audio-only source path through the same real ffprobe.
    let wav_path = dir.path().join("tone.wav");
    write_pcm_wav(&wav_path, 8_000, 8_000);
    let (wav_source, _) = file_source(&wav_path);
    let wav_probe = provider
        .probe(
            &MediaProbeRequest { source: wav_source },
            &CancelToken::new(),
        )
        .expect("probe wav");
    assert!(wav_probe.has_audio);
    assert!(!wav_probe.has_video);
    assert_eq!(wav_probe.sample_rate, Some(8_000));
    assert!(wav_probe.audio_time_base.is_some());
    assert!(wav_probe.video_time_base.is_none());
    assert!(wav_probe.video_keyframe_pts.is_empty());
    assert_eq!(wav_probe.nominal_frame_rate, None);
    assert!(!wav_probe.frame_rate_is_variable);
    assert_eq!(wav_probe.audio_codec.as_deref(), Some("pcm_s16le"));
    assert_eq!(wav_probe.duration_ms, 1_000);
    println!(
        "audio probe: duration_ms={}, codec={:?}, sample_rate={:?}",
        wav_probe.duration_ms, wav_probe.audio_codec, wav_probe.sample_rate
    );

    // Corrupt input with a matching declared hash must produce a structured
    // unsupported/corrupt error, not a panic or a fake result.
    let corrupt_path = dir.path().join("corrupt.bin");
    fs::write(&corrupt_path, b"this is not a media file").expect("write corrupt file");
    let (corrupt_source, _) = file_source(&corrupt_path);
    let error = provider
        .probe(
            &MediaProbeRequest {
                source: corrupt_source,
            },
            &CancelToken::new(),
        )
        .expect_err("corrupt source must fail");
    assert!(
        matches!(
            error.code,
            ErrorCode::InvalidInput | ErrorCode::UnsupportedOperation
        ),
        "corrupt source code: {:?}",
        error.code
    );
    assert_eq!(error.stage.as_deref(), Some("media.probe"));
    println!("corrupt probe: code={:?}", error.code);
}

#[test]
fn real_ffmpeg_compose_muxes_audio_input_with_exact_sample_range() {
    let Some((_ffmpeg_path, _ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!(
            "not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping real FFmpeg audio mux integration test"
        );
        return;
    };
    let dir = TempDir::new("real-audio-mux");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render real frames");
    let wav_path = dir.path().join("tone.wav");
    write_pcm_wav(&wav_path, 48_000, 9_600);
    let frames = FrameRange {
        first_frame: rendered.first_frame,
        end_frame_exclusive: rendered.first_frame + rendered.frame_count,
        frame_count: rendered.frame_count,
    };
    let samples = autov_contracts::time::SampleRange {
        first_sample: 0,
        end_sample_exclusive: 9_600,
        sample_count: 9_600,
    };
    let timing = mux_timestamp_plan(frames, samples, Fps::new(30, 1).expect("fps"), 48_000, 0, 0)
        .expect("mux timing");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let output_path = dir.path().join("out-audio.mp4");
    let request = MediaComposeRequest {
        frames_dir: rendered.output_dir,
        frame_pattern: rendered.frame_pattern,
        first_frame: rendered.first_frame,
        frame_count: rendered.frame_count,
        fps: Fps::new(30, 1).expect("fps"),
        width: rendered.width,
        height: rendered.height,
        output_path: output_path.to_string_lossy().into_owned(),
        video_codec: "libopenh264".to_owned(),
        mux_timing: Some(timing),
        audio_input_path: Some(wav_path.to_string_lossy().into_owned()),

        audio_gain_db: None,

        audio_mix_inputs: Vec::new(),

        audio_fade_in_samples: None,

        audio_fade_out_samples: None,

        audio_loudness_target_lufs: None,

        audio_true_peak_db: None,

        audio_lra_lu: None,
        video_inputs: Vec::new(),
    };
    let composed = provider
        .compose_frames(&request, &CancelToken::new())
        .expect("compose frames and audio into mp4");
    assert_eq!(composed.frame_count, 6);
    let actual_timing = composed.audio_timing.expect("actual audio timing");
    assert_eq!(actual_timing.encoder_delay_samples, 1024);
    assert_eq!(actual_timing.encoder_padding_samples, 0);
    assert_eq!(actual_timing.encoded_sample_count, 9_600 + 1024);
    let (source, _) = file_source(&output_path);
    let probed = provider
        .probe(&MediaProbeRequest { source }, &CancelToken::new())
        .expect("probe audio mux output");
    assert!(probed.has_video);
    assert!(probed.has_audio);
    assert_eq!(probed.audio_codec.as_deref(), Some("aac"));
    assert_eq!(probed.sample_rate, Some(48_000));
}

fn decode_pcm_mono(ffmpeg: &Path, media: &Path) -> Vec<i16> {
    let output = Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(media)
        .args([
            "-vn",
            "-f",
            "s16le",
            "-ac",
            "1",
            "-ar",
            "48000",
            "-acodec",
            "pcm_s16le",
            "-",
        ])
        .output()
        .expect("decode pcm with ffmpeg");
    assert!(output.status.success(), "ffmpeg decode failed");
    assert!(output.stdout.len() % 2 == 0);
    output
        .stdout
        .chunks_exact(2)
        .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]))
        .collect()
}

#[test]
fn real_ffmpeg_compose_preserves_g02_pulse_sample_offset_through_aac_mux() {
    let Some((ffmpeg_path, _ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!(
            "not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping real FFmpeg pulse alignment test"
        );
        return;
    };
    let dir = TempDir::new("real-pulse-mux");
    let frames_dir = dir.path().join("frames");
    let mut spec = scene_fixture(64, 64);
    spec.frame_range = FrameRange {
        first_frame: 0,
        end_frame_exclusive: 20,
        frame_count: 20,
    };
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render 20 real frames");
    let wav_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../experiments/g02_media/fixtures/pulses-48k-2s.wav");
    assert!(
        wav_path.is_file(),
        "G02 pulse WAV fixture missing: {wav_path:?}"
    );
    let samples = autov_contracts::time::SampleRange {
        first_sample: 0,
        end_sample_exclusive: 31_600,
        sample_count: 31_600,
    };
    let timing = mux_timestamp_plan(
        FrameRange {
            first_frame: 0,
            end_frame_exclusive: 20,
            frame_count: 20,
        },
        samples,
        Fps::new(30, 1).expect("fps"),
        48_000,
        0,
        0,
    )
    .expect("mux timing");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let output_path = dir.path().join("pulse-mux.mp4");
    let request = MediaComposeRequest {
        frames_dir: rendered.output_dir,
        frame_pattern: rendered.frame_pattern,
        first_frame: 0,
        frame_count: 20,
        fps: Fps::new(30, 1).expect("fps"),
        width: rendered.width,
        height: rendered.height,
        output_path: output_path.to_string_lossy().into_owned(),
        video_codec: "libopenh264".to_owned(),
        mux_timing: Some(timing),
        audio_input_path: Some(wav_path.to_string_lossy().into_owned()),

        audio_gain_db: Some(-6),

        audio_mix_inputs: Vec::new(),

        audio_fade_in_samples: None,

        audio_fade_out_samples: None,

        audio_loudness_target_lufs: None,

        audio_true_peak_db: None,

        audio_lra_lu: None,
        video_inputs: Vec::new(),
    };
    let composed = provider
        .compose_frames(&request, &CancelToken::new())
        .expect("compose pulse audio");
    let actual_timing = composed.audio_timing.expect("actual audio timing");
    assert_eq!(actual_timing.encoder_delay_samples, 1024);
    assert_eq!(actual_timing.encoder_padding_samples, 0);
    assert_eq!(actual_timing.encoded_sample_count, 31_600 + 1024);
    let decoded = decode_pcm_mono(&ffmpeg_path, &output_path);
    let peak = decoded
        .iter()
        .map(|sample| sample.unsigned_abs())
        .max()
        .expect("decoded pulse peak");
    assert!(
        (10_000..=18_000).contains(&peak),
        "audio gain -6 dB produced unexpected peak {peak}"
    );
    let first_pulse = decoded
        .iter()
        .position(|sample| sample.unsigned_abs() > 8_000)
        .expect("decoded pulse must exist");
    assert_eq!(
        first_pulse, 24_000,
        "AAC mux must preserve pulse sample offset"
    );
}

#[test]
fn real_ffmpeg_compose_mixes_extra_audio_inputs_with_gain() {
    let Some((ffmpeg_path, _ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!(
            "not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping real FFmpeg audio mix test"
        );
        return;
    };
    let dir = TempDir::new("real-audio-mix");
    let frames_dir = dir.path().join("frames");
    let mut spec = scene_fixture(64, 64);
    spec.frame_range = FrameRange {
        first_frame: 0,
        end_frame_exclusive: 20,
        frame_count: 20,
    };
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render 20 real frames for mix");
    let wav_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../experiments/g02_media/fixtures/pulses-48k-2s.wav");
    assert!(
        wav_path.is_file(),
        "G02 pulse WAV fixture missing: {wav_path:?}"
    );
    let samples = autov_contracts::time::SampleRange {
        first_sample: 0,
        end_sample_exclusive: 31_600,
        sample_count: 31_600,
    };
    let timing = mux_timestamp_plan(
        FrameRange {
            first_frame: 0,
            end_frame_exclusive: 20,
            frame_count: 20,
        },
        samples,
        Fps::new(30, 1).expect("fps"),
        48_000,
        0,
        0,
    )
    .expect("mux timing");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let output_path = dir.path().join("mixed.mp4");
    let request = MediaComposeRequest {
        frames_dir: rendered.output_dir,
        frame_pattern: rendered.frame_pattern,
        first_frame: 0,
        frame_count: 20,
        fps: Fps::new(30, 1).expect("fps"),
        width: rendered.width,
        height: rendered.height,
        output_path: output_path.to_string_lossy().into_owned(),
        video_codec: "libopenh264".to_owned(),
        mux_timing: Some(timing),
        audio_input_path: Some(wav_path.to_string_lossy().into_owned()),
        audio_gain_db: Some(-6),
        audio_mix_inputs: vec![MediaAudioInput {
            path: wav_path.to_string_lossy().into_owned(),
            gain_db: -6,
            source_first_sample: Some(20_000),
            output_delay_samples: Some(8_000),
        }],

        audio_fade_in_samples: None,

        audio_fade_out_samples: None,

        audio_loudness_target_lufs: None,

        audio_true_peak_db: None,

        audio_lra_lu: None,
        video_inputs: Vec::new(),
    };
    let composed = provider
        .compose_frames(&request, &CancelToken::new())
        .expect("compose mixed audio");
    assert_eq!(composed.frame_count, 20);
    assert!(composed.audio_timing.is_some());
    let decoded = decode_pcm_mono(&ffmpeg_path, &output_path);
    let first_pulse = decoded
        .iter()
        .position(|sample| sample.unsigned_abs() > 8_000)
        .expect("mixed pulse must exist");
    assert_eq!(
        first_pulse, 12_000,
        "amix source offset plus output delay must place its pulse at 12000"
    );
    let peak = decoded
        .iter()
        .map(|sample| sample.unsigned_abs())
        .max()
        .expect("mixed peak");
    assert!(
        (10_000..=18_000).contains(&peak),
        "two -6 dB pulses must mix near 14000, got {peak}"
    );
}

#[test]
fn real_ffmpeg_compose_applies_sample_accurate_audio_fade_in() {
    let Some((ffmpeg_path, _ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!(
            "not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping real FFmpeg audio fade test"
        );
        return;
    };
    let dir = TempDir::new("real-audio-fade");
    let frames_dir = dir.path().join("frames");
    let mut spec = scene_fixture(64, 64);
    spec.frame_range = FrameRange {
        first_frame: 0,
        end_frame_exclusive: 20,
        frame_count: 20,
    };
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render 20 real frames for fade");
    let wav_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../experiments/g02_media/fixtures/pulses-48k-2s.wav");
    assert!(
        wav_path.is_file(),
        "G02 pulse WAV fixture missing: {wav_path:?}"
    );
    let samples = autov_contracts::time::SampleRange {
        first_sample: 0,
        end_sample_exclusive: 31_600,
        sample_count: 31_600,
    };
    let timing = mux_timestamp_plan(
        FrameRange {
            first_frame: 0,
            end_frame_exclusive: 20,
            frame_count: 20,
        },
        samples,
        Fps::new(30, 1).expect("fps"),
        48_000,
        0,
        0,
    )
    .expect("mux timing");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let output_path = dir.path().join("fade.mp4");
    let request = MediaComposeRequest {
        frames_dir: rendered.output_dir,
        frame_pattern: rendered.frame_pattern,
        first_frame: 0,
        frame_count: 20,
        fps: Fps::new(30, 1).expect("fps"),
        width: rendered.width,
        height: rendered.height,
        output_path: output_path.to_string_lossy().into_owned(),
        video_codec: "libopenh264".to_owned(),
        mux_timing: Some(timing),
        audio_input_path: Some(wav_path.to_string_lossy().into_owned()),
        audio_gain_db: None,
        audio_mix_inputs: Vec::new(),
        audio_fade_in_samples: Some(31_600),
        audio_fade_out_samples: None,

        audio_loudness_target_lufs: None,

        audio_true_peak_db: None,

        audio_lra_lu: None,
        video_inputs: Vec::new(),
    };
    let composed = provider
        .compose_frames(&request, &CancelToken::new())
        .expect("compose faded audio");
    assert!(composed.audio_timing.is_some());
    let decoded = decode_pcm_mono(&ffmpeg_path, &output_path);
    let first_pulse = decoded
        .iter()
        .position(|sample| sample.unsigned_abs() > 8_000)
        .expect("faded pulse must exist");
    assert_eq!(first_pulse, 24_000, "fade must preserve sample alignment");
    let peak = decoded
        .iter()
        .map(|sample| sample.unsigned_abs())
        .max()
        .expect("faded peak");
    assert!(
        (17_000..=25_000).contains(&peak),
        "linear fade-in at 24000/31600 should give a peak near 21266, got {peak}"
    );
}

fn measure_integrated_lufs(ffmpeg: &Path, media: &Path) -> f64 {
    let output = Command::new(ffmpeg)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(media)
        .args(["-vn", "-af", "ebur128=peak=true", "-f", "null", "-"])
        .output()
        .expect("measure integrated loudness with ffmpeg");
    assert!(output.status.success(), "ebur128 measurement failed");
    let stderr = String::from_utf8_lossy(&output.stderr);
    stderr
        .lines()
        .rev()
        .find_map(|line| {
            let index = line.find("I:")?;
            line[index + 2..]
                .split_whitespace()
                .next()?
                .parse::<f64>()
                .ok()
        })
        .expect("ebur128 summary integrated loudness")
}

#[test]
fn real_ffmpeg_compose_loudnorm_reaches_target_lufs_without_shifting_timing() {
    let Some((ffmpeg_path, _ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!(
            "not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping real FFmpeg loudnorm test"
        );
        return;
    };
    let dir = TempDir::new("real-audio-loudnorm");
    let frames_dir = dir.path().join("frames");
    let mut spec = scene_fixture(64, 64);
    spec.frame_range = FrameRange {
        first_frame: 0,
        end_frame_exclusive: 20,
        frame_count: 20,
    };
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render 20 real frames for loudnorm");
    let wav_path = dir.path().join("sine.wav");
    let generated = Command::new(&ffmpeg_path)
        .args([
            "-nostdin",
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=0.7",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(&wav_path)
        .output()
        .expect("generate sine wav with ffmpeg");
    assert!(generated.status.success(), "sine wav generation failed");
    let samples = autov_contracts::time::SampleRange {
        first_sample: 0,
        end_sample_exclusive: 31_600,
        sample_count: 31_600,
    };
    let timing = mux_timestamp_plan(
        FrameRange {
            first_frame: 0,
            end_frame_exclusive: 20,
            frame_count: 20,
        },
        samples,
        Fps::new(30, 1).expect("fps"),
        48_000,
        0,
        0,
    )
    .expect("mux timing");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let output_path = dir.path().join("loudnorm.mp4");
    let request = MediaComposeRequest {
        frames_dir: rendered.output_dir,
        frame_pattern: rendered.frame_pattern,
        first_frame: 0,
        frame_count: 20,
        fps: Fps::new(30, 1).expect("fps"),
        width: rendered.width,
        height: rendered.height,
        output_path: output_path.to_string_lossy().into_owned(),
        video_codec: "libopenh264".to_owned(),
        mux_timing: Some(timing),
        audio_input_path: Some(wav_path.to_string_lossy().into_owned()),
        audio_gain_db: None,
        audio_mix_inputs: Vec::new(),
        audio_fade_in_samples: None,
        audio_fade_out_samples: None,
        audio_loudness_target_lufs: Some(-16),

        audio_true_peak_db: Some(-1),

        audio_lra_lu: Some(7),
        video_inputs: Vec::new(),
    };
    let composed = provider
        .compose_frames(&request, &CancelToken::new())
        .expect("compose loudnorm audio");
    assert!(composed.audio_timing.is_some());
    let lufs = measure_integrated_lufs(&ffmpeg_path, &output_path);
    assert!(
        (lufs + 16.0).abs() <= 0.5,
        "loudnorm output should be near -16 LUFS, got {lufs}"
    );
}

#[test]
fn real_ffmpeg_cut_reencodes_exact_interval_and_rejects_inexact_stream_copy() {
    let Some((_ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping real FFmpeg cut test");
        return;
    };
    let dir = TempDir::new("real-cut");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render source frames for cut");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let source_output = dir.path().join("source.mp4");
    let source_request = compose_request(
        &frames_dir,
        &source_output,
        rendered.first_frame,
        rendered.frame_count,
        rendered.width,
        rendered.height,
        "libopenh264",
    );
    provider
        .compose_frames(&source_request, &CancelToken::new())
        .expect("compose cut source");
    let (source, _) = file_source(&source_output);
    let interval = TimeInterval::new(
        RationalTime::new(2, 1, 30).expect("start"),
        RationalTime::new(5, 1, 30).expect("end"),
    )
    .expect("cut interval");
    let output_path = dir.path().join("cut.mp4");
    let request = MediaCutRequest {
        source: source.clone(),
        output_path: output_path.to_string_lossy().into_owned(),
        interval,
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        mode: MediaCutMode::ReencodeExact,
        preserve_audio: false,
    };
    let result = provider
        .cut_video(&request, &CancelToken::new())
        .expect("exact reencode cut");
    assert_eq!(result.boundary.mode, MediaCutMode::ReencodeExact);
    assert_eq!(result.output_path, request.output_path);
    let frames_after_cut = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(frames_after_cut, 3, "exact reencode cut must keep 3 frames");
    let (source_after, _) = file_source(&output_path);
    let probed = provider
        .probe(
            &MediaProbeRequest {
                source: source_after,
            },
            &CancelToken::new(),
        )
        .expect("probe cut output");
    assert!(probed.has_video);
    assert_eq!(probed.width, Some(64));
    assert_eq!(probed.height, Some(64));

    let stream_copy_request = MediaCutRequest {
        mode: MediaCutMode::StreamCopyExact,
        ..request.clone()
    };
    let error = provider
        .cut_video(&stream_copy_request, &CancelToken::new())
        .expect_err("non-keyframe boundary must reject exact stream copy");
    assert_eq!(error.code, ErrorCode::UnsupportedOperation);

    let approximate_path = dir.path().join("cut-approx.mp4");
    let approximate_request = MediaCutRequest {
        mode: MediaCutMode::StreamCopyApproximate,
        output_path: approximate_path.to_string_lossy().into_owned(),
        ..request
    };
    let approximate = provider
        .cut_video(&approximate_request, &CancelToken::new())
        .expect("explicit approximate stream copy");
    assert_eq!(
        approximate.boundary.mode,
        MediaCutMode::StreamCopyApproximate
    );
    assert!(!approximate.boundary.exact);
    let (approximate_source, _) = file_source(&approximate_path);
    let approximate_probe = provider
        .probe(
            &MediaProbeRequest {
                source: approximate_source,
            },
            &CancelToken::new(),
        )
        .expect("probe approximate stream-copy output");
    assert!(approximate_probe.has_video);
}

#[test]
fn real_ffmpeg_cut_exact_stream_copy_succeeds_on_keyframe_boundaries() {
    let Some((ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping exact stream-copy test");
        return;
    };
    let dir = TempDir::new("real-cut-exact-copy");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render source frames for exact copy");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let source_output = dir.path().join("source.mp4");
    let source_request = compose_request(
        &frames_dir,
        &source_output,
        rendered.first_frame,
        rendered.frame_count,
        rendered.width,
        rendered.height,
        "libopenh264",
    );
    provider
        .compose_frames(&source_request, &CancelToken::new())
        .expect("compose exact-copy source");
    let keyed_path = dir.path().join("keyed.mp4");
    let generated = Command::new(&ffmpeg_path)
        .args(["-nostdin", "-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(&source_output)
        .args([
            "-an",
            "-c:v",
            "libopenh264",
            "-b:v",
            "2M",
            "-pix_fmt",
            "yuv420p",
            "-force_key_frames",
            "0.1",
            "-f",
            "mp4",
        ])
        .arg(&keyed_path)
        .output()
        .expect("force keyframe with ffmpeg");
    assert!(
        generated.status.success(),
        "force keyframe generation failed"
    );
    let (source, _) = file_source(&keyed_path);
    let interval = TimeInterval::new(
        RationalTime::zero(),
        RationalTime::new(1, 1, 10).expect("end"),
    )
    .expect("exact interval");
    let output_path = dir.path().join("exact-copy.mp4");
    let request = MediaCutRequest {
        source,
        output_path: output_path.to_string_lossy().into_owned(),
        interval,
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        mode: MediaCutMode::StreamCopyExact,
        preserve_audio: false,
    };
    let result = provider
        .cut_video(&request, &CancelToken::new())
        .expect("exact keyframe stream copy");
    assert_eq!(result.boundary.mode, MediaCutMode::StreamCopyExact);
    assert!(result.boundary.exact);
    let count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(count, 3, "keyframe-aligned stream copy must keep 3 frames");
}

#[test]
fn real_ffmpeg_cut_can_preserve_audio_with_exact_reencode() {
    let Some((_ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping cut audio test");
        return;
    };
    let dir = TempDir::new("real-cut-audio");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render source frames for audio cut");
    let wav_path = dir.path().join("tone.wav");
    write_pcm_wav(&wav_path, 48_000, 9_600);
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let source_output = dir.path().join("source-audio.mp4");
    let mut source_request = compose_request(
        &frames_dir,
        &source_output,
        rendered.first_frame,
        rendered.frame_count,
        rendered.width,
        rendered.height,
        "libopenh264",
    );
    let source_samples = autov_contracts::time::SampleRange {
        first_sample: 0,
        end_sample_exclusive: 9_600,
        sample_count: 9_600,
    };
    source_request.mux_timing = Some(
        mux_timestamp_plan(
            FrameRange {
                first_frame: 0,
                end_frame_exclusive: 6,
                frame_count: 6,
            },
            source_samples,
            Fps::new(30, 1).expect("fps"),
            48_000,
            0,
            0,
        )
        .expect("source mux timing"),
    );
    source_request.audio_input_path = Some(wav_path.to_string_lossy().into_owned());
    provider
        .compose_frames(&source_request, &CancelToken::new())
        .expect("compose audio source for cut");
    let (source, _) = file_source(&source_output);
    let interval = TimeInterval::new(
        RationalTime::zero(),
        RationalTime::new(1, 1, 10).expect("end"),
    )
    .expect("cut interval");
    let output_path = dir.path().join("cut-audio.mp4");
    let request = MediaCutRequest {
        source,
        output_path: output_path.to_string_lossy().into_owned(),
        interval,
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        mode: MediaCutMode::ReencodeExact,
        preserve_audio: true,
    };
    let result = provider
        .cut_video(&request, &CancelToken::new())
        .expect("cut with preserved audio");
    assert_eq!(result.boundary.mode, MediaCutMode::ReencodeExact);
    let count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(count, 3);
    let (output_source, _) = file_source(&output_path);
    let probed = provider
        .probe(
            &MediaProbeRequest {
                source: output_source,
            },
            &CancelToken::new(),
        )
        .expect("probe cut audio output");
    assert!(probed.has_video);
    assert!(probed.has_audio);
    assert_eq!(probed.audio_codec.as_deref(), Some("aac"));
    assert_eq!(probed.sample_rate, Some(48_000));
}

#[test]
fn real_ffmpeg_concat_joins_same_spec_sources() {
    let Some((_ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping real FFmpeg concat test");
        return;
    };
    let dir = TempDir::new("real-concat");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render source frames for concat");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let source_output = dir.path().join("source.mp4");
    let source_request = compose_request(
        &frames_dir,
        &source_output,
        rendered.first_frame,
        rendered.frame_count,
        rendered.width,
        rendered.height,
        "libopenh264",
    );
    provider
        .compose_frames(&source_request, &CancelToken::new())
        .expect("compose concat source");
    let (source, _) = file_source(&source_output);
    let output_path = dir.path().join("concat.mp4");
    let request = MediaConcatRequest {
        sources: vec![source.clone(), source],
        output_path: output_path.to_string_lossy().into_owned(),
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        preserve_audio: false,
    };
    let result = provider
        .concat_videos(&request, &CancelToken::new())
        .expect("concat two video segments");
    assert_eq!(result.input_count, 2);
    assert_eq!(result.output_path, request.output_path);
    let count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(
        count, 12,
        "two six-frame segments must concatenate to 12 frames"
    );
    let (output_source, _) = file_source(&output_path);
    let probed = provider
        .probe(
            &MediaProbeRequest {
                source: output_source,
            },
            &CancelToken::new(),
        )
        .expect("probe concat output");
    assert!(probed.has_video);
    assert_eq!(probed.width, Some(64));
    assert_eq!(probed.height, Some(64));
}

#[test]
fn real_ffmpeg_transition_renders_fade_overlap() {
    let Some((_ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!(
            "not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping real FFmpeg transition test"
        );
        return;
    };
    let dir = TempDir::new("real-transition");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render source frames for transition");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let source_output = dir.path().join("source.mp4");
    let source_request = compose_request(
        &frames_dir,
        &source_output,
        rendered.first_frame,
        rendered.frame_count,
        rendered.width,
        rendered.height,
        "libopenh264",
    );
    provider
        .compose_frames(&source_request, &CancelToken::new())
        .expect("compose transition source");
    let (source, _) = file_source(&source_output);
    let output_path = dir.path().join("fade.mp4");
    let request = MediaTransitionRequest {
        first: source.clone(),
        second: source,
        kind: MediaTransitionKind::Fade,
        duration: RationalTime::new(1, 1, 10).expect("transition duration"),
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        output_path: output_path.to_string_lossy().into_owned(),
        preserve_audio: false,
    };
    let result = provider
        .transition_videos(&request, &CancelToken::new())
        .expect("render fade transition");
    assert_eq!(result.kind, MediaTransitionKind::Fade);
    assert_eq!(result.duration, request.duration);
    let count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(
        count, 9,
        "two 6-frame clips with a 3-frame overlap must yield 9 frames"
    );
    let (output_source, _) = file_source(&output_path);
    let probed = provider
        .probe(
            &MediaProbeRequest {
                source: output_source,
            },
            &CancelToken::new(),
        )
        .expect("probe transition output");
    assert!(probed.has_video);
    assert_eq!(probed.width, Some(64));
    assert_eq!(probed.height, Some(64));
    for (kind, name) in [
        (MediaTransitionKind::Dissolve, "dissolve"),
        (MediaTransitionKind::WipeLeft, "wipeleft"),
        (MediaTransitionKind::SlideLeft, "slideleft"),
    ] {
        let path = dir.path().join(format!("{name}.mp4"));
        let extra_request = MediaTransitionRequest {
            kind,
            output_path: path.to_string_lossy().into_owned(),
            ..request.clone()
        };
        let extra = provider
            .transition_videos(&extra_request, &CancelToken::new())
            .unwrap_or_else(|error| panic!("{name} transition failed: {error:?}"));
        assert_eq!(extra.kind, kind);
        assert_eq!(run_ffprobe_frame_count(&ffprobe_path, &path), 9);
    }
}

#[test]
fn real_ffmpeg_concat_can_preserve_audio() {
    let Some((_ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping concat audio test");
        return;
    };
    let dir = TempDir::new("real-concat-audio");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render concat audio source frames");
    let wav_path = dir.path().join("tone.wav");
    write_pcm_wav(&wav_path, 48_000, 9_600);
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let source_output = dir.path().join("source-audio.mp4");
    let mut source_request = compose_request(
        &frames_dir,
        &source_output,
        rendered.first_frame,
        rendered.frame_count,
        rendered.width,
        rendered.height,
        "libopenh264",
    );
    let source_samples = autov_contracts::time::SampleRange {
        first_sample: 0,
        end_sample_exclusive: 9_600,
        sample_count: 9_600,
    };
    source_request.mux_timing = Some(
        mux_timestamp_plan(
            FrameRange {
                first_frame: 0,
                end_frame_exclusive: 6,
                frame_count: 6,
            },
            source_samples,
            Fps::new(30, 1).expect("fps"),
            48_000,
            0,
            0,
        )
        .expect("source mux timing"),
    );
    source_request.audio_input_path = Some(wav_path.to_string_lossy().into_owned());
    provider
        .compose_frames(&source_request, &CancelToken::new())
        .expect("compose audio source for concat");
    let (source, _) = file_source(&source_output);
    let output_path = dir.path().join("concat-audio.mp4");
    let request = MediaConcatRequest {
        sources: vec![source.clone(), source],
        output_path: output_path.to_string_lossy().into_owned(),
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        preserve_audio: true,
    };
    let result = provider
        .concat_videos(&request, &CancelToken::new())
        .expect("concat with audio");
    assert_eq!(result.input_count, 2);
    let count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(count, 12);
    let (output_source, _) = file_source(&output_path);
    let probed = provider
        .probe(
            &MediaProbeRequest {
                source: output_source,
            },
            &CancelToken::new(),
        )
        .expect("probe concat audio output");
    assert!(probed.has_video);
    assert!(probed.has_audio);
    assert_eq!(probed.audio_codec.as_deref(), Some("aac"));
    assert_eq!(probed.sample_rate, Some(48_000));
}

#[test]
fn real_ffmpeg_transition_can_preserve_audio() {
    let Some((_ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping audio transition test");
        return;
    };
    let dir = TempDir::new("real-transition-audio");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render transition audio source frames");
    let wav_path = dir.path().join("tone.wav");
    write_pcm_wav(&wav_path, 48_000, 9_600);
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let source_output = dir.path().join("source-audio.mp4");
    let mut source_request = compose_request(
        &frames_dir,
        &source_output,
        rendered.first_frame,
        rendered.frame_count,
        rendered.width,
        rendered.height,
        "libopenh264",
    );
    let source_samples = autov_contracts::time::SampleRange {
        first_sample: 0,
        end_sample_exclusive: 9_600,
        sample_count: 9_600,
    };
    source_request.mux_timing = Some(
        mux_timestamp_plan(
            FrameRange {
                first_frame: 0,
                end_frame_exclusive: 6,
                frame_count: 6,
            },
            source_samples,
            Fps::new(30, 1).expect("fps"),
            48_000,
            0,
            0,
        )
        .expect("source mux timing"),
    );
    source_request.audio_input_path = Some(wav_path.to_string_lossy().into_owned());
    provider
        .compose_frames(&source_request, &CancelToken::new())
        .expect("compose audio source for transition");
    let (source, _) = file_source(&source_output);
    let output_path = dir.path().join("fade-audio.mp4");
    let request = MediaTransitionRequest {
        first: source.clone(),
        second: source,
        kind: MediaTransitionKind::Fade,
        duration: RationalTime::new(1, 1, 10).expect("transition duration"),
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        output_path: output_path.to_string_lossy().into_owned(),
        preserve_audio: true,
    };
    let result = provider
        .transition_videos(&request, &CancelToken::new())
        .expect("render fade with audio");
    assert_eq!(result.kind, MediaTransitionKind::Fade);
    let count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(count, 9);
    let (output_source, _) = file_source(&output_path);
    let probed = provider
        .probe(
            &MediaProbeRequest {
                source: output_source,
            },
            &CancelToken::new(),
        )
        .expect("probe transition audio output");
    assert!(probed.has_video);
    assert!(probed.has_audio);
    assert_eq!(probed.audio_codec.as_deref(), Some("aac"));
    assert_eq!(probed.sample_rate, Some(48_000));
}

#[test]
fn real_ffmpeg_subtitle_burn_in_draws_text_inside_safe_margin() {
    let Some((ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping subtitle test");
        return;
    };
    let font_path = "C:/Windows/Fonts/arial.ttf";
    if !Path::new(font_path).is_file() {
        eprintln!("not_run: Arial font is unavailable for subtitle burn-in test");
        return;
    }
    let dir = TempDir::new("real-subtitle");
    let source_output = dir.path().join("black-source.mp4");
    let generated = Command::new(&ffmpeg_path)
        .args([
            "-nostdin",
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=128x64:r=30:d=0.2",
            "-an",
            "-c:v",
            "libopenh264",
            "-b:v",
            "2M",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "mp4",
        ])
        .arg(&source_output)
        .output()
        .expect("generate black subtitle source");
    assert!(generated.status.success(), "black source generation failed");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let (source, _) = file_source(&source_output);
    let output_path = dir.path().join("subtitled.mp4");
    let request = MediaSubtitleRequest {
        source,
        output_path: output_path.to_string_lossy().into_owned(),
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        font_path: font_path.to_owned(),
        font_size_px: 16,
        safe_bottom_margin_px: 4,
        cues: vec![MediaSubtitleCue {
            start_ms: 0,
            end_ms: 150,
            text: "Hi, it's: [ok]".to_owned(),
        }],
        preserve_audio: false,
    };
    let result = provider
        .render_subtitles(&request, &CancelToken::new())
        .expect("burn subtitles");
    assert_eq!(result.cue_count, 1);
    let count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(count, 6);
    let (output_source, _) = file_source(&output_path);
    let probed = provider
        .probe(
            &MediaProbeRequest {
                source: output_source,
            },
            &CancelToken::new(),
        )
        .expect("probe subtitle output");
    assert!(probed.has_video);
    assert_eq!(probed.width, Some(128));
    assert_eq!(probed.height, Some(64));
    let raw = Command::new(&ffmpeg_path)
        .args(["-v", "error", "-i"])
        .arg(&output_path)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "gray", "-"])
        .output()
        .expect("decode first subtitle frame");
    assert!(raw.status.success());
    assert_eq!(raw.stdout.len(), 128 * 64);
    let bright_pixels = raw.stdout.iter().filter(|value| **value > 200).count();
    assert!(
        bright_pixels > 0,
        "burned-in white subtitle text must produce bright pixels"
    );
}

#[test]
fn real_ffmpeg_overlay_draws_scaled_logo_inside_bounds() {
    let Some((ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping overlay test");
        return;
    };
    let dir = TempDir::new("real-overlay");
    let source_output = dir.path().join("black-source.mp4");
    let generated_source = Command::new(&ffmpeg_path)
        .args([
            "-nostdin",
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x64:r=30:d=0.2",
            "-an",
            "-c:v",
            "libopenh264",
            "-b:v",
            "2M",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "mp4",
        ])
        .arg(&source_output)
        .output()
        .expect("generate black overlay source");
    assert!(generated_source.status.success());
    let overlay_output = dir.path().join("red.png");
    let generated_overlay = Command::new(&ffmpeg_path)
        .args([
            "-nostdin",
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=8x8",
            "-frames:v",
            "1",
            "-c:v",
            "png",
        ])
        .arg(&overlay_output)
        .output()
        .expect("generate red overlay image");
    assert!(generated_overlay.status.success());
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let (source, _) = file_source(&source_output);
    let (overlay, _) = file_source(&overlay_output);
    let output_path = dir.path().join("overlaid.mp4");
    let request = MediaOverlayRequest {
        source,
        overlay,
        output_path: output_path.to_string_lossy().into_owned(),
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        overlay_width_px: 16,
        x_px: 8,
        y_px: 8,
        preserve_audio: false,
        start_ms: None,
        end_ms: None,
        opacity_percent: None,
    };
    let result = provider
        .overlay_image(&request, &CancelToken::new())
        .expect("overlay red logo");
    assert_eq!(result.overlay_width_px, 16);
    assert_eq!(result.x_px, 8);
    assert_eq!(result.y_px, 8);
    let count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(count, 6);
    let (output_source, _) = file_source(&output_path);
    let probed = provider
        .probe(
            &MediaProbeRequest {
                source: output_source,
            },
            &CancelToken::new(),
        )
        .expect("probe overlay output");
    assert!(probed.has_video);
    assert_eq!(probed.width, Some(64));
    assert_eq!(probed.height, Some(64));
    let raw = Command::new(&ffmpeg_path)
        .args(["-v", "error", "-i"])
        .arg(&output_path)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .expect("decode overlay frame");
    assert!(raw.status.success());
    assert_eq!(raw.stdout.len(), 64 * 64 * 3);
    let overlay_pixel = (10 * 64 + 10) * 3;
    assert!(raw.stdout[overlay_pixel] > 150);
    assert!(raw.stdout[overlay_pixel + 1] < 100);
    assert!(raw.stdout[overlay_pixel + 2] < 100);
    let background_pixel = (50 * 64 + 50) * 3;
    assert!(raw.stdout[background_pixel] < 40);
    let window_path = dir.path().join("windowed.mp4");
    let window_request = MediaOverlayRequest {
        output_path: window_path.to_string_lossy().into_owned(),
        start_ms: Some(0),
        end_ms: Some(50),
        ..request.clone()
    };
    provider
        .overlay_image(&window_request, &CancelToken::new())
        .expect("overlay only inside time window");
    let window_raw = Command::new(&ffmpeg_path)
        .args(["-v", "error", "-i"])
        .arg(&window_path)
        .args([
            "-vf",
            "select=eq(n\\,3)",
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .output()
        .expect("decode windowed overlay frame 3");
    assert!(window_raw.status.success());
    assert_eq!(window_raw.stdout.len(), 64 * 64 * 3);
    let expired_pixel = (10 * 64 + 10) * 3;
    assert!(
        window_raw.stdout[expired_pixel] < 40,
        "overlay must disappear after its time window"
    );
    let opacity_path = dir.path().join("half-opacity.mp4");
    let opacity_request = MediaOverlayRequest {
        output_path: opacity_path.to_string_lossy().into_owned(),
        opacity_percent: Some(50),
        ..request.clone()
    };
    provider
        .overlay_image(&opacity_request, &CancelToken::new())
        .expect("overlay at half opacity");
    let opacity_raw = Command::new(&ffmpeg_path)
        .args(["-v", "error", "-i"])
        .arg(&opacity_path)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .expect("decode half-opacity overlay frame");
    assert!(opacity_raw.status.success());
    assert_eq!(opacity_raw.stdout.len(), 64 * 64 * 3);
    let opacity_pixel = (10 * 64 + 10) * 3;
    let red = opacity_raw.stdout[opacity_pixel];
    assert!(
        (70..=190).contains(&red),
        "50 percent red overlay over black should have mid-range red, got {red}"
    );
    assert!(opacity_raw.stdout[opacity_pixel + 1] < 90);
    assert!(opacity_raw.stdout[opacity_pixel + 2] < 90);
    let invalid_audio = MediaOverlayRequest {
        output_path: dir
            .path()
            .join("invalid-audio.mp4")
            .to_string_lossy()
            .into_owned(),
        preserve_audio: true,
        ..request.clone()
    };
    let error = provider
        .overlay_image(&invalid_audio, &CancelToken::new())
        .expect_err("preserve_audio must reject a video-only source");
    assert_eq!(error.code, ErrorCode::UnsupportedOperation);
}

#[test]
fn real_ffmpeg_overlay_can_preserve_audio() {
    let Some((ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping overlay audio test");
        return;
    };
    let dir = TempDir::new("real-overlay-audio");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render overlay audio source frames");
    let wav_path = dir.path().join("tone.wav");
    write_pcm_wav(&wav_path, 48_000, 9_600);
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let source_output = dir.path().join("source-audio.mp4");
    let mut source_request = compose_request(
        &frames_dir,
        &source_output,
        rendered.first_frame,
        rendered.frame_count,
        rendered.width,
        rendered.height,
        "libopenh264",
    );
    let source_samples = autov_contracts::time::SampleRange {
        first_sample: 0,
        end_sample_exclusive: 9_600,
        sample_count: 9_600,
    };
    source_request.mux_timing = Some(
        mux_timestamp_plan(
            FrameRange {
                first_frame: 0,
                end_frame_exclusive: 6,
                frame_count: 6,
            },
            source_samples,
            Fps::new(30, 1).expect("fps"),
            48_000,
            0,
            0,
        )
        .expect("source mux timing"),
    );
    source_request.audio_input_path = Some(wav_path.to_string_lossy().into_owned());
    provider
        .compose_frames(&source_request, &CancelToken::new())
        .expect("compose audio source for overlay");
    let overlay_output = dir.path().join("red.png");
    let generated_overlay = Command::new(&ffmpeg_path)
        .args([
            "-nostdin",
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=8x8",
            "-frames:v",
            "1",
            "-c:v",
            "png",
        ])
        .arg(&overlay_output)
        .output()
        .expect("generate red overlay for audio test");
    assert!(generated_overlay.status.success());
    let (source, _) = file_source(&source_output);
    let (overlay, _) = file_source(&overlay_output);
    let output_path = dir.path().join("overlaid-audio.mp4");
    let request = MediaOverlayRequest {
        source,
        overlay,
        output_path: output_path.to_string_lossy().into_owned(),
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        overlay_width_px: 16,
        x_px: 8,
        y_px: 8,
        preserve_audio: true,
        start_ms: None,
        end_ms: None,
        opacity_percent: None,
    };
    let result = provider
        .overlay_image(&request, &CancelToken::new())
        .expect("overlay with preserved audio");
    assert_eq!(result.overlay_width_px, 16);
    let count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(count, 6);
    let (output_source, _) = file_source(&output_path);
    let probed = provider
        .probe(
            &MediaProbeRequest {
                source: output_source,
            },
            &CancelToken::new(),
        )
        .expect("probe overlay audio output");
    assert!(probed.has_video);
    assert!(probed.has_audio);
    assert_eq!(probed.audio_codec.as_deref(), Some("aac"));
    assert_eq!(probed.sample_rate, Some(48_000));
}

#[test]
fn real_ffmpeg_subtitle_burn_in_can_preserve_audio() {
    let Some((ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping subtitle audio test");
        return;
    };
    let font_path = "C:/Windows/Fonts/arial.ttf";
    if !Path::new(font_path).is_file() {
        eprintln!("not_run: Arial font is unavailable for subtitle audio test");
        return;
    }
    let dir = TempDir::new("real-subtitle-audio");
    let source_output = dir.path().join("black-audio-source.mp4");
    let generated = Command::new(&ffmpeg_path)
        .args([
            "-nostdin",
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=128x64:r=30:d=0.2",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=48000:cl=stereo",
            "-t",
            "0.2",
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c:v",
            "libopenh264",
            "-b:v",
            "2M",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-shortest",
            "-f",
            "mp4",
        ])
        .arg(&source_output)
        .output()
        .expect("generate black audio subtitle source");
    assert!(generated.status.success());
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let (source, _) = file_source(&source_output);
    let output_path = dir.path().join("subtitled-audio.mp4");
    let request = MediaSubtitleRequest {
        source,
        output_path: output_path.to_string_lossy().into_owned(),
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "libopenh264".to_owned(),
        font_path: font_path.to_owned(),
        font_size_px: 16,
        safe_bottom_margin_px: 4,
        cues: vec![MediaSubtitleCue {
            start_ms: 0,
            end_ms: 150,
            text: "Hi, it's: [ok]".to_owned(),
        }],
        preserve_audio: true,
    };
    let result = provider
        .render_subtitles(&request, &CancelToken::new())
        .expect("burn subtitles with audio");
    assert_eq!(result.cue_count, 1);
    let count = run_ffprobe_frame_count(&ffprobe_path, &output_path);
    assert_eq!(count, 6);
    let (output_source, _) = file_source(&output_path);
    let probed = provider
        .probe(
            &MediaProbeRequest {
                source: output_source,
            },
            &CancelToken::new(),
        )
        .expect("probe subtitle audio output");
    assert!(probed.has_video);
    assert!(probed.has_audio);
    assert_eq!(probed.audio_codec.as_deref(), Some("aac"));
    assert_eq!(probed.sample_rate, Some(48_000));
}

#[test]
fn real_ffmpeg_decode_frames_roundtrips_into_compose() {
    let Some((_ffmpeg_path, ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping decode test");
        return;
    };
    let dir = TempDir::new("real-decode");
    let frames_dir = dir.path().join("frames");
    let spec = scene_fixture(64, 64);
    let rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render decode source frames");
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let source_output = dir.path().join("source.mp4");
    let source_request = compose_request(
        &frames_dir,
        &source_output,
        rendered.first_frame,
        rendered.frame_count,
        rendered.width,
        rendered.height,
        "libopenh264",
    );
    provider
        .compose_frames(&source_request, &CancelToken::new())
        .expect("compose decode source");
    let (source, _) = file_source(&source_output);
    let decoded_dir = dir.path().join("decoded");
    let decode_request = MediaDecodeRequest {
        source,
        output_dir: decoded_dir.to_string_lossy().into_owned(),
        fps: Fps::new(30, 1).expect("fps"),
        width: None,
        height: None,
        start_ms: None,
        end_ms: None,
    };
    let decoded = match provider
        .execute(
            &MediaOpRequest::Decode {
                request: decode_request,
            },
            &CancelToken::new(),
        )
        .expect("decode frames via media ops")
    {
        MediaOpResult::Decode { result } => result,
        other => panic!("unexpected media op result: {other:?}"),
    };
    assert_eq!(decoded.frame_count, 6);
    assert_eq!(decoded.frame_pattern, "frame_%06d.png");
    assert_eq!(decoded.width, 64);
    assert_eq!(decoded.height, 64);
    assert!(decoded_dir.join("frame_000000.png").is_file());
    let recomposed_output = dir.path().join("recomposed.mp4");
    let recompose_request = compose_request(
        &PathBuf::from(&decoded.output_dir),
        &recomposed_output,
        0,
        u64::from(decoded.frame_count),
        decoded.width,
        decoded.height,
        "libopenh264",
    );
    let recomposed = provider
        .compose_frames(&recompose_request, &CancelToken::new())
        .expect("compose decoded png frames");
    assert_eq!(recomposed.frame_count, 6);
    assert_eq!(
        run_ffprobe_frame_count(&ffprobe_path, &recomposed_output),
        6
    );
    let (scaled_source, _) = file_source(&source_output);
    let scaled_dir = dir.path().join("decoded-32");
    let scaled = provider
        .decode_frames(
            &MediaDecodeRequest {
                source: scaled_source,
                output_dir: scaled_dir.to_string_lossy().into_owned(),
                fps: Fps::new(30, 1).expect("fps"),
                width: Some(32),
                height: None,
                start_ms: None,
                end_ms: None,
            },
            &CancelToken::new(),
        )
        .expect("decode frames scaled to width 32");
    assert_eq!(scaled.frame_count, 6);
    assert_eq!(scaled.width, 32);
    assert_eq!(scaled.height, 32);
    let (scaled_frame, _) = file_source(&scaled_dir.join("frame_000000.png"));
    let scaled_probe = provider
        .probe(
            &MediaProbeRequest {
                source: scaled_frame,
            },
            &CancelToken::new(),
        )
        .expect("probe scaled png");
    assert_eq!(scaled_probe.width, Some(32));
    assert_eq!(scaled_probe.height, Some(32));
    let (window_source, _) = file_source(&source_output);
    let window_dir = dir.path().join("decoded-window");
    let windowed = provider
        .decode_frames(
            &MediaDecodeRequest {
                source: window_source,
                output_dir: window_dir.to_string_lossy().into_owned(),
                fps: Fps::new(30, 1).expect("fps"),
                width: None,
                height: None,
                start_ms: Some(0),
                end_ms: Some(100),
            },
            &CancelToken::new(),
        )
        .expect("decode first 100ms window");
    assert_eq!(windowed.frame_count, 3);
}

#[test]
fn real_ffmpeg_encoder_probe_reports_software_and_hardware_candidates() {
    if real_ffmpeg_paths().is_none() {
        eprintln!("not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping encoder probe test");
        return;
    }
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let report = provider
        .probe_video_encoders(&CancelToken::new())
        .expect("probe video encoders");
    println!("encoder report: {report:?}");
    assert_eq!(report.software_default, "libopenh264");
    assert!(report.software_listed);
    assert!(report.software_probe_ok);
    let software = report
        .encoders
        .iter()
        .find(|entry| entry.encoder == "libopenh264")
        .expect("software encoder entry");
    assert_eq!(software.kind, VideoEncoderKind::Software);
    assert_eq!(software.encode_probe_ok, Some(true));
    for entry in report.encoders.iter().filter(|entry| entry.listed) {
        assert!(
            entry.encode_probe_ok.is_some(),
            "listed encoder {} must have an encode probe result",
            entry.encoder
        );
    }
    assert!(report
        .encoders
        .iter()
        .any(|entry| entry.kind == VideoEncoderKind::HardwareCandidate));
    let baseline = report
        .select_h264_encoder(None)
        .expect("software baseline selection");
    assert_eq!(baseline.encoder, "libopenh264");
    assert!(!baseline.fallback_used);
    assert_eq!(
        baseline.reason,
        VideoEncoderSelectionReason::SoftwareBaseline
    );
    let missing = report
        .select_h264_encoder(Some("missing-h264-encoder"))
        .expect("missing candidate falls back to software");
    assert_eq!(missing.encoder, "libopenh264");
    assert!(missing.fallback_used);
    assert_eq!(
        missing.reason,
        VideoEncoderSelectionReason::SoftwareFallback
    );
    let nvenc_probe_ok = report
        .encoders
        .iter()
        .find(|entry| entry.encoder == "h264_nvenc")
        .and_then(|entry| entry.encode_probe_ok)
        .unwrap_or(false);
    let nvenc = report
        .select_h264_encoder(Some("h264_nvenc"))
        .expect("nvenc selection");
    if nvenc_probe_ok {
        assert_eq!(nvenc.encoder, "h264_nvenc");
        assert!(!nvenc.fallback_used);
        assert_eq!(nvenc.reason, VideoEncoderSelectionReason::HardwareCandidate);
    } else {
        assert_eq!(nvenc.encoder, "libopenh264");
        assert!(nvenc.fallback_used);
        assert_eq!(nvenc.reason, VideoEncoderSelectionReason::SoftwareFallback);
    }
    let hardware_request = MediaCutRequest {
        source: FileSource {
            path: "not-used-by-validation.mp4".to_owned(),
            content_hash: ContentHash::from_bytes(b"not-used-by-validation"),
            byte_len: 23,
        },
        output_path: "target/never-created-nvenc.mp4".to_owned(),
        interval: TimeInterval::new(
            RationalTime::zero(),
            RationalTime::new(1, 1, 10).expect("end"),
        )
        .expect("interval"),
        fps: Fps::new(30, 1).expect("fps"),
        video_codec: "h264_nvenc".to_owned(),
        mode: MediaCutMode::ReencodeExact,
        preserve_audio: false,
    };
    let error = provider
        .cut_video(&hardware_request, &CancelToken::new())
        .expect_err("hardware encoder probe must not enable the production path");
    assert_eq!(error.code, ErrorCode::UnsupportedCapability);
}

#[test]
fn real_ffmpeg_compose_overlays_video_source_clip_at_exact_frames() {
    let Some((ffmpeg_path, _ffprobe_path)) = real_ffmpeg_paths() else {
        eprintln!(
            "not_run: AUTOV_FFMPEG/AUTOV_FFPROBE not set; skipping video source clip compose test"
        );
        return;
    };
    let dir = TempDir::new("compose-video-clip");
    let frames_dir = dir.path().join("frames");
    let mut spec = scene_fixture(64, 64);
    spec.frame_range = FrameRange {
        first_frame: 0,
        end_frame_exclusive: 20,
        frame_count: 20,
    };
    let _rendered = SkiaSceneRenderer::new()
        .render_frames(&spec, &frames_dir, &CancelToken::new())
        .expect("render base frames");
    let video_path = dir.path().join("red.mp4");
    let generated = Command::new(&ffmpeg_path)
        .args([
            "-nostdin",
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x64:r=30:d=2",
            "-c:v",
            "libopenh264",
            "-b:v",
            "300k",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&video_path)
        .status()
        .expect("generate red video with ffmpeg");
    assert!(generated.success(), "red video generation failed");
    let video_bytes = fs::read(&video_path).expect("read red video");
    let video_hash = ContentHash::new(sha256_hex(&video_bytes)).expect("video hash");
    let output_path = dir.path().join("composed.mp4");
    let mut request = compose_request(&frames_dir, &output_path, 0, 20, 64, 64, "libopenh264");
    request.video_inputs = vec![MediaVideoInput {
        path: video_path.to_string_lossy().into_owned(),
        content_hash: video_hash,
        start_frame: 5,
        frame_count: 10,
        source_start_frame: 0,
    }];
    let provider =
        FfmpegMediaProvider::from_env().expect("from_env with AUTOV_FFMPEG/AUTOV_FFPROBE");
    let result = provider
        .compose_frames(&request, &CancelToken::new())
        .expect("compose with video source clip");
    assert_eq!(result.frame_count, 20);
    let output_bytes = fs::read(&output_path).expect("read composed video");
    let decoded_dir = dir.path().join("decoded");
    let decoded = provider
        .decode_frames(
            &MediaDecodeRequest {
                source: FileSource {
                    path: output_path.to_string_lossy().into_owned(),
                    content_hash: ContentHash::new(sha256_hex(&output_bytes)).expect("output hash"),
                    byte_len: output_bytes.len() as u64,
                },
                output_dir: decoded_dir.to_string_lossy().into_owned(),
                fps: Fps::new(30, 1).expect("fps"),
                width: Some(64),
                height: Some(64),
                start_ms: Some(0),
                end_ms: Some(650),
            },
            &CancelToken::new(),
        )
        .expect("decode composed video");
    assert!(decoded.frame_count >= 20, "decode must cover all 20 frames");
    let before = png_pixel(&decoded_dir.join("frame_000003.png"), 50, 50);
    assert!(
        before[0] < 80,
        "frame before clip must stay scene-only: {before:?}"
    );
    let during = png_pixel(&decoded_dir.join("frame_000010.png"), 50, 50);
    assert!(
        during[0] > 200 && during[1] < 80 && during[2] < 80,
        "frame inside clip must show the red video overlay: {during:?}"
    );
    let after = png_pixel(&decoded_dir.join("frame_000018.png"), 50, 50);
    assert!(
        after[0] < 80,
        "frame after clip must return to scene-only: {after:?}"
    );
}
