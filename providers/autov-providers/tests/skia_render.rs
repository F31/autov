//! Real Skia frame-output integration tests. Tests that need a font discover
//! one from `AUTOV_TEST_FONT` or common system font locations and report
//! `not_run` explicitly when none is available.

use autov_contracts::canonical::sha256_hex;
use autov_contracts::capability::{FontResource, RenderSpec};
use autov_contracts::component::ComponentInstance;
use autov_contracts::composition::{
    Animation, AnimationProperty, Canvas, Color as ContractColor, Composition, DurationSpec,
    ExplicitPlacement, ImageLayer, Keyframe, Layer, LayerContent, PlacementMode, PrimarySceneTrack,
    RectLayer, Scene, SequenceConstraint, TextLayer, Track, TrackItem, TrackItemSource, TrackKind,
    Transform, COMPOSITION_SCHEMA_VERSION,
};
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::error::{CoreResult, ErrorCode};
use autov_contracts::ids::{
    AnimationId, AssetId, ComponentInstanceId, LayerId, PackId, RevisionId, SceneId, TrackId,
    TrackItemId,
};
use autov_contracts::illustration::IllustrationKind;
use autov_contracts::ports::{CancelToken, Scene2DRenderer};
use autov_contracts::time::{Fps, FrameRange, RationalTime};
use autov_providers::scene2d::{ImageResolver, SkiaSceneRenderer, FRAME_PATTERN};
use skia_safe::{
    surfaces, AlphaType, Color as SkiaColor, ColorSpace, ColorType, Data, EncodedImageFormat,
    FontMgr, Image, ImageInfo,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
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
            "autov-providers-skia-{label}-{}-{id}-{nanos}",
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

fn scene_id(value: &str) -> SceneId {
    SceneId::new(value).expect("valid scene id")
}

fn layer_id(value: &str) -> LayerId {
    LayerId::new(value).expect("valid layer id")
}

fn transform(x: f32, y: f32) -> Transform {
    Transform {
        x,
        y,
        scale_x: 1.0,
        scale_y: 1.0,
        rotation_deg: 0.0,
    }
}

fn rect_layer(
    id: &str,
    parent: Option<&str>,
    position: Transform,
    opacity: f32,
    width: f32,
    height: f32,
    color: ContractColor,
) -> Layer {
    Layer {
        id: layer_id(id),
        parent: parent.map(layer_id),
        transform: position,
        opacity,
        content: LayerContent::Rect(RectLayer {
            width,
            height,
            color,
            corner_radius: 0.0,
        }),
        clip_rect: None,

        overlay_role: None,

        overlay_target: None,
    }
}

fn text_layer(
    id: &str,
    family: &str,
    fallbacks: &[&str],
    text: &str,
    font_size: f32,
    color: ContractColor,
    max_width: Option<f32>,
) -> Layer {
    Layer {
        id: layer_id(id),
        parent: None,
        transform: transform(0.0, 0.0),
        opacity: 1.0,
        content: LayerContent::Text(TextLayer {
            text: text.to_owned(),
            font_family: family.to_owned(),
            font_fallbacks: fallbacks
                .iter()
                .map(|family| (*family).to_owned())
                .collect(),
            font_size,
            color,
            max_width,
            line_height: None,
        }),

        clip_rect: None,

        overlay_role: None,

        overlay_target: None,
    }
}

fn fixed_scene(id: &str, seconds: i64, layers: Vec<Layer>, animations: Vec<Animation>) -> Scene {
    Scene {
        id: scene_id(id),
        duration: DurationSpec::Fixed {
            duration: RationalTime::from_seconds(seconds),
        },
        layers,
        animations,
    }
}

fn sequential_composition(canvas: Canvas, scenes: Vec<Scene>) -> Composition {
    let ordered_refs = scenes
        .iter()
        .map(|scene| scene.id.clone())
        .collect::<Vec<_>>();
    Composition {
        schema_version: COMPOSITION_SCHEMA_VERSION,
        canvas,
        scenes,
        primary_scene_track: PrimarySceneTrack {
            id: TrackId::new("primary").expect("valid track id"),
            muted: false,
            locked: false,
            placement: PlacementMode::Sequential {
                ordered_refs,
                constraints: Vec::new(),
            },
        },
        tracks: Vec::new(),
        components: Vec::new(),
        manual_locks: Vec::new(),
        illustration: None,
        cue_bindings: Vec::new(),
    }
}

fn render_spec(
    composition: Composition,
    fps: Fps,
    first_frame: u64,
    end_frame_exclusive: u64,
    fonts: Vec<FontResource>,
) -> RenderSpec {
    let width = composition.canvas.width;
    let height = composition.canvas.height;
    let timeline = composition
        .resolve_primary_timeline()
        .expect("test composition resolves");
    RenderSpec {
        schema_version: 1,
        revision_id: RevisionId::new("rev-test").expect("valid revision id"),
        composition,
        timeline,
        fps,
        frame_range: FrameRange {
            first_frame,
            end_frame_exclusive,
            frame_count: end_frame_exclusive - first_frame,
        },
        width,
        height,
        fonts,
    }
}

struct RgbaImage {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl RgbaImage {
    fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        assert!(x < self.width && y < self.height, "sample inside image");
        let offset = (y * self.width + x) * 4;
        [
            self.pixels[offset],
            self.pixels[offset + 1],
            self.pixels[offset + 2],
            self.pixels[offset + 3],
        ]
    }

    fn non_black_in_rows(&self, first_row: usize) -> usize {
        (first_row.min(self.height)..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let pixel = self.pixel(*x, *y);
                pixel[0] != 0 || pixel[1] != 0 || pixel[2] != 0
            })
            .count()
    }
}

fn decode_png(bytes: &[u8]) -> RgbaImage {
    let image = Image::from_encoded(Data::new_copy(bytes)).expect("test PNG decodes");
    let width = usize::try_from(image.width()).expect("positive image width");
    let height = usize::try_from(image.height()).expect("positive image height");
    let info = ImageInfo::new(
        (image.width(), image.height()),
        ColorType::RGBA8888,
        AlphaType::Unpremul,
        None::<ColorSpace>,
    );
    let mut pixels = vec![0_u8; width * height * 4];
    let read = image.read_pixels(
        &info,
        &mut pixels,
        width * 4,
        (0, 0),
        skia_safe::image::CachingHint::Disallow,
    );
    assert!(read, "read decoded PNG pixels");
    RgbaImage {
        width,
        height,
        pixels,
    }
}

fn frame_path(dir: &Path, index: u64) -> PathBuf {
    dir.join(format!("frame_{index:06}.png"))
}

#[test]
fn isometric_2p5d_plate_renders_through_main_2d_renderer() {
    let plate = rect_layer(
        "plate",
        None,
        Transform {
            x: 24.0,
            y: 40.0,
            scale_x: 1.0,
            scale_y: 0.577_350_26,
            rotation_deg: 45.0,
        },
        1.0,
        80.0,
        40.0,
        red(),
    );
    let scene = fixed_scene("s1", 1, vec![plate], Vec::new());
    let mut composition =
        sequential_composition(Canvas::new(128, 128, black()).expect("canvas"), vec![scene]);
    composition.illustration = Some(IllustrationKind::Isometric2p5d);
    let spec = render_spec(composition, Fps::new(1, 1).expect("fps"), 0, 1, Vec::new());
    assert_eq!(
        spec.composition.illustration,
        Some(IllustrationKind::Isometric2p5d)
    );
    let dir = TempDir::new("isometric-2p5d");
    SkiaSceneRenderer::new()
        .render_frames(&spec, dir.path(), &CancelToken::new())
        .expect("2.5D isometric plate renders");
    let frame = decode_png(&fs::read(frame_path(dir.path(), 0)).expect("read frame 0"));
    // Rotated/scaled plate center: an unrotated 80x40 plate at (24,40) would
    // also cover this point, so sample geometry below distinguishes the
    // isometric transform from a plain rectangle.
    assert_eq!(frame.pixel(44, 76), [255, 0, 0, 255]);
    assert_eq!(frame.pixel(22, 65), [255, 0, 0, 255]);
    assert_eq!(frame.pixel(90, 50), [0, 0, 0, 255]);
    assert_eq!(frame.pixel(5, 5), [0, 0, 0, 255]);
}

#[test]
fn overlapping_scene_transitions_cross_fade_by_resolved_time() {
    let first = fixed_scene(
        "transition-a",
        1,
        vec![rect_layer(
            "a-rect",
            None,
            transform(0.0, 0.0),
            1.0,
            64.0,
            64.0,
            red(),
        )],
        Vec::new(),
    );
    let second = fixed_scene(
        "transition-b",
        1,
        vec![rect_layer(
            "b-rect",
            None,
            transform(0.0, 0.0),
            1.0,
            64.0,
            64.0,
            ContractColor::opaque(0, 0, 255),
        )],
        Vec::new(),
    );
    let mut composition = sequential_composition(
        Canvas::new(64, 64, black()).expect("canvas"),
        vec![first, second],
    );
    composition.primary_scene_track.placement = PlacementMode::Sequential {
        ordered_refs: vec![scene_id("transition-a"), scene_id("transition-b")],
        constraints: vec![SequenceConstraint::Transition {
            after_scene: scene_id("transition-a"),
            duration: RationalTime::new(1, 1, 2).expect("half second overlap"),
        }],
    };
    let spec = render_spec(composition, Fps::new(4, 1).expect("fps"), 0, 6, Vec::new());
    let dir = TempDir::new("transition-crossfade");
    SkiaSceneRenderer::new()
        .render_frames(&spec, dir.path(), &CancelToken::new())
        .expect("render transition frames");
    let before =
        decode_png(&fs::read(frame_path(dir.path(), 1)).expect("read pre-transition frame"));
    assert_eq!(before.pixel(32, 32), [255, 0, 0, 255]);
    let start =
        decode_png(&fs::read(frame_path(dir.path(), 2)).expect("read transition start frame"));
    assert_eq!(start.pixel(32, 32), [255, 0, 0, 255]);
    let middle =
        decode_png(&fs::read(frame_path(dir.path(), 3)).expect("read transition middle frame"));
    let pixel = middle.pixel(32, 32);
    assert!(
        (100..=155).contains(&pixel[0]) && (100..=155).contains(&pixel[2]),
        "transition middle must blend both scenes: {pixel:?}"
    );
    assert_eq!(pixel[1], 0);
    assert_eq!(pixel[3], 255);
    let after =
        decode_png(&fs::read(frame_path(dir.path(), 4)).expect("read post-transition frame"));
    assert_eq!(after.pixel(32, 32), [0, 0, 255, 255]);
}

fn font_resource(family: &str, path: &Path) -> FontResource {
    let bytes = fs::read(path).expect("read test font");
    FontResource {
        family: family.to_owned(),
        path: path.to_string_lossy().into_owned(),
        sha256: ContentHash::new(sha256_hex(&bytes)).expect("valid font hash"),
    }
}

fn candidate_font_paths() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(value) = std::env::var_os("AUTOV_TEST_FONT") {
        candidates.push(PathBuf::from(value));
    }
    if let Some(value) = std::env::var_os("AUTOV_TEST_CJK_FONT") {
        candidates.push(PathBuf::from(value));
    }
    if let Some(windows_dir) = std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot"))
    {
        let fonts_dir = PathBuf::from(windows_dir).join("Fonts");
        for name in [
            "segoeui.ttf",
            "arial.ttf",
            "NotoSansSC-VF.ttf",
            "msyh.ttc",
            "simhei.ttf",
        ] {
            candidates.push(fonts_dir.join(name));
        }
    }
    for path in [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
    ] {
        candidates.push(PathBuf::from(path));
    }
    let mut unique = Vec::new();
    for candidate in candidates {
        if candidate.is_file() && !unique.contains(&candidate) {
            unique.push(candidate);
        }
    }
    unique
}

fn font_covers(path: &Path, character: char) -> bool {
    let bytes = fs::read(path).expect("read candidate font");
    FontMgr::new()
        .new_from_bytes(&bytes, None)
        .map(|typeface| typeface.unichar_to_glyph(character as i32) != 0)
        .unwrap_or(false)
}

fn find_font(required: char, forbidden: Option<char>) -> Option<PathBuf> {
    candidate_font_paths().into_iter().find(|path| {
        font_covers(path, required)
            && forbidden.is_none_or(|character| !font_covers(path, character))
    })
}

fn black() -> ContractColor {
    ContractColor::opaque(0, 0, 0)
}

fn white() -> ContractColor {
    ContractColor::opaque(255, 255, 255)
}

fn red() -> ContractColor {
    ContractColor::opaque(255, 0, 0)
}

fn green_png() -> Vec<u8> {
    let mut surface = surfaces::raster_n32_premul((4, 4)).expect("test surface");
    surface.canvas().clear(SkiaColor::from_argb(255, 0, 255, 0));
    let image = surface.image_snapshot();
    let data = image
        .encode(
            None::<&mut skia_safe::gpu::DirectContext>,
            EncodedImageFormat::PNG,
            100,
        )
        .expect("encode test PNG");
    data.as_bytes().to_vec()
}

#[test]
fn renders_exact_frame_range_with_linear_keyframes() {
    let animation = Animation {
        id: AnimationId::new("move-x").expect("valid animation id"),
        target_id: layer_id("mover"),
        property: AnimationProperty::X,
        keyframes: vec![
            Keyframe {
                time: RationalTime::zero(),
                value: 0.0,
            },
            Keyframe {
                time: RationalTime::from_seconds(1),
                value: 20.0,
            },
        ],
    };
    let scene = fixed_scene(
        "s1",
        2,
        vec![rect_layer(
            "mover",
            None,
            transform(0.0, 0.0),
            1.0,
            10.0,
            10.0,
            red(),
        )],
        vec![animation],
    );
    let composition =
        sequential_composition(Canvas::new(64, 40, black()).expect("canvas"), vec![scene]);
    let spec = render_spec(composition, Fps::new(10, 1).expect("fps"), 5, 9, Vec::new());
    let dir = TempDir::new("keyframes");
    let output = SkiaSceneRenderer::new()
        .render_frames(&spec, dir.path(), &CancelToken::new())
        .expect("render succeeds");

    assert_eq!(output.frame_pattern, FRAME_PATTERN);
    assert_eq!(output.first_frame, 5);
    assert_eq!(output.frame_count, 4);
    assert_eq!(output.width, 64);
    assert_eq!(output.height, 40);
    assert_eq!(output.output_dir, dir.path().to_string_lossy());
    for index in 5..=8 {
        assert!(
            frame_path(dir.path(), index).is_file(),
            "frame {index} exists"
        );
    }
    assert!(!frame_path(dir.path(), 4).exists());
    assert!(!frame_path(dir.path(), 9).exists());

    // Frame 5 is at t=0.5s: x = 0 + 20 * 0.5 = 10, so the rect spans [10, 20).
    let frame5 = decode_png(&fs::read(frame_path(dir.path(), 5)).expect("read frame 5"));
    assert_eq!(frame5.pixel(15, 5), [255, 0, 0, 255]);
    assert_eq!(frame5.pixel(5, 5), [0, 0, 0, 255]);
    // Frame 8 is at t=0.8s: x = 16, so the rect spans [16, 26).
    let frame8 = decode_png(&fs::read(frame_path(dir.path(), 8)).expect("read frame 8"));
    assert_eq!(frame8.pixel(20, 5), [255, 0, 0, 255]);
    assert_eq!(frame8.pixel(15, 5), [0, 0, 0, 255]);

    let second_dir = TempDir::new("keyframes-repeat");
    SkiaSceneRenderer::new()
        .render_frames(&spec, second_dir.path(), &CancelToken::new())
        .expect("second render succeeds");
    assert_eq!(
        fs::read(frame_path(dir.path(), 5)).expect("first bytes"),
        fs::read(frame_path(second_dir.path(), 5)).expect("second bytes"),
        "repeated render is byte-identical"
    );
}

#[test]
fn renders_free_placement_gap_background_and_parent_opacity() {
    let parent = rect_layer("parent", None, transform(10.0, 0.0), 0.5, 0.0, 0.0, black());
    let child = rect_layer(
        "child",
        Some("parent"),
        transform(5.0, 0.0),
        1.0,
        10.0,
        10.0,
        red(),
    );
    let scene = fixed_scene("s1", 1, vec![parent, child], Vec::new());
    let composition = Composition {
        schema_version: COMPOSITION_SCHEMA_VERSION,
        canvas: Canvas::new(64, 40, black()).expect("canvas"),
        scenes: vec![scene],
        primary_scene_track: PrimarySceneTrack {
            id: TrackId::new("primary").expect("valid track id"),
            muted: false,
            locked: false,
            placement: PlacementMode::Free {
                explicit_placements: vec![ExplicitPlacement {
                    track_item_id: TrackItemId::new("item-1").expect("valid track item id"),
                    scene_id: scene_id("s1"),
                    start: RationalTime::from_seconds(1),
                    duration: RationalTime::from_seconds(1),
                }],
            },
        },
        tracks: Vec::new(),
        components: Vec::new(),
        manual_locks: Vec::new(),
        illustration: None,

        cue_bindings: Vec::new(),
    };
    let spec = render_spec(
        composition,
        Fps::new(10, 1).expect("fps"),
        0,
        20,
        Vec::new(),
    );
    let dir = TempDir::new("free-placement");
    SkiaSceneRenderer::new()
        .render_frames(&spec, dir.path(), &CancelToken::new())
        .expect("render succeeds");

    // t=0.5s is inside the gap before the placement: background only.
    let gap_frame = decode_png(&fs::read(frame_path(dir.path(), 5)).expect("read gap frame"));
    assert_eq!(gap_frame.pixel(20, 5), [0, 0, 0, 255]);

    // t=1.5s: child rect spans [15, 25) with 0.5 * 1.0 opacity over black.
    let active_frame =
        decode_png(&fs::read(frame_path(dir.path(), 15)).expect("read active frame"));
    let covered = active_frame.pixel(20, 5);
    assert!(
        (120..=135).contains(&covered[0]),
        "half-opacity red channel: {}",
        covered[0]
    );
    assert_eq!(covered[1], 0);
    assert_eq!(covered[2], 0);
    assert_eq!(covered[3], 255);
    assert_eq!(active_frame.pixel(12, 5), [0, 0, 0, 255]);
}

#[test]
fn renders_text_multiline_wrapping_and_missing_glyphs() {
    let Some(font_path) = find_font('A', None) else {
        eprintln!("not_run: no usable test font found (set AUTOV_TEST_FONT)");
        return;
    };
    let resource = font_resource("test-primary", &font_path);
    let long_text = "alpha beta gamma delta epsilon zeta eta theta";

    let unwrapped_scene = fixed_scene(
        "s1",
        1,
        vec![text_layer(
            "text",
            "test-primary",
            &[],
            long_text,
            20.0,
            white(),
            None,
        )],
        Vec::new(),
    );
    let unwrapped_spec = render_spec(
        sequential_composition(
            Canvas::new(200, 120, black()).expect("canvas"),
            vec![unwrapped_scene],
        ),
        Fps::new(1, 1).expect("fps"),
        0,
        1,
        vec![resource.clone()],
    );
    let unwrapped_dir = TempDir::new("text-unwrapped");
    SkiaSceneRenderer::new()
        .render_frames(&unwrapped_spec, unwrapped_dir.path(), &CancelToken::new())
        .expect("text render succeeds");
    let unwrapped =
        decode_png(&fs::read(frame_path(unwrapped_dir.path(), 0)).expect("read text frame"));
    assert!(
        unwrapped.non_black_in_rows(0) > 0,
        "text must produce glyph pixels"
    );
    assert_eq!(
        unwrapped.non_black_in_rows(35),
        0,
        "unwrapped text stays on one line"
    );

    let wrapped_scene = fixed_scene(
        "s1",
        1,
        vec![text_layer(
            "text",
            "test-primary",
            &[],
            long_text,
            20.0,
            white(),
            Some(80.0),
        )],
        Vec::new(),
    );
    let wrapped_spec = render_spec(
        sequential_composition(
            Canvas::new(200, 120, black()).expect("canvas"),
            vec![wrapped_scene],
        ),
        Fps::new(1, 1).expect("fps"),
        0,
        1,
        vec![resource.clone()],
    );
    let wrapped_dir = TempDir::new("text-wrapped");
    SkiaSceneRenderer::new()
        .render_frames(&wrapped_spec, wrapped_dir.path(), &CancelToken::new())
        .expect("wrapped text render succeeds");
    let wrapped =
        decode_png(&fs::read(frame_path(wrapped_dir.path(), 0)).expect("read wrapped frame"));
    assert!(
        wrapped.non_black_in_rows(35) > 0,
        "wrapped text continues onto later lines"
    );

    // Missing-glyph detection: choose a primary font that lacks a character.
    for missing_character in ['中', 'あ', '\u{10FFFD}'] {
        let Some(primary) = find_font('A', Some(missing_character)) else {
            continue;
        };
        let primary_resource = font_resource("primary", &primary);
        let missing_scene = fixed_scene(
            "s1",
            1,
            vec![text_layer(
                "text",
                "primary",
                &[],
                &format!("A{missing_character}"),
                20.0,
                white(),
                None,
            )],
            Vec::new(),
        );
        let missing_spec = render_spec(
            sequential_composition(
                Canvas::new(120, 60, black()).expect("canvas"),
                vec![missing_scene],
            ),
            Fps::new(1, 1).expect("fps"),
            0,
            1,
            vec![primary_resource],
        );
        let missing_dir = TempDir::new("text-missing-glyph");
        let error = SkiaSceneRenderer::new()
            .render_frames(&missing_spec, missing_dir.path(), &CancelToken::new())
            .expect_err("missing glyph must fail instead of drawing a replacement");
        assert_eq!(error.code, ErrorCode::MissingInput);
        assert_eq!(error.stage.as_deref(), Some("scene2d.text"));
        assert!(
            fs::read_dir(missing_dir.path())
                .expect("list output dir")
                .next()
                .is_none(),
            "no frames are written when glyph validation fails"
        );

        // Fallback resolution: a fallback family that covers the missing glyph.
        if let Some(cjk_path) = find_font(missing_character, None) {
            let cjk_resource = font_resource("fallback", &cjk_path);
            let fallback_scene = fixed_scene(
                "s1",
                1,
                vec![text_layer(
                    "text",
                    "primary",
                    &["fallback"],
                    &missing_character.to_string(),
                    32.0,
                    white(),
                    None,
                )],
                Vec::new(),
            );
            let fallback_spec = render_spec(
                sequential_composition(
                    Canvas::new(80, 60, black()).expect("canvas"),
                    vec![fallback_scene],
                ),
                Fps::new(1, 1).expect("fps"),
                0,
                1,
                vec![font_resource("primary", &primary), cjk_resource],
            );
            let fallback_dir = TempDir::new("text-fallback");
            SkiaSceneRenderer::new()
                .render_frames(&fallback_spec, fallback_dir.path(), &CancelToken::new())
                .expect("fallback glyph render succeeds");
            let fallback_frame =
                decode_png(&fs::read(frame_path(fallback_dir.path(), 0)).expect("read fallback"));
            assert!(
                fallback_frame.non_black_in_rows(0) > 0,
                "fallback font draws the glyph"
            );
        } else {
            eprintln!("not_run: no fallback font covering {missing_character:?} found");
        }
        break;
    }
}

#[test]
fn rejects_font_hash_mismatch_and_unregistered_families() {
    let dir = TempDir::new("font-errors");
    let bogus_font = dir.path().join("bogus.ttf");
    fs::write(&bogus_font, b"not a real font file").expect("write bogus font");

    let bad_resource = FontResource {
        family: "bogus".to_owned(),
        path: bogus_font.to_string_lossy().into_owned(),
        sha256: ContentHash::new(sha256_hex(b"some other bytes")).expect("valid hash"),
    };
    let bad_scene = fixed_scene(
        "s1",
        1,
        vec![text_layer("text", "bogus", &[], "A", 20.0, white(), None)],
        Vec::new(),
    );
    let bad_spec = render_spec(
        sequential_composition(
            Canvas::new(64, 64, black()).expect("canvas"),
            vec![bad_scene],
        ),
        Fps::new(1, 1).expect("fps"),
        0,
        1,
        vec![bad_resource],
    );
    let error = SkiaSceneRenderer::new()
        .render_frames(&bad_spec, &dir.path().join("out-bad"), &CancelToken::new())
        .expect_err("font hash mismatch must fail");
    assert_eq!(error.code, ErrorCode::BlobCorrupt);
    assert_eq!(error.stage.as_deref(), Some("scene2d.fonts"));

    let missing_scene = fixed_scene(
        "s1",
        1,
        vec![text_layer("text", "absent", &[], "A", 20.0, white(), None)],
        Vec::new(),
    );
    let missing_spec = render_spec(
        sequential_composition(
            Canvas::new(64, 64, black()).expect("canvas"),
            vec![missing_scene],
        ),
        Fps::new(1, 1).expect("fps"),
        0,
        1,
        Vec::new(),
    );
    let error = SkiaSceneRenderer::new()
        .render_frames(
            &missing_spec,
            &dir.path().join("out-missing"),
            &CancelToken::new(),
        )
        .expect_err("unregistered font family must fail");
    assert_eq!(error.code, ErrorCode::MissingInput);
}

struct FileResolver {
    path: PathBuf,
}

impl ImageResolver for FileResolver {
    fn resolve_image(&self, asset: &AssetRef) -> CoreResult<PathBuf> {
        assert_eq!(asset.asset_id.as_str(), "asset-green");
        Ok(self.path.clone())
    }
}

fn image_composition(asset: AssetRef) -> Composition {
    let layer = Layer {
        id: layer_id("image"),
        parent: None,
        transform: transform(5.0, 5.0),
        opacity: 1.0,
        content: LayerContent::Image(ImageLayer {
            asset,
            width: 10.0,
            height: 10.0,
        }),

        clip_rect: None,

        overlay_role: None,

        overlay_target: None,
    };
    let scene = fixed_scene("s1", 1, vec![layer], Vec::new());
    sequential_composition(Canvas::new(32, 32, black()).expect("canvas"), vec![scene])
}

#[test]
fn image_layers_require_a_resolver_and_verify_their_hash() {
    let dir = TempDir::new("image-layer");
    let png = green_png();
    let image_path = dir.path().join("green.png");
    fs::write(&image_path, &png).expect("write test image");
    let asset = AssetRef {
        asset_id: AssetId::new("asset-green").expect("valid asset id"),
        content_hash: ContentHash::new(sha256_hex(&png)).expect("valid image hash"),
    };
    let spec = render_spec(
        image_composition(asset.clone()),
        Fps::new(1, 1).expect("fps"),
        0,
        1,
        Vec::new(),
    );

    let no_resolver_dir = dir.path().join("no-resolver");
    let error = SkiaSceneRenderer::new()
        .render_frames(&spec, &no_resolver_dir, &CancelToken::new())
        .expect_err("image layer without resolver must fail");
    assert_eq!(error.code, ErrorCode::MissingInput);
    assert_eq!(error.stage.as_deref(), Some("scene2d.image"));
    assert!(
        !no_resolver_dir.exists()
            || fs::read_dir(&no_resolver_dir)
                .expect("list")
                .next()
                .is_none()
    );

    let resolver: Arc<dyn ImageResolver> = Arc::new(FileResolver {
        path: image_path.clone(),
    });
    let renderer = SkiaSceneRenderer::new().with_image_resolver(resolver);
    let rendered_dir = dir.path().join("rendered");
    renderer
        .render_frames(&spec, &rendered_dir, &CancelToken::new())
        .expect("image layer renders");
    let frame = decode_png(&fs::read(frame_path(&rendered_dir, 0)).expect("read image frame"));
    let pixel = frame.pixel(10, 10);
    assert!(pixel[1] > 240, "green image channel: {}", pixel[1]);
    assert!(pixel[0] < 15);
    assert!(pixel[2] < 15);

    let wrong_asset = AssetRef {
        asset_id: asset.asset_id,
        content_hash: ContentHash::new(sha256_hex(b"different bytes")).expect("valid hash"),
    };
    let wrong_spec = render_spec(
        image_composition(wrong_asset),
        Fps::new(1, 1).expect("fps"),
        0,
        1,
        Vec::new(),
    );
    let error = renderer
        .render_frames(
            &wrong_spec,
            &dir.path().join("wrong-hash"),
            &CancelToken::new(),
        )
        .expect_err("image hash mismatch must fail");
    assert_eq!(error.code, ErrorCode::BlobCorrupt);
    assert_eq!(error.stage.as_deref(), Some("scene2d.image"));
}

#[test]
fn cancelled_and_inconsistent_specs_fail_without_output() {
    let scene = fixed_scene(
        "s1",
        1,
        vec![rect_layer(
            "box",
            None,
            transform(0.0, 0.0),
            1.0,
            10.0,
            10.0,
            red(),
        )],
        Vec::new(),
    );
    let composition =
        sequential_composition(Canvas::new(32, 32, black()).expect("canvas"), vec![scene]);
    let spec = render_spec(composition, Fps::new(1, 1).expect("fps"), 0, 1, Vec::new());
    let dir = TempDir::new("cancel-and-validate");
    let output_dir = dir.path().join("frames");

    let cancel = CancelToken::new();
    cancel.cancel();
    let error = SkiaSceneRenderer::new()
        .render_frames(&spec, &output_dir, &cancel)
        .expect_err("cancelled render must fail");
    assert_eq!(error.code, ErrorCode::Cancelled);
    assert!(!output_dir.exists() || fs::read_dir(&output_dir).expect("list").next().is_none());

    let mut inconsistent = spec.clone();
    inconsistent.frame_range.frame_count = 2;
    let error = SkiaSceneRenderer::new()
        .render_frames(
            &inconsistent,
            &dir.path().join("inconsistent"),
            &CancelToken::new(),
        )
        .expect_err("inconsistent frame range must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);

    let mut wrong_schema = spec.clone();
    wrong_schema.schema_version = 2;
    let error = SkiaSceneRenderer::new()
        .render_frames(
            &wrong_schema,
            &dir.path().join("wrong-schema"),
            &CancelToken::new(),
        )
        .expect_err("unknown RenderSpec schema version must fail");
    assert_eq!(error.code, ErrorCode::UnsupportedSchemaVersion);

    let mut wrong_canvas = spec;
    wrong_canvas.width += 1;
    let error = SkiaSceneRenderer::new()
        .render_frames(
            &wrong_canvas,
            &dir.path().join("wrong-canvas"),
            &CancelToken::new(),
        )
        .expect_err("canvas/spec dimension mismatch must fail");
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn component_instances_are_rejected_until_the_renderer_expands_them() {
    let scene = fixed_scene("s1", 1, Vec::new(), Vec::new());
    let mut composition =
        sequential_composition(Canvas::new(32, 32, black()).expect("canvas"), vec![scene]);
    composition.components.push(ComponentInstance {
        instance_id: ComponentInstanceId::new("component-1").expect("component instance"),
        scene_id: scene_id("s1"),
        component_id: "card".to_owned(),
        pack_id: PackId::new("pack-card").expect("pack"),
        pack_version: "1".to_owned(),
        pack_hash: ContentHash::from_bytes(b"pack-card-v1"),
        stable_subobject_ids: vec!["title".to_owned()],
        slot_values: Default::default(),
        data_ref: None,
        style_override: None,
        animation_intent: None,
        manual_override: Default::default(),
    });
    let spec = render_spec(composition, Fps::new(1, 1).expect("fps"), 0, 1, Vec::new());
    let dir = TempDir::new("component-rejected");
    let output_dir = dir.path().join("frames");
    let error = SkiaSceneRenderer::new()
        .render_frames(&spec, &output_dir, &CancelToken::new())
        .expect_err("component instances are not yet expanded by the renderer");
    assert_eq!(error.code, ErrorCode::UnsupportedOperation);
    assert_eq!(error.stage.as_deref(), Some("scene2d.render"));
    assert!(!output_dir.exists());
}

#[test]
fn muted_audio_track_does_not_block_but_unmuted_audio_track_does() {
    let scene = fixed_scene(
        "s1",
        1,
        vec![rect_layer(
            "red",
            None,
            transform(0.0, 0.0),
            1.0,
            10.0,
            10.0,
            red(),
        )],
        Vec::new(),
    );
    let mut composition =
        sequential_composition(Canvas::new(32, 32, black()).expect("canvas"), vec![scene]);
    composition.tracks.push(Track {
        id: TrackId::new("audio-1").expect("track id"),
        kind: TrackKind::Audio,
        z_order: 0,
        muted: true,
        locked: false,
        items: vec![TrackItem {
            id: TrackItemId::new("clip-1").expect("item id"),
            source: TrackItemSource::Scene {
                scene_id: scene_id("s1"),
            },
            start: RationalTime::zero(),
            duration: RationalTime::from_seconds(1),
            source_range: None,

            speed: Default::default(),
        }],
    });
    let spec = render_spec(composition, Fps::new(10, 1).expect("fps"), 0, 1, Vec::new());
    let dir = TempDir::new("muted-audio");
    let output = SkiaSceneRenderer::new()
        .render_frames(&spec, dir.path(), &CancelToken::new())
        .expect("muted audio track must not block visual rendering");
    assert_eq!(output.frame_count, 1);
    let frame = decode_png(&fs::read(frame_path(dir.path(), 0)).expect("frame bytes"));
    assert_eq!(frame.pixel(5, 5), [255, 0, 0, 255]);

    let mut unmuted = spec.clone();
    unmuted.composition.tracks[0].muted = false;
    let blocked_dir = TempDir::new("unmuted-audio");
    let error = SkiaSceneRenderer::new()
        .render_frames(&unmuted, blocked_dir.path(), &CancelToken::new())
        .expect_err("unmuted audio track must be rejected");
    assert_eq!(error.code, ErrorCode::UnsupportedOperation);
    assert!(error.message.contains("unmuted audio"));
}

#[test]
fn transparent_canvas_and_random_seek_match_stable_output() {
    let animation = Animation {
        id: AnimationId::new("seek-move-x").expect("animation id"),
        target_id: layer_id("mover"),
        property: AnimationProperty::X,
        keyframes: vec![
            Keyframe {
                time: RationalTime::zero(),
                value: 0.0,
            },
            Keyframe {
                time: RationalTime::from_seconds(2),
                value: 20.0,
            },
        ],
    };
    let scene = fixed_scene(
        "s1",
        2,
        vec![rect_layer(
            "mover",
            None,
            transform(10.0, 10.0),
            1.0,
            16.0,
            16.0,
            red(),
        )],
        vec![animation],
    );
    let composition = sequential_composition(
        Canvas::new(80, 60, ContractColor::rgba(4, 8, 12, 0)).expect("canvas"),
        vec![scene],
    );
    let fps = Fps::new(10, 1).expect("fps");
    let renderer = SkiaSceneRenderer::new();
    let full_dir = TempDir::new("random-seek-full");
    let full_spec = render_spec(composition.clone(), fps, 0, 20, Vec::new());
    renderer
        .render_frames(&full_spec, full_dir.path(), &CancelToken::new())
        .expect("full range render");
    let transparent =
        decode_png(&fs::read(frame_path(full_dir.path(), 0)).expect("transparent frame"));
    assert_eq!(transparent.pixel(79, 59)[3], 0);
    let tinted = transparent.pixel(10, 10);
    assert_eq!(tinted, [255, 0, 0, 255]);

    for index in [2_u64, 7_u64] {
        let seek_dir = TempDir::new("random-seek-single");
        let seek_spec = render_spec(composition.clone(), fps, index, index + 1, Vec::new());
        renderer
            .render_frames(&seek_spec, seek_dir.path(), &CancelToken::new())
            .expect("single seek render");
        assert_eq!(
            fs::read(frame_path(full_dir.path(), index)).expect("full frame bytes"),
            fs::read(frame_path(seek_dir.path(), index)).expect("sought frame bytes"),
            "single-frame seek at {index} must match the full sequence"
        );
    }
}

#[test]
fn layer_clip_rect_crops_only_that_overlay_layer_in_canvas_coordinates() {
    use autov_contracts::overlay::NormalizedRect;
    let mut plate = rect_layer("plate", None, transform(0.0, 0.0), 1.0, 200.0, 100.0, red());
    plate.clip_rect = Some(NormalizedRect {
        x: 0.5,
        y: 0.0,
        width: 0.5,
        height: 1.0,
    });
    let scene = fixed_scene("s1", 1, vec![plate], Vec::new());
    let composition =
        sequential_composition(Canvas::new(200, 100, black()).expect("canvas"), vec![scene]);
    let spec = render_spec(composition, Fps::new(1, 1).expect("fps"), 0, 1, Vec::new());
    let dir = TempDir::new("layer-clip");
    SkiaSceneRenderer::new()
        .render_frames(&spec, dir.path(), &CancelToken::new())
        .expect("clipped frame renders");
    let frame = decode_png(&fs::read(frame_path(dir.path(), 0)).expect("read frame 0"));
    assert_eq!(frame.pixel(25, 50), [0, 0, 0, 255]);
    assert_eq!(frame.pixel(150, 50), [255, 0, 0, 255]);
}
