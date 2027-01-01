//! Deterministic 2D scene renderer backed by `skia-safe` CPU raster.
//!
//! Supported subset of [`Composition`]:
//! - canvas background;
//! - primary scene placements resolved by the contract timeline (Sequential
//!   and Free both arrive as ordered placements);
//! - layers with parent transforms, opacity, explicit line-based keyframes for
//!   X, Y, Opacity, ScaleX, ScaleY and RotationDeg;
//! - text (registered font family plus fallback resolution, explicit newlines,
//!   max-width wrapping, missing-glyph errors), rectangles (including rounded
//!   corners) and images supplied through [`ImageResolver`].
//!
//! All geometry uses the layer's top-left corner as its origin. Text lines are
//! laid out top-down with the first baseline at `font_size`. `line_height`, when
//! present, is an absolute baseline-to-baseline distance in pixels; when absent
//! the default is `font_size * 1.25`.

mod animation;
mod fonts;
mod text;

use autov_contracts::canonical::sha256_hex;
use autov_contracts::capability::{RenderSpec, RenderedFrames};
use autov_contracts::composition::{
    AnimationProperty, Color, Keyframe, LayerContent, ResolvedScenePlacement, Scene, Transform,
};
use autov_contracts::content::{AssetRef, ContentHash};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{LayerId, SceneId};
use autov_contracts::overlay::NormalizedRect;
use autov_contracts::ports::{CancelToken, Scene2DRenderer};
use autov_contracts::time::{compare_time, Fps, RationalTime};
use fonts::LoadedFonts;
use skia_safe::{
    surfaces, Canvas, ClipOp, Color as SkiaColor, Data, EncodedImageFormat, Image, Paint, RRect,
    Rect,
};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use text::{LaidLine, PreparedText};

/// Deterministic printf-style frame filename pattern written by the renderer
/// and accepted by the compose provider.
pub const FRAME_PATTERN: &str = "frame_%06d.png";

const RENDER_STAGE: &str = "scene2d.render";
const RENDER_SPEC_SCHEMA_VERSION: u32 = 1;
const MAX_IMAGE_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_IMAGE_DIMENSION: i32 = 16_384;
const MAX_IMAGE_PIXELS: i64 = 8192 * 8192;

/// Resolves an image asset reference to a local file. The host owns the blob
/// store; the renderer never queries a database. The resolved file is verified
/// against `AssetRef.content_hash` before it is decoded.
pub trait ImageResolver: Send + Sync {
    fn resolve_image(&self, asset: &AssetRef) -> CoreResult<PathBuf>;
}

/// The production 2D scene renderer. It holds no rendered state between calls
/// and can be shared across threads.
pub struct SkiaSceneRenderer {
    image_resolver: Option<Arc<dyn ImageResolver>>,
}

impl Default for SkiaSceneRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl SkiaSceneRenderer {
    pub fn new() -> Self {
        Self {
            image_resolver: None,
        }
    }

    /// Adds the host-side image resolver used by `Image` layers.
    pub fn with_image_resolver(mut self, resolver: Arc<dyn ImageResolver>) -> Self {
        self.image_resolver = Some(resolver);
        self
    }
}

impl Scene2DRenderer for SkiaSceneRenderer {
    fn render_frames(
        &self,
        spec: &RenderSpec,
        output_dir: &Path,
        cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        self.render_impl(spec, output_dir, cancel)
    }
}

struct PreparedComposition {
    scenes: HashMap<SceneId, PreparedScene>,
}

struct PreparedScene {
    layers: Vec<PreparedLayer>,
}

struct PreparedLayer {
    transform: Transform,
    opacity: f32,
    /// Indices from the root ancestor down to this layer (inclusive).
    ancestors: Vec<usize>,
    animations: Vec<(AnimationProperty, Vec<Keyframe>)>,
    content: PreparedContent,
    clip_rect: Option<NormalizedRect>,
}

enum PreparedContent {
    Text(PreparedText),
    Rect {
        width: f32,
        height: f32,
        color: Color,
        corner_radius: f32,
    },
    Image {
        image: Image,
        width: f32,
        height: f32,
    },
}

#[derive(Clone, Copy)]
struct SampledTransform {
    x: f32,
    y: f32,
    scale_x: f32,
    scale_y: f32,
    rotation_deg: f32,
    opacity: f32,
}

impl SkiaSceneRenderer {
    fn render_impl(
        &self,
        spec: &RenderSpec,
        output_dir: &Path,
        cancel: &CancelToken,
    ) -> CoreResult<RenderedFrames> {
        if cancel.is_cancelled() {
            return Err(cancelled(RENDER_STAGE));
        }
        validate_spec(spec)?;
        if output_dir.as_os_str().is_empty() {
            return Err(CoreError::validation("output directory must not be empty")
                .with_stage(RENDER_STAGE));
        }
        let output_dir_text = output_dir.to_str().ok_or_else(|| {
            CoreError::invalid_input("output directory path is not valid UTF-8")
                .with_stage(RENDER_STAGE)
        })?;

        let prepared = self.prepare(spec)?;
        if cancel.is_cancelled() {
            return Err(cancelled(RENDER_STAGE));
        }
        if output_dir.exists() && !output_dir.is_dir() {
            return Err(CoreError::new(
                ErrorCode::Io,
                format!("output path {:?} exists but is not a directory", output_dir),
            )
            .with_stage(RENDER_STAGE));
        }
        fs::create_dir_all(output_dir).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "could not create output directory {:?}: {error}",
                    output_dir
                ),
            )
            .with_stage(RENDER_STAGE)
        })?;

        let mut created_files: Vec<PathBuf> = Vec::new();
        let render_result: CoreResult<()> = (|| {
            for frame_index in spec.frame_range.first_frame..spec.frame_range.end_frame_exclusive {
                if cancel.is_cancelled() {
                    return Err(cancelled(RENDER_STAGE));
                }
                let frame_time = frame_time(spec.fps, frame_index)?;
                let png = render_frame_png(spec, &prepared, frame_time, cancel)?;
                let path = output_dir.join(format!("frame_{frame_index:06}.png"));
                let existed = path.exists();
                fs::write(&path, &png).map_err(|error| {
                    CoreError::new(
                        ErrorCode::Io,
                        format!("could not write frame {:?}: {error}", path),
                    )
                    .with_stage(RENDER_STAGE)
                })?;
                if !existed {
                    created_files.push(path);
                }
                if cancel.is_cancelled() {
                    return Err(cancelled(RENDER_STAGE));
                }
            }
            Ok(())
        })();
        if let Err(error) = render_result {
            // Only remove files this call created; pre-existing host files are
            // never deleted on failure.
            for path in &created_files {
                let _ = fs::remove_file(path);
            }
            return Err(error);
        }

        Ok(RenderedFrames {
            output_dir: output_dir_text.to_owned(),
            frame_pattern: FRAME_PATTERN.to_owned(),
            first_frame: spec.frame_range.first_frame,
            frame_count: spec.frame_range.frame_count,
            width: spec.width,
            height: spec.height,
        })
    }

    fn prepare(&self, spec: &RenderSpec) -> CoreResult<PreparedComposition> {
        let loaded_fonts = LoadedFonts::load(&spec.fonts, &spec.composition)?;
        let mut images: HashMap<ContentHash, Image> = HashMap::new();
        for scene in &spec.composition.scenes {
            for layer in &scene.layers {
                if let LayerContent::Image(image_layer) = &layer.content {
                    self.load_image(&image_layer.asset, &mut images)?;
                }
            }
        }
        let mut scenes = HashMap::with_capacity(spec.composition.scenes.len());
        for scene in &spec.composition.scenes {
            let prepared = prepare_scene(scene, &loaded_fonts, &images)?;
            scenes.insert(scene.id.clone(), prepared);
        }
        Ok(PreparedComposition { scenes })
    }

    fn load_image(
        &self,
        asset: &AssetRef,
        images: &mut HashMap<ContentHash, Image>,
    ) -> CoreResult<()> {
        if images.contains_key(&asset.content_hash) {
            return Ok(());
        }
        let resolver = self.image_resolver.as_ref().ok_or_else(|| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!(
                    "image layer references asset {} ({}) but no image resolver is configured; RenderSpec does not carry image paths",
                    asset.asset_id, asset.content_hash.as_str()
                ),
            )
            .with_stage("scene2d.image")
            .with_suggestion(
                "provide an ImageResolver backed by the managed blob store or remove the image layer",
            )
        })?;
        let path = resolver.resolve_image(asset)?;
        let metadata = fs::metadata(&path).map_err(|error| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!(
                    "image blob {:?} for asset {} could not be inspected: {error}",
                    path, asset.asset_id
                ),
            )
            .with_stage("scene2d.image")
        })?;
        if !metadata.is_file() {
            return Err(CoreError::new(
                ErrorCode::MissingInput,
                format!(
                    "image blob {:?} for asset {} is not a regular file",
                    path, asset.asset_id
                ),
            )
            .with_stage("scene2d.image"));
        }
        if metadata.len() > MAX_IMAGE_FILE_BYTES {
            return Err(CoreError::validation(format!(
                "image blob {:?} for asset {} is {} bytes, exceeding the {} byte renderer limit",
                path,
                asset.asset_id,
                metadata.len(),
                MAX_IMAGE_FILE_BYTES
            ))
            .with_stage("scene2d.image"));
        }
        let bytes = fs::read(&path).map_err(|error| {
            CoreError::new(
                ErrorCode::MissingInput,
                format!(
                    "image blob {:?} for asset {} could not be read: {error}",
                    path, asset.asset_id
                ),
            )
            .with_stage("scene2d.image")
        })?;
        let actual_sha256 = sha256_hex(&bytes);
        if actual_sha256 != asset.content_hash.as_str() {
            return Err(CoreError::new(
                ErrorCode::BlobCorrupt,
                format!(
                    "image blob {:?} for asset {} does not match its content hash",
                    path, asset.asset_id
                ),
            )
            .with_stage("scene2d.image")
            .with_details(serde_json::json!({
                "asset_id": asset.asset_id.as_str(),
                "path": path.to_string_lossy(),
                "expected_sha256": asset.content_hash.as_str(),
                "actual_sha256": actual_sha256,
            }))
            .with_suggestion("re-resolve the asset from a verified blob"));
        }
        let image = Image::from_encoded(Data::new_copy(&bytes)).ok_or_else(|| {
            CoreError::new(
                ErrorCode::BlobCorrupt,
                format!(
                    "image blob {:?} for asset {} is not a decodable image",
                    path, asset.asset_id
                ),
            )
            .with_stage("scene2d.image")
            .with_details(serde_json::json!({
                "asset_id": asset.asset_id.as_str(),
                "path": path.to_string_lossy(),
            }))
        })?;
        let width = image.width();
        let height = image.height();
        if width <= 0
            || height <= 0
            || width > MAX_IMAGE_DIMENSION
            || height > MAX_IMAGE_DIMENSION
            || i64::from(width) * i64::from(height) > MAX_IMAGE_PIXELS
        {
            return Err(CoreError::validation(format!(
                "image blob {:?} for asset {} decodes to {width}x{height}, exceeding the renderer image limits",
                path, asset.asset_id
            ))
            .with_stage("scene2d.image")
            .with_details(serde_json::json!({
                "asset_id": asset.asset_id.as_str(),
                "width": width,
                "height": height,
                "max_dimension": MAX_IMAGE_DIMENSION,
                "max_pixels": MAX_IMAGE_PIXELS,
            })));
        }
        // Force a raster decode now so corrupt encoded data fails before any
        // frame is written instead of producing an empty layer at draw time.
        let raster = image
            .make_raster_image(
                None::<&mut skia_safe::gpu::DirectContext>,
                skia_safe::image::CachingHint::Disallow,
            )
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::BlobCorrupt,
                    format!(
                        "image blob {:?} for asset {} could not be decoded to raster pixels",
                        path, asset.asset_id
                    ),
                )
                .with_stage("scene2d.image")
                .with_details(serde_json::json!({
                    "asset_id": asset.asset_id.as_str(),
                    "path": path.to_string_lossy(),
                }))
            })?;
        images.insert(asset.content_hash.clone(), raster);
        Ok(())
    }
}

fn validate_spec(spec: &RenderSpec) -> CoreResult<()> {
    if spec.schema_version != RENDER_SPEC_SCHEMA_VERSION {
        return Err(CoreError::new(
            ErrorCode::UnsupportedSchemaVersion,
            format!(
                "RenderSpec schema version {} is not supported; expected {}",
                spec.schema_version, RENDER_SPEC_SCHEMA_VERSION
            ),
        )
        .with_stage(RENDER_STAGE));
    }
    spec.fps.validate()?;
    spec.composition.validate()?;
    if !spec.composition.components.is_empty() {
        return Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            format!(
                "the 2D scene renderer does not expand component instances ({} present)",
                spec.composition.components.len()
            ),
        )
        .with_stage(RENDER_STAGE)
        .with_details(serde_json::json!({
            "component_count": spec.composition.components.len(),
        }))
        .with_suggestion(
            "remove component instances or wait for the component expansion pipeline",
        ));
    }
    let unsupported_track_count = spec
        .composition
        .tracks
        .iter()
        .filter(|track| {
            !track.items.is_empty()
                && !(track.kind == autov_contracts::composition::TrackKind::Audio && track.muted)
        })
        .count();
    if unsupported_track_count > 0 {
        return Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            format!(
                "the M0 2D scene renderer does not draw overlay/caption tracks or unmuted audio tracks ({unsupported_track_count} track(s) present); only the primary scene track is supported"
            ),
        )
        .with_stage(RENDER_STAGE)
        .with_details(serde_json::json!({
            "track_count": spec.composition.tracks.len(),
            "unsupported_track_count": unsupported_track_count,
        }))
        .with_suggestion("move overlays into scene layers or render them in the compositor"));
    }
    if spec.width == 0 || spec.height == 0 {
        return Err(
            CoreError::validation("render dimensions must be positive").with_stage(RENDER_STAGE)
        );
    }
    if spec.width != spec.composition.canvas.width || spec.height != spec.composition.canvas.height
    {
        return Err(CoreError::validation(format!(
            "render dimensions {}x{} do not match canvas {}x{}",
            spec.width, spec.height, spec.composition.canvas.width, spec.composition.canvas.height
        ))
        .with_stage(RENDER_STAGE));
    }
    let range = spec.frame_range;
    if range.frame_count == 0 || range.first_frame >= range.end_frame_exclusive {
        return Err(
            CoreError::validation("render frame range must contain at least one frame")
                .with_stage(RENDER_STAGE),
        );
    }
    let computed_end = range
        .first_frame
        .checked_add(range.frame_count)
        .ok_or_else(|| {
            CoreError::validation("render frame range overflows").with_stage(RENDER_STAGE)
        })?;
    if computed_end != range.end_frame_exclusive {
        return Err(CoreError::validation(format!(
            "frame range end {} does not equal first_frame + frame_count",
            range.end_frame_exclusive
        ))
        .with_stage(RENDER_STAGE));
    }

    for placement in &spec.timeline.placements {
        placement.start.validate()?;
        placement.end.validate()?;
        placement.duration.validate()?;
        if compare_time(placement.start, placement.end)? != Ordering::Less {
            return Err(CoreError::validation(format!(
                "placement for scene {} must have start before end",
                placement.scene_id
            ))
            .with_stage(RENDER_STAGE));
        }
        let span = placement.end.checked_sub(placement.start)?;
        if compare_time(span, placement.duration)? != Ordering::Equal {
            return Err(CoreError::validation(format!(
                "placement for scene {} duration does not match its end minus start",
                placement.scene_id
            ))
            .with_stage(RENDER_STAGE));
        }
        if spec.composition.scene(&placement.scene_id).is_none() {
            return Err(CoreError::validation(format!(
                "timeline placement references unknown scene {}",
                placement.scene_id
            ))
            .with_stage(RENDER_STAGE));
        }
    }
    Ok(())
}

fn prepare_scene(
    scene: &Scene,
    loaded_fonts: &LoadedFonts,
    images: &HashMap<ContentHash, Image>,
) -> CoreResult<PreparedScene> {
    let mut index_by_id: HashMap<&LayerId, usize> = HashMap::with_capacity(scene.layers.len());
    for (index, layer) in scene.layers.iter().enumerate() {
        index_by_id.insert(&layer.id, index);
    }

    let mut animations_by_layer: Vec<Vec<(AnimationProperty, Vec<Keyframe>)>> =
        vec![Vec::new(); scene.layers.len()];
    for animation in &scene.animations {
        let target_index = *index_by_id.get(&animation.target_id).ok_or_else(|| {
            CoreError::validation(format!(
                "animation {} targets unknown layer {}",
                animation.id, animation.target_id
            ))
            .with_stage(RENDER_STAGE)
        })?;
        animation::validate_keyframes(
            &animation.keyframes,
            animation.target_id.as_str(),
            animation.property,
        )?;
        let bindings = animations_by_layer
            .get_mut(target_index)
            .ok_or_else(|| internal_error("animation target index out of range"))?;
        if bindings
            .iter()
            .any(|(property, _)| *property == animation.property)
        {
            return Err(CoreError::validation(format!(
                "layer {} has more than one animation for property {:?}; the sampled value is ambiguous",
                animation.target_id, animation.property
            ))
            .with_stage(RENDER_STAGE));
        }
        bindings.push((animation.property, animation.keyframes.clone()));
    }

    let mut layers = Vec::with_capacity(scene.layers.len());
    for (index, layer) in scene.layers.iter().enumerate() {
        let ancestors = ancestor_indices(scene, index, &index_by_id)?;
        let content = match &layer.content {
            LayerContent::Text(text_layer) => PreparedContent::Text(text::prepare_text(
                text_layer,
                layer.id.as_str(),
                loaded_fonts,
            )?),
            LayerContent::Rect(rect) => {
                if !rect.corner_radius.is_finite() || rect.corner_radius < 0.0 {
                    return Err(CoreError::validation(format!(
                        "layer {} corner_radius must be non-negative and finite",
                        layer.id
                    ))
                    .with_stage(RENDER_STAGE));
                }
                PreparedContent::Rect {
                    width: rect.width,
                    height: rect.height,
                    color: rect.color,
                    corner_radius: rect.corner_radius,
                }
            }
            LayerContent::Image(image_layer) => {
                let image = images
                    .get(&image_layer.asset.content_hash)
                    .cloned()
                    .ok_or_else(|| {
                        CoreError::new(
                            ErrorCode::MissingInput,
                            format!(
                                "image layer {} has no loaded image for asset {}",
                                layer.id, image_layer.asset.asset_id
                            ),
                        )
                        .with_stage("scene2d.image")
                    })?;
                PreparedContent::Image {
                    image,
                    width: image_layer.width,
                    height: image_layer.height,
                }
            }
        };
        let animations = animations_by_layer
            .get_mut(index)
            .map(std::mem::take)
            .unwrap_or_default();
        layers.push(PreparedLayer {
            transform: layer.transform,
            opacity: layer.opacity,
            ancestors,
            animations,
            content,
            clip_rect: layer.clip_rect,
        });
    }
    Ok(PreparedScene { layers })
}

fn ancestor_indices(
    scene: &Scene,
    index: usize,
    index_by_id: &HashMap<&LayerId, usize>,
) -> CoreResult<Vec<usize>> {
    let start_layer = scene
        .layers
        .get(index)
        .ok_or_else(|| internal_error("layer index out of range"))?;
    let mut chain = Vec::new();
    let mut current = Some(index);
    while let Some(current_index) = current {
        if chain.contains(&current_index) || chain.len() > scene.layers.len() {
            return Err(CoreError::validation(format!(
                "layer {} has a parent cycle",
                start_layer.id
            ))
            .with_stage(RENDER_STAGE));
        }
        chain.push(current_index);
        let layer = scene
            .layers
            .get(current_index)
            .ok_or_else(|| internal_error("layer index out of range"))?;
        current = match &layer.parent {
            Some(parent_id) => {
                let parent_index = *index_by_id.get(parent_id).ok_or_else(|| {
                    CoreError::validation(format!(
                        "layer {} parent {} must be in the same scene {} for rendering",
                        layer.id, parent_id, scene.id
                    ))
                    .with_stage(RENDER_STAGE)
                })?;
                Some(parent_index)
            }
            None => None,
        };
    }
    chain.reverse();
    Ok(chain)
}

fn frame_time(fps: Fps, frame_index: u64) -> CoreResult<RationalTime> {
    fps.validate()?;
    let ticks = i64::try_from(frame_index)
        .map_err(|_| CoreError::validation("frame index exceeds the supported time range"))?;
    // frame_index * (1 / fps) seconds == ticks * fps.den / fps.num
    RationalTime::new(ticks, fps.den, fps.num).map_err(CoreError::from)
}

fn active_placement(
    spec: &RenderSpec,
    time: RationalTime,
) -> CoreResult<Option<&ResolvedScenePlacement>> {
    let mut best: Option<&ResolvedScenePlacement> = None;
    for placement in &spec.timeline.placements {
        let covers = compare_time(time, placement.start)? != Ordering::Less
            && compare_time(time, placement.end)? == Ordering::Less;
        if !covers {
            continue;
        }
        let replace = match best {
            None => true,
            Some(current) => {
                let start_order = compare_time(placement.start, current.start)?;
                start_order == Ordering::Greater
                    || (start_order == Ordering::Equal
                        && placement.placement_index >= current.placement_index)
            }
        };
        if replace {
            best = Some(placement);
        }
    }
    Ok(best)
}

/// Returns every placement covering `time`, ordered by start time (then by
/// placement index for identical starts). Transitions are rendered as a
/// cross-fade between the two covering placements.
fn covering_placements<'a>(
    spec: &'a RenderSpec,
    time: RationalTime,
) -> CoreResult<Vec<&'a ResolvedScenePlacement>> {
    let mut covering = Vec::new();
    for placement in &spec.timeline.placements {
        let covers = compare_time(time, placement.start)? != Ordering::Less
            && compare_time(time, placement.end)? == Ordering::Less;
        if covers {
            covering.push(placement);
        }
    }
    for index in 1..covering.len() {
        let mut current = index;
        while current > 0 {
            let previous = covering[current - 1];
            let next = covering[current];
            let order = compare_time(previous.start, next.start)?;
            let swap = order == Ordering::Greater
                || (order == Ordering::Equal && previous.placement_index > next.placement_index);
            if !swap {
                break;
            }
            covering.swap(current - 1, current);
            current -= 1;
        }
    }
    Ok(covering)
}

fn draw_placement_scene(
    canvas: &Canvas,
    spec: &RenderSpec,
    prepared: &PreparedComposition,
    placement: &ResolvedScenePlacement,
    frame_time: RationalTime,
    cancel: &CancelToken,
) -> CoreResult<()> {
    let scene = prepared.scenes.get(&placement.scene_id).ok_or_else(|| {
        CoreError::validation(format!(
            "timeline placement references unloaded scene {}",
            placement.scene_id
        ))
        .with_stage(RENDER_STAGE)
    })?;
    let local_time = frame_time.checked_sub(placement.start)?;
    draw_scene(
        canvas,
        scene,
        local_time,
        spec.width as f32,
        spec.height as f32,
        cancel,
    )
}

fn render_frame_png(
    spec: &RenderSpec,
    prepared: &PreparedComposition,
    frame_time: RationalTime,
    cancel: &CancelToken,
) -> CoreResult<Vec<u8>> {
    if cancel.is_cancelled() {
        return Err(cancelled(RENDER_STAGE));
    }
    let width = i32::try_from(spec.width)
        .map_err(|_| CoreError::validation("render width exceeds i32 range"))?;
    let height = i32::try_from(spec.height)
        .map_err(|_| CoreError::validation("render height exceeds i32 range"))?;
    let mut surface = surfaces::raster_n32_premul((width, height)).ok_or_else(|| {
        CoreError::new(
            ErrorCode::WorkerFailed,
            format!(
                "Skia could not allocate a {}x{} raster surface",
                spec.width, spec.height
            ),
        )
        .with_stage(RENDER_STAGE)
        .with_suggestion("reduce canvas dimensions or free memory")
    })?;
    let canvas = surface.canvas();
    let background = skia_color(spec.composition.canvas.background, 1.0);
    canvas.clear(background);

    let covering = covering_placements(spec, frame_time)?;
    let transition = if covering.len() == 2
        && compare_time(covering[1].start, covering[0].start)? == Ordering::Greater
    {
        Some((covering[0], covering[1]))
    } else {
        None
    };
    if let Some((earlier, later)) = transition {
        draw_placement_scene(canvas, spec, prepared, earlier, frame_time, cancel)?;
        let overlap_end = if compare_time(earlier.end, later.end)? == Ordering::Less {
            earlier.end
        } else {
            later.end
        };
        let total_seconds = overlap_end.checked_sub(later.start)?.seconds_f64();
        if total_seconds <= 0.0 {
            return Err(CoreError::validation(
                "scene transition overlap must have positive duration",
            )
            .with_stage(RENDER_STAGE));
        }
        let progress =
            (frame_time.checked_sub(later.start)?.seconds_f64() / total_seconds).clamp(0.0, 1.0);
        let mut next_surface = surfaces::raster_n32_premul((width, height)).ok_or_else(|| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                format!(
                    "Skia could not allocate a {}x{} transition surface",
                    spec.width, spec.height
                ),
            )
            .with_stage(RENDER_STAGE)
            .with_suggestion("reduce canvas dimensions or free memory")
        })?;
        next_surface.canvas().clear(background);
        draw_placement_scene(
            next_surface.canvas(),
            spec,
            prepared,
            later,
            frame_time,
            cancel,
        )?;
        let next_image = next_surface.image_snapshot();
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_alpha((progress * 255.0).round() as u8);
        canvas.draw_image_rect(
            &next_image,
            None,
            Rect::from_xywh(0.0, 0.0, spec.width as f32, spec.height as f32),
            &paint,
        );
    } else if let Some(placement) = active_placement(spec, frame_time)? {
        draw_placement_scene(canvas, spec, prepared, placement, frame_time, cancel)?;
    }

    if cancel.is_cancelled() {
        return Err(cancelled(RENDER_STAGE));
    }
    let image = surface.image_snapshot();
    let data = image
        .encode(
            None::<&mut skia_safe::gpu::DirectContext>,
            EncodedImageFormat::PNG,
            100,
        )
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::WorkerFailed,
                "Skia could not encode the frame as PNG",
            )
            .with_stage(RENDER_STAGE)
        })?;
    Ok(data.as_bytes().to_vec())
}

fn draw_scene(
    canvas: &Canvas,
    scene: &PreparedScene,
    local_time: RationalTime,
    canvas_width: f32,
    canvas_height: f32,
    cancel: &CancelToken,
) -> CoreResult<()> {
    let sampled = scene
        .layers
        .iter()
        .map(|layer| sample_layer(layer, local_time))
        .collect::<CoreResult<Vec<_>>>()?;

    for layer in &scene.layers {
        if cancel.is_cancelled() {
            return Err(cancelled(RENDER_STAGE));
        }
        let mut opacity = 1.0_f32;
        for ancestor in &layer.ancestors {
            let value = sampled
                .get(*ancestor)
                .ok_or_else(|| internal_error("sampled layer index out of range"))?;
            opacity *= value.opacity.clamp(0.0, 1.0);
        }
        let opacity = opacity.clamp(0.0, 1.0);
        let save_count = canvas.save();
        if let Some(clip) = layer.clip_rect {
            canvas.clip_rect(
                Rect::from_xywh(
                    clip.x * canvas_width,
                    clip.y * canvas_height,
                    clip.width * canvas_width,
                    clip.height * canvas_height,
                ),
                ClipOp::Intersect,
                true,
            );
        }
        for ancestor in &layer.ancestors {
            let transform = sampled
                .get(*ancestor)
                .ok_or_else(|| internal_error("sampled layer index out of range"))?;
            canvas.translate((transform.x, transform.y));
            if transform.rotation_deg != 0.0 {
                canvas.rotate(transform.rotation_deg, None);
            }
            canvas.scale((transform.scale_x, transform.scale_y));
        }
        let draw_result = draw_layer(canvas, layer, opacity);
        canvas.restore_to_count(save_count);
        draw_result?;
    }
    Ok(())
}

fn sample_layer(layer: &PreparedLayer, local_time: RationalTime) -> CoreResult<SampledTransform> {
    let mut transform = layer.transform;
    let mut opacity = layer.opacity;
    for (property, keyframes) in &layer.animations {
        let value = animation::sample(keyframes, local_time)?;
        match property {
            AnimationProperty::X => transform.x = value,
            AnimationProperty::Y => transform.y = value,
            AnimationProperty::Opacity => opacity = value,
            AnimationProperty::ScaleX => transform.scale_x = value,
            AnimationProperty::ScaleY => transform.scale_y = value,
            AnimationProperty::RotationDeg => transform.rotation_deg = value,
        }
    }
    if ![
        transform.x,
        transform.y,
        transform.scale_x,
        transform.scale_y,
        transform.rotation_deg,
        opacity,
    ]
    .iter()
    .all(|value| value.is_finite())
    {
        return Err(
            CoreError::validation("animation produced a non-finite transform or opacity")
                .with_stage(RENDER_STAGE),
        );
    }
    Ok(SampledTransform {
        x: transform.x,
        y: transform.y,
        scale_x: transform.scale_x,
        scale_y: transform.scale_y,
        rotation_deg: transform.rotation_deg,
        opacity,
    })
}

fn draw_layer(canvas: &Canvas, layer: &PreparedLayer, opacity: f32) -> CoreResult<()> {
    match &layer.content {
        PreparedContent::Text(text) => {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint.set_color(skia_color(text.color, opacity));
            for line in &text.lines {
                draw_text_line(canvas, text, line, &paint)?;
            }
        }
        PreparedContent::Rect {
            width,
            height,
            color,
            corner_radius,
        } => {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint.set_color(skia_color(*color, opacity));
            let rect = Rect::from_xywh(0.0, 0.0, *width, *height);
            if *corner_radius > 0.0 && *width > 0.0 && *height > 0.0 {
                let radius = corner_radius.min(width.min(*height) / 2.0);
                let rounded = RRect::new_rect_xy(rect, radius, radius);
                canvas.draw_rrect(rounded, &paint);
            } else {
                canvas.draw_rect(rect, &paint);
            }
        }
        PreparedContent::Image {
            image,
            width,
            height,
        } => {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint.set_alpha((opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
            let destination = Rect::from_xywh(0.0, 0.0, *width, *height);
            canvas.draw_image_rect(image, None, destination, &paint);
        }
    }
    Ok(())
}

fn draw_text_line(
    canvas: &Canvas,
    text: &PreparedText,
    line: &LaidLine,
    paint: &Paint,
) -> CoreResult<()> {
    for run in &line.runs {
        let font = text.fonts.get(run.font_index).ok_or_else(|| {
            internal_error(format!(
                "prepared text run referenced missing font index {}",
                run.font_index
            ))
        })?;
        canvas.draw_str(&run.text, (run.x, line.baseline), font, paint);
    }
    Ok(())
}

fn skia_color(color: Color, opacity: f32) -> SkiaColor {
    let alpha = (f32::from(color.a) * opacity.clamp(0.0, 1.0)).round() as u8;
    SkiaColor::from_argb(alpha, color.r, color.g, color.b)
}

fn cancelled(stage: &str) -> CoreError {
    CoreError::new(ErrorCode::Cancelled, "render was cancelled").with_stage(stage)
}

fn internal_error(message: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::Internal, message.into()).with_stage(RENDER_STAGE)
}
