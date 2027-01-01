use crate::component_expand;
use crate::plan_support::{
    capability_snapshot, default_provider_builds, local_import_capability_snapshot,
    local_import_provider_builds, provider_binding, source_fetch_capability_snapshot,
    source_fetch_provider_builds, FFMPEG_PROVIDER_ID, LOCAL_IMPORT_PROVIDER_ID,
    LOCAL_IMPORT_STAGING_LABEL, M0_RULE_VERSION, SCENE2D_PROVIDER_ID, SOURCE_FETCH_PROVIDER_ID,
    SOURCE_FETCH_STAGING_LABEL,
};
use autov_contracts::capability::{
    source_fetch_origin, CapabilityId, FileSource, FontResource, LocalImportRequest,
    MediaEncodeAudioInput, MediaEncodeSpec, MediaEncodeVideoClip, MediaProbeRequest, RenderSpec,
    SourceFetchRequest,
};
use autov_contracts::component_pack::ComponentPackManifest;
use autov_contracts::composition::{
    Composition, ResolvedTimeline, TrackItem, TrackItemSource, TrackKind,
};
use autov_contracts::content::{ArtifactKind, ContentHash, DatasetSnapshot};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{NodeId, WorkspaceId};
use autov_contracts::media_decode::MediaDecodeRequest;
use autov_contracts::media_encoder::{VideoEncoderSelection, VideoEncoderSelectionReason};
use autov_contracts::media_ops::MediaOpRequest;
use autov_contracts::plan::{
    EffectKind, FallbackRule, GraphEdge, GraphNode, InputRef, MediaGraph, NodeParameters,
    OperationKind, OperationSpec, OutputContract, PlanBody, PlanContract, PlanPurpose, PlanScope,
    ProductionSpec, ResourceLimits, TargetProfile, PLAN_SCHEMA_VERSION,
};
use autov_contracts::project::{Project, Revision};
use autov_contracts::time::{
    compare_time, frame_range, Fps, FrameRange, PlaybackSpeed, RationalTime, TimeInterval,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone)]
pub struct ProductionCompileInput {
    pub fps: Fps,
    pub fonts: Vec<FontResource>,
    pub video_codec: Option<String>,
    pub audio_sample_rate: Option<u32>,
}

/// Shared render basis for every renderer-backed plan. Production and preview
/// plans are both compiled from this exact expansion/timeline result so preview
/// frames use the same render semantics as final production.
struct RenderBasis {
    composition: Composition,
    timeline: ResolvedTimeline,
    pack_hashes: BTreeMap<String, ContentHash>,
    dataset_hashes: BTreeMap<String, ContentHash>,
    output_frames: FrameRange,
    width: u32,
    height: u32,
}

fn compile_render_basis(
    project: &Project,
    revision: &Revision,
    input: &ProductionCompileInput,
    component_packs: &[ComponentPackManifest],
    datasets: &BTreeMap<ContentHash, DatasetSnapshot>,
) -> CoreResult<RenderBasis> {
    if project.goal.validate().is_err() {
        return Err(CoreError::validation("project goal is invalid"));
    }
    if revision.project_id != project.project_id {
        return Err(CoreError::validation(
            "revision does not belong to the production project",
        ));
    }
    input.fps.validate()?;
    if input.fonts.is_empty() {
        return Err(CoreError::new(
            ErrorCode::MissingInput,
            "render plans require at least one registered font resource",
        ));
    }
    for font in &input.fonts {
        if font.family.trim().is_empty() || font.path.trim().is_empty() {
            return Err(CoreError::validation(
                "font resources require non-empty family and path",
            ));
        }
    }
    let source_composition = &revision.composition;
    source_composition.validate()?;
    let expanded =
        component_expand::expand_composition(source_composition, component_packs, datasets)?;
    let composition = expanded.composition;
    let timeline = composition.resolve_primary_timeline()?;
    if timeline.total_duration.ticks == 0 {
        return Err(CoreError::new(
            ErrorCode::MissingInput,
            "production requires at least one placed scene with a positive duration",
        ));
    }
    let interval = TimeInterval::new(RationalTime::zero(), timeline.total_duration)?;
    let output_frames = frame_range(interval, input.fps)?;
    if output_frames.frame_count == 0 {
        return Err(CoreError::new(
            ErrorCode::MissingInput,
            "production frame range is empty",
        ));
    }
    let width = composition.canvas.width;
    let height = composition.canvas.height;
    Ok(RenderBasis {
        composition,
        timeline,
        pack_hashes: expanded.pack_hashes,
        dataset_hashes: expanded.dataset_hashes,
        output_frames,
        width,
        height,
    })
}

fn production_segment_ranges(
    timeline: &autov_contracts::composition::ResolvedTimeline,
    fps: Fps,
    overall: FrameRange,
) -> CoreResult<Vec<FrameRange>> {
    let candidate = timeline.segment_frame_ranges(fps)?;
    let mut ranges = Vec::new();
    let mut cursor = overall.first_frame;
    for range in candidate {
        if range.first_frame != cursor || range.frame_count == 0 {
            return Ok(vec![overall]);
        }
        ranges.push(range);
        cursor = range.end_frame_exclusive;
    }
    if ranges.len() < 2 || cursor != overall.end_frame_exclusive {
        return Ok(vec![overall]);
    }
    Ok(ranges)
}

/// Resolves the single imported narration asset carried by an active Audio
/// track. The minimal production audio contract is intentionally strict:
/// one item covering the complete resolved timeline at sample 0. Multiple
/// items, offsets or muted-only tracks do not silently change the output.
fn production_narration_audio(
    composition: &Composition,
    timeline: &ResolvedTimeline,
    input: &ProductionCompileInput,
) -> CoreResult<Option<MediaEncodeAudioInput>> {
    let narration_items = active_narration_items(composition)?;
    if narration_items.is_empty() {
        return Ok(None);
    }
    if input.audio_sample_rate.is_none() {
        return Err(CoreError::new(
            ErrorCode::MissingInput,
            "production narration audio requires an explicit audio sample rate",
        ));
    }
    let item = narration_items[0];
    if !rational_time_eq(item.start, RationalTime::zero())?
        || !rational_time_eq(item.duration, timeline.total_duration)?
    {
        return Err(CoreError::validation(
            "production narration audio must cover the complete timeline from zero",
        ));
    }
    if item.speed != PlaybackSpeed::default() {
        return Err(CoreError::new(
            ErrorCode::UnsupportedCapability,
            "production narration audio playback speed is not supported",
        ));
    }
    if let Some(range) = item.source_range {
        if !rational_time_eq(range.start, RationalTime::zero())?
            || !rational_time_eq(range.end, timeline.total_duration)?
        {
            return Err(CoreError::validation(
                "production narration audio source range must cover the complete timeline",
            ));
        }
    }
    match &item.source {
        TrackItemSource::Asset { asset } => Ok(Some(MediaEncodeAudioInput {
            content_hash: asset.content_hash.clone(),
        })),
        TrackItemSource::Scene { .. } => Err(CoreError::new(
            ErrorCode::UnsupportedCapability,
            "production narration audio requires an imported asset on an audio track",
        )),
    }
}

fn rational_time_eq(left: RationalTime, right: RationalTime) -> CoreResult<bool> {
    compare_time(left, right)
        .map(|ordering| ordering == std::cmp::Ordering::Equal)
        .map_err(|error| {
            CoreError::validation(format!(
                "could not compare production narration timing: {error}"
            ))
        })
}

/// The 2D scene renderer owns visual scenes only. Audio tracks are compiled
/// separately into the MediaCompose audio input, so they must not be passed to
/// the renderer as unsupported visual tracks.
fn visual_composition(composition: &Composition, strip_video_overlays: bool) -> Composition {
    let mut visual = composition.clone();
    visual.tracks.retain(|track| {
        if track.kind == TrackKind::Audio {
            return false;
        }
        !(strip_video_overlays && track.kind == TrackKind::Overlay)
    });
    visual
}

fn exact_frame_index(fps: Fps, time: RationalTime) -> CoreResult<u64> {
    fps.validate()?;
    let frame = fps.frame_index_ceil(time)?;
    let ticks = i64::try_from(frame)
        .map_err(|_| CoreError::validation("video source clip frame index exceeds range"))?;
    let frame_time = RationalTime::new(ticks, fps.den, fps.num)?;
    if compare_time(frame_time, time)? != std::cmp::Ordering::Equal {
        return Err(CoreError::validation(
            "video source clip timing must align to output frames",
        ));
    }
    Ok(frame)
}

/// Compiles non-muted Overlay track Asset items into full-frame video
/// SourceClips for the compositor. The 2D scene renderer never sees these
/// tracks. Timing must align exactly to output frames; overlapping clips are
/// rejected instead of choosing an implicit z-order.
fn production_video_clips(
    composition: &Composition,
    input: &ProductionCompileInput,
    output_frames: FrameRange,
) -> CoreResult<Vec<MediaEncodeVideoClip>> {
    let mut clips = Vec::new();
    for track in &composition.tracks {
        if track.kind != TrackKind::Overlay || track.muted {
            continue;
        }
        for item in &track.items {
            let TrackItemSource::Asset { asset } = &item.source else {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    "production overlay tracks only support imported video asset items",
                ));
            };
            if item.speed != PlaybackSpeed::default() {
                return Err(CoreError::new(
                    ErrorCode::UnsupportedCapability,
                    "production video source clip playback speed is not supported",
                ));
            }
            let start_abs = exact_frame_index(input.fps, item.start)?;
            let end_abs = exact_frame_index(
                input.fps,
                item.start
                    .checked_add(item.duration)
                    .map_err(|error| CoreError::validation(format!("video clip end: {error}")))?,
            )?;
            if end_abs <= start_abs {
                return Err(CoreError::validation(
                    "production video source clip must have at least one frame",
                ));
            }
            if start_abs < output_frames.first_frame || end_abs > output_frames.end_frame_exclusive
            {
                return Err(CoreError::validation(
                    "production video source clip must lie within the composed frame range",
                ));
            }
            let source_start_frame = match &item.source_range {
                Some(range) => exact_frame_index(input.fps, range.start)?,
                None => 0,
            };
            clips.push(MediaEncodeVideoClip {
                content_hash: asset.content_hash.clone(),
                start_frame: start_abs - output_frames.first_frame,
                frame_count: end_abs - start_abs,
                source_start_frame,
            });
        }
    }
    clips.sort_by_key(|clip| clip.start_frame);
    for pair in clips.windows(2) {
        let previous_end = pair[0]
            .start_frame
            .checked_add(pair[0].frame_count)
            .ok_or_else(|| CoreError::validation("video source clip frame range overflows"))?;
        if previous_end > pair[1].start_frame {
            return Err(CoreError::validation(
                "production video source clips must not overlap",
            ));
        }
    }
    Ok(clips)
}

fn active_narration_items(composition: &Composition) -> CoreResult<Vec<&TrackItem>> {
    let mut narration_items = Vec::new();
    for track in &composition.tracks {
        if track.kind != TrackKind::Audio || track.muted {
            continue;
        }
        for item in &track.items {
            narration_items.push(item);
        }
    }
    if narration_items.len() != 1 {
        if narration_items.is_empty() {
            return Ok(narration_items);
        }
        return Err(CoreError::new(
            ErrorCode::UnsupportedCapability,
            "production audio currently supports exactly one imported narration item",
        ));
    }
    Ok(narration_items)
}

/// Returns the single imported narration asset reachable from the
/// Composition's active audio track, if any. The Host uses this to probe the
/// real audio before compiling a production plan.
pub fn production_narration_asset(
    composition: &Composition,
) -> CoreResult<Option<autov_contracts::content::AssetRef>> {
    let items = active_narration_items(composition)?;
    let Some(item) = items.first() else {
        return Ok(None);
    };
    match &item.source {
        TrackItemSource::Asset { asset } => Ok(Some(asset.clone())),
        TrackItemSource::Scene { .. } => Err(CoreError::new(
            ErrorCode::UnsupportedCapability,
            "production narration audio requires an imported asset on an audio track",
        )),
    }
}

/// Pure compilation of the M0 fixed production recipe. It never runs software,
/// touches the filesystem or writes storage; unavailable fonts/files are
/// validated by the host/provider before execution.
pub fn compile_production(
    project: &Project,
    revision: &Revision,
    input: &ProductionCompileInput,
) -> CoreResult<PlanContract> {
    compile_production_with_packs(project, revision, input, &[], &BTreeMap::new())
}

/// Compiles production after resolving component templates against the exact
/// reviewed pack manifests pinned by the Revision. The caller must load those
/// manifests from the trusted Content registration.
pub fn compile_production_with_packs(
    project: &Project,
    revision: &Revision,
    input: &ProductionCompileInput,
    component_packs: &[ComponentPackManifest],
    datasets: &BTreeMap<ContentHash, DatasetSnapshot>,
) -> CoreResult<PlanContract> {
    let RenderBasis {
        composition,
        timeline,
        pack_hashes,
        dataset_hashes,
        output_frames,
        width,
        height,
    } = compile_render_basis(project, revision, input, component_packs, datasets)?;
    let video_codec = input
        .video_codec
        .clone()
        .unwrap_or_else(|| "libopenh264".to_owned());
    let segment_ranges = production_segment_ranges(&timeline, input.fps, output_frames)?;
    let narration = production_narration_audio(&composition, &timeline, input)?;
    let video_clips = production_video_clips(&composition, input, output_frames)?;
    let mux_timing = match input.audio_sample_rate {
        Some(sample_rate) => {
            let interval = TimeInterval::new(RationalTime::zero(), timeline.total_duration)?;
            let samples = autov_contracts::time::sample_range(interval, sample_rate)?;
            Some(autov_contracts::media_time::mux_timestamp_plan(
                output_frames,
                samples,
                input.fps,
                sample_rate,
                0,
                0,
            )?)
        }
        None => None,
    };
    let render_spec = RenderSpec {
        schema_version: 1,
        revision_id: revision.revision_id.clone(),
        composition: visual_composition(&composition, true),
        timeline,
        fps: input.fps,
        frame_range: output_frames,
        width,
        height,
        fonts: input.fonts.clone(),
    };
    let mut render_node_ids = Vec::new();
    let mut render_nodes = Vec::new();
    for (index, range) in segment_ranges.iter().enumerate() {
        let render_node_id = if index == 0 {
            NodeId::new("n1-render")?
        } else {
            NodeId::new(format!("n1-render-{index:02}"))?
        };
        let mut segment_spec = render_spec.clone();
        segment_spec.frame_range = *range;
        let render_contract = OutputContract {
            media_type: "image/png".to_owned(),
            artifact_kind: ArtifactKind::Other,
            width: Some(width),
            height: Some(height),
            fps: Some(input.fps),
            frame_count: Some(range.frame_count),
        };
        render_nodes.push(GraphNode {
            node_id: render_node_id.clone(),
            capability: CapabilityId::Scene2DRender,
            parameters: NodeParameters::RenderScene2D {
                spec: Box::new(segment_spec),
            },
            output_contract: render_contract,
        });
        render_node_ids.push(render_node_id);
    }
    let encode_node_id = NodeId::new("n2-encode")?;
    let encode_contract = OutputContract {
        media_type: "video/mp4".to_owned(),
        artifact_kind: ArtifactKind::RenderedVideo,
        width: Some(width),
        height: Some(height),
        fps: Some(input.fps),
        frame_count: Some(output_frames.frame_count),
    };
    let encode_spec = MediaEncodeSpec {
        first_frame: output_frames.first_frame,
        frame_count: output_frames.frame_count,
        fps: input.fps,
        width,
        height,
        video_codec: video_codec.clone(),
        output_media_type: "video/mp4".to_owned(),
        mux_timing,
        video_encoder_selection: (video_codec == "libopenh264").then(|| VideoEncoderSelection {
            encoder: video_codec.clone(),
            requested: None,
            fallback_used: false,
            reason: VideoEncoderSelectionReason::SoftwareBaseline,
        }),
        audio_input: narration.clone(),
        video_clips: video_clips.clone(),
    };
    encode_spec.validate_audio_input()?;
    encode_spec.validate_video_clips()?;
    let mut graph_nodes = render_nodes;
    graph_nodes.push(GraphNode {
        node_id: encode_node_id.clone(),
        capability: CapabilityId::MediaCompose,
        parameters: NodeParameters::MediaCompose { spec: encode_spec },
        output_contract: encode_contract.clone(),
    });
    let graph = MediaGraph {
        nodes: graph_nodes,
        edges: render_node_ids
            .iter()
            .map(|render_node_id| GraphEdge {
                from: render_node_id.clone(),
                to: encode_node_id.clone(),
                from_port: "frames".to_owned(),
                to_port: "frames".to_owned(),
            })
            .collect(),
    };
    let provider_builds = default_provider_builds();
    let mut node_bindings = BTreeMap::new();
    for render_node_id in &render_node_ids {
        node_bindings.insert(
            render_node_id.clone(),
            provider_binding(
                CapabilityId::Scene2DRender,
                SCENE2D_PROVIDER_ID,
                &provider_builds,
            )?,
        );
    }
    node_bindings.insert(
        encode_node_id,
        provider_binding(
            CapabilityId::MediaCompose,
            FFMPEG_PROVIDER_ID,
            &provider_builds,
        )?,
    );
    let snapshot = capability_snapshot(&provider_builds)?;
    let mut input_asset_hashes = BTreeMap::new();
    for font in &input.fonts {
        input_asset_hashes.insert(format!("font:{}", font.family), font.sha256.clone());
    }
    for (key, hash) in pack_hashes {
        input_asset_hashes.insert(key, hash);
    }
    for (key, hash) in dataset_hashes {
        input_asset_hashes.insert(key, hash);
    }
    if let Some(narration) = &narration {
        input_asset_hashes.insert("audio:narration".to_owned(), narration.content_hash.clone());
    }
    for (index, clip) in video_clips.iter().enumerate() {
        input_asset_hashes.insert(format!("video:source-{index}"), clip.content_hash.clone());
    }
    let mut effects = BTreeSet::new();
    effects.insert(EffectKind::LocalCompute);
    effects.insert(EffectKind::LocalFileWrite);
    let contract = PlanContract {
        schema_version: PLAN_SCHEMA_VERSION,
        scope: PlanScope::Project {
            workspace_id: project.workspace_id.clone(),
            project_id: project.project_id.clone(),
        },
        purpose: PlanPurpose::Production,
        body: PlanBody::Production(ProductionSpec {
            revision_id: revision.revision_id.clone(),
            goal_id: None,
            target_profile: TargetProfile {
                container: "mp4".to_owned(),
                video_codec,
                width,
                height,
                fps: input.fps,
            },
            acceptance_rule_set: BTreeSet::from(["m0.basic".to_owned()]),
            conversion_losses: BTreeSet::new(),
        }),
        compiler_version: "autov-core-0.1.0".to_owned(),
        rule_version: M0_RULE_VERSION.to_owned(),
        graph,
        node_bindings,
        fallback_allowlist: Vec::<FallbackRule>::new(),
        input_asset_hashes,
        provider_builds,
        adapter_hashes: BTreeMap::new(),
        relevant_capability_snapshot_hash: snapshot.snapshot_hash()?,
        effects,
        approved_data_destinations: BTreeSet::new(),
        cost_upper_bound: 0,
        resource_limits: ResourceLimits {
            cpu_cores: 1,
            memory_mb: 2048,
            disk_mb: 4096,
            max_workers: 1,
        },
        expiry_ms: None,
    };
    contract.validate()?;
    Ok(contract)
}

/// Pure compilation of a single-frame Preview operation plan for an explicit
/// fixed Revision. It reuses the production render basis (component expansion,
/// primary timeline resolution, canvas and fonts) and narrows only the frame
/// range to the requested frame, so a preview frame is rendered by the same
/// renderer with the same semantics. The plan never creates a Revision and is
/// never a production or delivery plan.
pub fn compile_preview_frame_with_packs(
    project: &Project,
    revision: &Revision,
    input: &ProductionCompileInput,
    component_packs: &[ComponentPackManifest],
    datasets: &BTreeMap<ContentHash, DatasetSnapshot>,
    frame_index: u64,
) -> CoreResult<PlanContract> {
    let RenderBasis {
        composition,
        timeline,
        pack_hashes,
        dataset_hashes,
        output_frames,
        width,
        height,
    } = compile_render_basis(project, revision, input, component_packs, datasets)?;
    if frame_index >= output_frames.frame_count {
        return Err(CoreError::invalid_input(format!(
            "preview frame index {frame_index} is outside the {}-frame primary timeline",
            output_frames.frame_count
        ))
        .with_stage("compiler.preview"));
    }
    let preview_clips = production_video_clips(&composition, input, output_frames)?;
    let frame_covered_by_video = preview_clips.iter().any(|clip| {
        frame_index >= clip.start_frame && frame_index < clip.start_frame + clip.frame_count
    });
    if frame_covered_by_video {
        return Err(CoreError::new(
            ErrorCode::UnsupportedCapability,
            "single-frame preview does not yet composite video SourceClips",
        )
        .with_stage("compiler.preview"));
    }
    let end_frame_exclusive = frame_index
        .checked_add(1)
        .ok_or_else(|| CoreError::validation("preview frame index overflows"))?;
    let frame_range = FrameRange {
        first_frame: frame_index,
        end_frame_exclusive,
        frame_count: 1,
    };
    let render_spec = RenderSpec {
        schema_version: 1,
        revision_id: revision.revision_id.clone(),
        composition: visual_composition(&composition, !preview_clips.is_empty()),
        timeline,
        fps: input.fps,
        frame_range,
        width,
        height,
        fonts: input.fonts.clone(),
    };
    let node_id = NodeId::new("np1-preview-frame")?;
    let output_contract = OutputContract {
        media_type: "image/png".to_owned(),
        artifact_kind: ArtifactKind::PreviewFrame,
        width: Some(width),
        height: Some(height),
        fps: Some(input.fps),
        frame_count: Some(1),
    };
    let graph = MediaGraph {
        nodes: vec![GraphNode {
            node_id: node_id.clone(),
            capability: CapabilityId::Scene2DRender,
            parameters: NodeParameters::RenderScene2D {
                spec: Box::new(render_spec),
            },
            output_contract: output_contract.clone(),
        }],
        edges: Vec::new(),
    };
    let provider_builds = default_provider_builds();
    let mut node_bindings = BTreeMap::new();
    node_bindings.insert(
        node_id,
        provider_binding(
            CapabilityId::Scene2DRender,
            SCENE2D_PROVIDER_ID,
            &provider_builds,
        )?,
    );
    let snapshot = capability_snapshot(&provider_builds)?;
    let mut input_asset_hashes = BTreeMap::new();
    for font in &input.fonts {
        input_asset_hashes.insert(format!("font:{}", font.family), font.sha256.clone());
    }
    for (key, hash) in pack_hashes {
        input_asset_hashes.insert(key, hash);
    }
    for (key, hash) in dataset_hashes {
        input_asset_hashes.insert(key, hash);
    }
    let contract = PlanContract {
        schema_version: PLAN_SCHEMA_VERSION,
        scope: PlanScope::Project {
            workspace_id: project.workspace_id.clone(),
            project_id: project.project_id.clone(),
        },
        purpose: PlanPurpose::Preview,
        body: PlanBody::Operation(OperationSpec {
            operation_kind: OperationKind::Preview,
            input_refs: input.fonts.iter().cloned().map(InputRef::Font).collect(),
            output_contract,
        }),
        compiler_version: "autov-core-0.1.0".to_owned(),
        rule_version: M0_RULE_VERSION.to_owned(),
        graph,
        node_bindings,
        fallback_allowlist: Vec::<FallbackRule>::new(),
        input_asset_hashes,
        provider_builds,
        adapter_hashes: BTreeMap::new(),
        relevant_capability_snapshot_hash: snapshot.snapshot_hash()?,
        effects: BTreeSet::from([EffectKind::LocalCompute, EffectKind::LocalFileWrite]),
        approved_data_destinations: BTreeSet::new(),
        cost_upper_bound: 0,
        resource_limits: ResourceLimits {
            cpu_cores: 1,
            memory_mb: 2048,
            disk_mb: 1024,
            max_workers: 1,
        },
        expiry_ms: None,
    };
    contract.validate()?;
    Ok(contract)
}

/// Returns the imported video asset and source frame that covers the requested
/// preview frame, if any.
pub fn preview_video_source_frame(
    composition: &Composition,
    input: &ProductionCompileInput,
    frame_index: u64,
) -> CoreResult<Option<(ContentHash, u64)>> {
    input.fps.validate()?;
    composition.validate()?;
    let timeline = composition.resolve_primary_timeline()?;
    let interval = TimeInterval::new(RationalTime::zero(), timeline.total_duration)?;
    let output_frames = frame_range(interval, input.fps)?;
    if frame_index >= output_frames.frame_count {
        return Err(CoreError::invalid_input(format!(
            "preview frame index {frame_index} is outside the {}-frame primary timeline",
            output_frames.frame_count
        ))
        .with_stage("compiler.preview"));
    }
    let clips = production_video_clips(composition, input, output_frames)?;
    Ok(clips.into_iter().find_map(|clip| {
        if frame_index >= clip.start_frame && frame_index < clip.start_frame + clip.frame_count {
            Some((
                clip.content_hash,
                clip.source_start_frame + (frame_index - clip.start_frame),
            ))
        } else {
            None
        }
    }))
}

/// Compiles a one-frame Preview plan for a frame covered by an opaque video
/// SourceClip. The full-frame video replaces the scene at that instant, so the
/// preview is the decoded source frame; no scene renderer or compositor is
/// involved. The host resolves the content-addressed source before execution.
pub fn compile_preview_video_frame_plan(
    project: &Project,
    revision: &Revision,
    input: &ProductionCompileInput,
    source: &FileSource,
    frame_index: u64,
) -> CoreResult<PlanContract> {
    if project.goal.validate().is_err() {
        return Err(CoreError::validation("project goal is invalid"));
    }
    if revision.project_id != project.project_id {
        return Err(CoreError::validation(
            "revision does not belong to the preview project",
        ));
    }
    input.fps.validate()?;
    revision.composition.validate()?;
    if source.path.trim().is_empty() {
        return Err(CoreError::validation(
            "preview video source path must not be empty",
        ));
    }
    let Some((content_hash, source_frame)) =
        preview_video_source_frame(&revision.composition, input, frame_index)?
    else {
        return Err(CoreError::validation(
            "preview frame is not covered by a video SourceClip",
        ));
    };
    if source.content_hash != content_hash {
        return Err(CoreError::validation(
            "preview video source hash does not match the covering SourceClip",
        ));
    }
    let width = revision.composition.canvas.width;
    let height = revision.composition.canvas.height;
    let start_ms = source_frame
        .saturating_mul(1_000)
        .saturating_mul(input.fps.den)
        / input.fps.num;
    let next_ms = source_frame
        .saturating_add(1)
        .saturating_mul(1_000)
        .saturating_mul(input.fps.den)
        / input.fps.num;
    let end_ms = next_ms.max(start_ms.saturating_add(1));
    let request = MediaOpRequest::Decode {
        request: MediaDecodeRequest {
            source: source.clone(),
            output_dir: "preview-video-source".to_owned(),
            fps: input.fps,
            width: Some(width),
            height: Some(height),
            start_ms: Some(start_ms),
            end_ms: Some(end_ms),
        },
    };
    let node_id = NodeId::new("np1-preview-video-frame")?;
    let output_contract = OutputContract {
        media_type: "image/png".to_owned(),
        artifact_kind: ArtifactKind::PreviewFrame,
        width: Some(width),
        height: Some(height),
        fps: Some(input.fps),
        frame_count: Some(1),
    };
    let graph = MediaGraph {
        nodes: vec![GraphNode {
            node_id: node_id.clone(),
            capability: CapabilityId::MediaOps,
            parameters: NodeParameters::MediaOp { request },
            output_contract: output_contract.clone(),
        }],
        edges: Vec::new(),
    };
    let provider_builds = default_provider_builds();
    let mut node_bindings = BTreeMap::new();
    node_bindings.insert(
        node_id,
        provider_binding(CapabilityId::MediaOps, FFMPEG_PROVIDER_ID, &provider_builds)?,
    );
    let snapshot = capability_snapshot(&provider_builds)?;
    let mut input_asset_hashes = BTreeMap::new();
    input_asset_hashes.insert(
        "video:preview-source".to_owned(),
        source.content_hash.clone(),
    );
    let contract = PlanContract {
        schema_version: PLAN_SCHEMA_VERSION,
        scope: PlanScope::Project {
            workspace_id: project.workspace_id.clone(),
            project_id: project.project_id.clone(),
        },
        purpose: PlanPurpose::Preview,
        body: PlanBody::Operation(OperationSpec {
            operation_kind: OperationKind::Preview,
            input_refs: vec![InputRef::File(source.clone())],
            output_contract,
        }),
        compiler_version: "autov-core-0.1.0".to_owned(),
        rule_version: M0_RULE_VERSION.to_owned(),
        graph,
        node_bindings,
        fallback_allowlist: Vec::<FallbackRule>::new(),
        input_asset_hashes,
        provider_builds,
        adapter_hashes: BTreeMap::new(),
        relevant_capability_snapshot_hash: snapshot.snapshot_hash()?,
        effects: BTreeSet::from([EffectKind::LocalCompute, EffectKind::LocalFileWrite]),
        approved_data_destinations: BTreeSet::new(),
        cost_upper_bound: 0,
        resource_limits: ResourceLimits {
            cpu_cores: 1,
            memory_mb: 2048,
            disk_mb: 1024,
            max_workers: 1,
        },
        expiry_ms: None,
    };
    contract.validate()?;
    Ok(contract)
}

/// Compiles a workspace-scoped probe OperationPlan. The source is a direct
/// local file reference with a content hash; no project or revision is
/// created or required.
pub fn compile_probe(workspace_id: &WorkspaceId, source: &FileSource) -> CoreResult<PlanContract> {
    let node_id = NodeId::new("probe-1")?;
    let output_contract = OutputContract {
        media_type: "application/json".to_owned(),
        artifact_kind: ArtifactKind::MediaProbe,
        width: None,
        height: None,
        fps: None,
        frame_count: None,
    };
    let graph = MediaGraph {
        nodes: vec![GraphNode {
            node_id: node_id.clone(),
            capability: CapabilityId::MediaProbe,
            parameters: NodeParameters::MediaProbe {
                request: MediaProbeRequest {
                    source: source.clone(),
                },
            },
            output_contract: output_contract.clone(),
        }],
        edges: Vec::new(),
    };
    let provider_builds = default_provider_builds();
    let mut node_bindings = BTreeMap::new();
    node_bindings.insert(
        node_id,
        provider_binding(
            CapabilityId::MediaProbe,
            FFMPEG_PROVIDER_ID,
            &provider_builds,
        )?,
    );
    let snapshot = capability_snapshot(&provider_builds)?;
    let mut input_asset_hashes = BTreeMap::new();
    input_asset_hashes.insert("source".to_owned(), source.content_hash.clone());
    let contract = PlanContract {
        schema_version: PLAN_SCHEMA_VERSION,
        scope: PlanScope::Workspace {
            workspace_id: workspace_id.clone(),
        },
        purpose: PlanPurpose::Probe,
        body: PlanBody::Operation(OperationSpec {
            operation_kind: OperationKind::Probe,
            input_refs: vec![InputRef::File(source.clone())],
            output_contract,
        }),
        compiler_version: "autov-core-0.1.0".to_owned(),
        rule_version: M0_RULE_VERSION.to_owned(),
        graph,
        node_bindings,
        fallback_allowlist: Vec::new(),
        input_asset_hashes,
        provider_builds,
        adapter_hashes: BTreeMap::new(),
        relevant_capability_snapshot_hash: snapshot.snapshot_hash()?,
        effects: BTreeSet::from([EffectKind::LocalCompute]),
        approved_data_destinations: BTreeSet::new(),
        cost_upper_bound: 0,
        resource_limits: ResourceLimits {
            cpu_cores: 1,
            memory_mb: 1024,
            disk_mb: 4096,
            max_workers: 1,
        },
        expiry_ms: None,
    };
    contract.validate()?;
    Ok(contract)
}

pub fn compile_media_op(
    workspace_id: &WorkspaceId,
    request: &MediaOpRequest,
) -> CoreResult<PlanContract> {
    if request.output_path().is_none() {
        return Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "decode frame directory output is not a final media operation artifact",
        ));
    }
    let node_id = NodeId::new("media-op-1")?;
    let output_contract = OutputContract {
        media_type: "video/mp4".to_owned(),
        artifact_kind: ArtifactKind::RenderedVideo,
        width: None,
        height: None,
        fps: None,
        frame_count: None,
    };
    let graph = MediaGraph {
        nodes: vec![GraphNode {
            node_id: node_id.clone(),
            capability: CapabilityId::MediaOps,
            parameters: NodeParameters::MediaOp {
                request: request.clone(),
            },
            output_contract: output_contract.clone(),
        }],
        edges: Vec::new(),
    };
    let provider_builds = default_provider_builds();
    let mut node_bindings = BTreeMap::new();
    node_bindings.insert(
        node_id,
        provider_binding(CapabilityId::MediaOps, FFMPEG_PROVIDER_ID, &provider_builds)?,
    );
    let snapshot = capability_snapshot(&provider_builds)?;
    let mut input_asset_hashes = BTreeMap::new();
    let mut input_refs = Vec::new();
    for (index, source) in request.input_sources().into_iter().enumerate() {
        input_asset_hashes.insert(format!("input-{index}"), source.content_hash.clone());
        input_refs.push(InputRef::File(source.clone()));
    }
    let contract = PlanContract {
        schema_version: PLAN_SCHEMA_VERSION,
        scope: PlanScope::Workspace {
            workspace_id: workspace_id.clone(),
        },
        purpose: PlanPurpose::MediaOp,
        body: PlanBody::Operation(OperationSpec {
            operation_kind: OperationKind::MediaOp,
            input_refs,
            output_contract,
        }),
        compiler_version: "autov-core-0.1.0".to_owned(),
        rule_version: M0_RULE_VERSION.to_owned(),
        graph,
        node_bindings,
        fallback_allowlist: Vec::new(),
        input_asset_hashes,
        provider_builds,
        adapter_hashes: BTreeMap::new(),
        relevant_capability_snapshot_hash: snapshot.snapshot_hash()?,
        effects: BTreeSet::from([EffectKind::LocalCompute]),
        approved_data_destinations: BTreeSet::new(),
        cost_upper_bound: 0,
        resource_limits: ResourceLimits {
            cpu_cores: 1,
            memory_mb: 1024,
            disk_mb: 4096,
            max_workers: 1,
        },
        expiry_ms: None,
    };
    contract.validate()?;
    Ok(contract)
}

/// Compiles a workspace-scoped direct-link import OperationPlan. The plan
/// captures user purpose/rights confirmation and the approved origin; the
/// planner never performs network access itself.
pub fn compile_import(
    workspace_id: &WorkspaceId,
    request: &SourceFetchRequest,
) -> CoreResult<PlanContract> {
    request.validate()?;
    if !request.access_right_confirmed || !request.use_right_confirmed {
        return Err(CoreError::authorization_required(
            "direct-link import requires access and use right confirmation",
        )
        .with_stage("compiler.import"));
    }
    if request.declarant.trim().is_empty() {
        return Err(CoreError::validation(
            "direct-link import requires a non-empty rights declarant",
        )
        .with_stage("compiler.import"));
    }
    if request
        .acquired_at_ms
        .is_none_or(|acquired_at_ms| acquired_at_ms <= 0)
    {
        return Err(CoreError::validation(
            "direct-link import requires a positive rights acquisition time",
        )
        .with_stage("compiler.import"));
    }
    if request.destination_dir != SOURCE_FETCH_STAGING_LABEL {
        return Err(CoreError::validation(
            "direct-link import destination must use the controlled staging label",
        )
        .with_stage("compiler.import"));
    }
    let destination = source_fetch_origin(&request.url)?;
    let node_id = NodeId::new("source-1")?;
    let output_contract = OutputContract {
        media_type: "application/octet-stream".to_owned(),
        artifact_kind: ArtifactKind::Other,
        width: None,
        height: None,
        fps: None,
        frame_count: None,
    };
    let graph = MediaGraph {
        nodes: vec![GraphNode {
            node_id: node_id.clone(),
            capability: CapabilityId::SourceFetch,
            parameters: NodeParameters::SourceFetch {
                request: request.clone(),
            },
            output_contract: output_contract.clone(),
        }],
        edges: Vec::new(),
    };
    let provider_builds = source_fetch_provider_builds();
    let mut node_bindings = BTreeMap::new();
    node_bindings.insert(
        node_id,
        provider_binding(
            CapabilityId::SourceFetch,
            SOURCE_FETCH_PROVIDER_ID,
            &provider_builds,
        )?,
    );
    let snapshot = source_fetch_capability_snapshot(&provider_builds)?;
    let disk_mb = request
        .max_bytes
        .saturating_add(1_048_575)
        .div_euclid(1_048_576)
        .saturating_add(256);
    let contract = PlanContract {
        schema_version: PLAN_SCHEMA_VERSION,
        scope: PlanScope::Workspace {
            workspace_id: workspace_id.clone(),
        },
        purpose: PlanPurpose::Import,
        body: PlanBody::Operation(OperationSpec {
            operation_kind: OperationKind::Import,
            input_refs: vec![InputRef::DirectUrl {
                url: request.url.clone(),
            }],
            output_contract,
        }),
        compiler_version: "autov-core-0.1.0".to_owned(),
        rule_version: M0_RULE_VERSION.to_owned(),
        graph,
        node_bindings,
        fallback_allowlist: Vec::new(),
        input_asset_hashes: BTreeMap::new(),
        provider_builds,
        adapter_hashes: BTreeMap::new(),
        relevant_capability_snapshot_hash: snapshot.snapshot_hash()?,
        effects: BTreeSet::from([
            EffectKind::LocalCompute,
            EffectKind::LocalFileWrite,
            EffectKind::Network,
        ]),
        approved_data_destinations: BTreeSet::from([destination]),
        cost_upper_bound: 0,
        resource_limits: ResourceLimits {
            cpu_cores: 1,
            memory_mb: 1024,
            disk_mb,
            max_workers: 1,
        },
        expiry_ms: None,
    };
    contract.validate()?;
    Ok(contract)
}

/// Compiles a workspace-scoped local-file import OperationPlan. The plan
/// fingerprints the selected source but never opens it; execution rebinds the
/// staging label to a controlled attempt directory and verifies the file again.
pub fn compile_local_import(
    workspace_id: &WorkspaceId,
    request: &LocalImportRequest,
) -> CoreResult<PlanContract> {
    request.validate()?;
    if !request.access_right_confirmed || !request.use_right_confirmed {
        return Err(CoreError::authorization_required(
            "local import requires access and use right confirmation",
        )
        .with_stage("compiler.local_import"));
    }
    if request.declarant.trim().is_empty() {
        return Err(
            CoreError::validation("local import requires a non-empty rights declarant")
                .with_stage("compiler.local_import"),
        );
    }
    if request
        .acquired_at_ms
        .is_none_or(|acquired_at_ms| acquired_at_ms <= 0)
    {
        return Err(CoreError::validation(
            "local import requires a positive rights acquisition time",
        )
        .with_stage("compiler.local_import"));
    }
    if request.destination_dir != LOCAL_IMPORT_STAGING_LABEL {
        return Err(CoreError::validation(
            "local import destination must use the controlled staging label",
        )
        .with_stage("compiler.local_import"));
    }
    let node_id = NodeId::new("local-import-1")?;
    let output_contract = OutputContract {
        media_type: "application/octet-stream".to_owned(),
        artifact_kind: ArtifactKind::Other,
        width: None,
        height: None,
        fps: None,
        frame_count: None,
    };
    let graph = MediaGraph {
        nodes: vec![GraphNode {
            node_id: node_id.clone(),
            capability: CapabilityId::ContentImport,
            parameters: NodeParameters::LocalImport {
                request: request.clone(),
            },
            output_contract: output_contract.clone(),
        }],
        edges: Vec::new(),
    };
    let provider_builds = local_import_provider_builds();
    let mut node_bindings = BTreeMap::new();
    node_bindings.insert(
        node_id,
        provider_binding(
            CapabilityId::ContentImport,
            LOCAL_IMPORT_PROVIDER_ID,
            &provider_builds,
        )?,
    );
    let snapshot = local_import_capability_snapshot(&provider_builds)?;
    let mut input_asset_hashes = BTreeMap::new();
    input_asset_hashes.insert("source".to_owned(), request.source.content_hash.clone());
    let disk_mb = request
        .max_bytes
        .saturating_mul(2)
        .saturating_add(1_073_741_824)
        .div_euclid(1_048_576)
        .saturating_add(1);
    let contract = PlanContract {
        schema_version: PLAN_SCHEMA_VERSION,
        scope: PlanScope::Workspace {
            workspace_id: workspace_id.clone(),
        },
        purpose: PlanPurpose::Import,
        body: PlanBody::Operation(OperationSpec {
            operation_kind: OperationKind::Import,
            input_refs: vec![InputRef::File(request.source.clone())],
            output_contract,
        }),
        compiler_version: "autov-core-0.1.0".to_owned(),
        rule_version: M0_RULE_VERSION.to_owned(),
        graph,
        node_bindings,
        fallback_allowlist: Vec::new(),
        input_asset_hashes,
        provider_builds,
        adapter_hashes: BTreeMap::new(),
        relevant_capability_snapshot_hash: snapshot.snapshot_hash()?,
        effects: BTreeSet::from([EffectKind::LocalCompute, EffectKind::LocalFileWrite]),
        approved_data_destinations: BTreeSet::new(),
        cost_upper_bound: 0,
        resource_limits: ResourceLimits {
            cpu_cores: 1,
            memory_mb: 2048,
            disk_mb,
            max_workers: 1,
        },
        expiry_ms: None,
    };
    contract.validate()?;
    Ok(contract)
}
