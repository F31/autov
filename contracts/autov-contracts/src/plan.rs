use crate::canonical::canonical_hash;
use crate::capability::{
    CapabilityId, FileSource, FontResource, LocalImportRequest, MediaEncodeSpec, MediaProbeRequest,
    ProviderBuild, RenderSpec, SourceFetchRequest,
};
use crate::content::{ArtifactKind, ArtifactRef, AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{NodeId, PlanId, ProjectId, RevisionId, WorkspaceId};
use crate::media_ops::MediaOpRequest;
use crate::time::Fps;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub const PLAN_SCHEMA_VERSION: u32 = 1;
pub const MAX_PLAN_NODES: usize = 64;
pub const MAX_PLAN_DEPTH: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlanScope {
    Workspace {
        workspace_id: WorkspaceId,
    },
    Project {
        workspace_id: WorkspaceId,
        project_id: ProjectId,
    },
}

impl PlanScope {
    pub fn workspace_id(&self) -> &WorkspaceId {
        match self {
            Self::Workspace { workspace_id } | Self::Project { workspace_id, .. } => workspace_id,
        }
    }

    pub fn project_id(&self) -> Option<&ProjectId> {
        match self {
            Self::Workspace { .. } => None,
            Self::Project { project_id, .. } => Some(project_id),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanPurpose {
    Import,
    Proxy,
    Probe,
    Preview,
    MediaOp,
    Prepare,
    Production,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlanBody {
    Operation(OperationSpec),
    Preparation(PreparationSpec),
    Production(ProductionSpec),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationSpec {
    pub operation_kind: OperationKind,
    pub input_refs: Vec<InputRef>,
    pub output_contract: OutputContract,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    Import,
    Proxy,
    Probe,
    Preview,
    MediaOp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparationSpec {
    pub preparation_kind: PreparationKind,
    pub input_refs: Vec<InputRef>,
    pub candidate_output_contract: OutputContract,
    #[serde(default)]
    pub adoption_target_base_revision: Option<RevisionId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparationKind {
    Audio,
    Model,
    Document,
    Generic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionSpec {
    pub revision_id: RevisionId,
    #[serde(default)]
    pub goal_id: Option<String>,
    pub target_profile: TargetProfile,
    #[serde(default)]
    pub acceptance_rule_set: BTreeSet<String>,
    #[serde(default)]
    pub conversion_losses: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TargetProfile {
    pub container: String,
    pub video_codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: Fps,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum InputRef {
    File(FileSource),
    DirectUrl { url: String },
    Asset(AssetRef),
    Artifact(ArtifactRef),
    Font(FontResource),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputContract {
    pub media_type: String,
    pub artifact_kind: ArtifactKind,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<Fps>,
    #[serde(default)]
    pub frame_count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphNode {
    pub node_id: NodeId,
    pub capability: CapabilityId,
    pub parameters: NodeParameters,
    pub output_contract: OutputContract,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NodeParameters {
    RenderScene2D { spec: Box<RenderSpec> },
    MediaProbe { request: MediaProbeRequest },
    MediaCompose { spec: MediaEncodeSpec },
    MediaOp { request: MediaOpRequest },
    SourceFetch { request: SourceFetchRequest },
    LocalImport { request: LocalImportRequest },
}

impl NodeParameters {
    pub fn capability(&self) -> CapabilityId {
        match self {
            Self::RenderScene2D { .. } => CapabilityId::Scene2DRender,
            Self::MediaProbe { .. } => CapabilityId::MediaProbe,
            Self::MediaCompose { .. } => CapabilityId::MediaCompose,
            Self::MediaOp { .. } => CapabilityId::MediaOps,
            Self::SourceFetch { .. } => CapabilityId::SourceFetch,
            Self::LocalImport { .. } => CapabilityId::ContentImport,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphEdge {
    pub from: NodeId,
    pub to: NodeId,
    pub from_port: String,
    pub to_port: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeBinding {
    pub capability: CapabilityId,
    pub provider_id: String,
    pub provider_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FallbackRule {
    pub node_id: NodeId,
    pub fallback_provider_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    LocalCompute,
    LocalFileWrite,
    Export,
    Network,
    Paid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceLimits {
    pub cpu_cores: u32,
    pub memory_mb: u64,
    pub disk_mb: u64,
    pub max_workers: u32,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            cpu_cores: 1,
            memory_mb: 1024,
            disk_mb: 4096,
            max_workers: 1,
        }
    }
}

impl ResourceLimits {
    pub fn validate(&self) -> CoreResult<()> {
        if self.cpu_cores == 0 || self.cpu_cores > 256 {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                "resource cpu_cores must be in 1..=256",
            ));
        }
        if self.memory_mb == 0 || self.disk_mb == 0 || self.max_workers == 0 {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                "resource limits must be positive",
            ));
        }
        Ok(())
    }
}

/// Hash-relevant plan commitment. `plan_id`, creation time, job/approval/
/// estimate/execution data and the hash itself are deliberately absent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanContract {
    pub schema_version: u32,
    pub scope: PlanScope,
    pub purpose: PlanPurpose,
    pub body: PlanBody,
    pub compiler_version: String,
    pub rule_version: String,
    pub graph: MediaGraph,
    pub node_bindings: BTreeMap<NodeId, NodeBinding>,
    pub fallback_allowlist: Vec<FallbackRule>,
    pub input_asset_hashes: BTreeMap<String, ContentHash>,
    pub provider_builds: BTreeMap<String, ProviderBuild>,
    pub adapter_hashes: BTreeMap<String, ContentHash>,
    pub relevant_capability_snapshot_hash: ContentHash,
    pub effects: BTreeSet<EffectKind>,
    pub approved_data_destinations: BTreeSet<String>,
    pub cost_upper_bound: i64,
    pub resource_limits: ResourceLimits,
    pub expiry_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanEnvelope {
    pub plan_id: PlanId,
    pub contract: PlanContract,
    pub canonical_plan_hash: ContentHash,
}

/// Re-estimable observation record. It may be refreshed at any time; it never
/// participates in plan identity or validation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanEstimate {
    pub estimate_id: String,
    pub plan_id: PlanId,
    pub plan_hash: ContentHash,
    pub observed_at_ms: i64,
    pub estimator_version: String,
    #[serde(default)]
    pub estimated_duration_ms: Option<u64>,
    #[serde(default)]
    pub peak_memory_mb: Option<u64>,
    pub cost_estimate: i64,
    #[serde(default)]
    pub cache_candidates: Vec<ContentHash>,
    pub confidence: u8,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub evidence_refs: Vec<ContentHash>,
}

impl PlanEstimate {
    pub fn validate(&self) -> CoreResult<()> {
        if self.estimate_id.trim().is_empty() || self.estimator_version.trim().is_empty() {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                "plan estimates need a non-empty id and estimator version",
            ));
        }
        if self.cost_estimate < 0 {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                "plan estimate cost must not be negative",
            ));
        }
        if self.confidence > 100 {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                "plan estimate confidence must be in 0..=100",
            ));
        }
        Ok(())
    }
}

/// Expert-readable explanation of the currently bound route. It is an
/// observation, not part of Plan identity or an authority to widen it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteDecision {
    pub decision_id: String,
    pub plan_id: PlanId,
    pub plan_hash: ContentHash,
    pub observed_at_ms: i64,
    pub routes: Vec<RouteSelection>,
    #[serde(default)]
    pub missing_requirements: Vec<MissingRequirement>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub evidence_refs: Vec<ContentHash>,
}

impl RouteDecision {
    pub fn validate(&self) -> CoreResult<()> {
        if self.decision_id.trim().is_empty() {
            return Err(CoreError::validation("route decision needs a non-empty id"));
        }
        if self.observed_at_ms <= 0 {
            return Err(CoreError::validation(
                "route decision timestamp must be positive",
            ));
        }
        for route in &self.routes {
            route.validate()?;
        }
        for requirement in &self.missing_requirements {
            requirement.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteSelection {
    pub node_id: NodeId,
    pub capability: CapabilityId,
    pub provider_id: String,
    pub provider_version: String,
    pub available: bool,
}

impl RouteSelection {
    fn validate(&self) -> CoreResult<()> {
        if self.provider_id.trim().is_empty() || self.provider_version.trim().is_empty() {
            return Err(CoreError::validation(
                "route selection needs a provider id and version",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissingRequirement {
    #[serde(default)]
    pub node_id: Option<NodeId>,
    pub code: String,
    pub detail: String,
}

impl MissingRequirement {
    fn validate(&self) -> CoreResult<()> {
        if self.code.trim().is_empty() || self.detail.trim().is_empty() {
            return Err(CoreError::validation(
                "missing requirement needs a code and detail",
            ));
        }
        Ok(())
    }
}

impl PlanContract {
    pub fn canonical_hash(&self) -> CoreResult<ContentHash> {
        ContentHash::new(canonical_hash(self)?)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != PLAN_SCHEMA_VERSION {
            return Err(CoreError::new(
                ErrorCode::UnsupportedSchemaVersion,
                format!(
                    "plan schema version {} is not supported; expected {}",
                    self.schema_version, PLAN_SCHEMA_VERSION
                ),
            ));
        }
        match (&self.purpose, &self.body) {
            (
                PlanPurpose::Import
                | PlanPurpose::Proxy
                | PlanPurpose::Probe
                | PlanPurpose::Preview
                | PlanPurpose::MediaOp,
                PlanBody::Operation(spec),
            ) => {
                if matches!(self.purpose, PlanPurpose::Import)
                    && spec.operation_kind != OperationKind::Import
                    || matches!(self.purpose, PlanPurpose::Proxy)
                        && spec.operation_kind != OperationKind::Proxy
                    || matches!(self.purpose, PlanPurpose::Probe)
                        && spec.operation_kind != OperationKind::Probe
                    || matches!(self.purpose, PlanPurpose::Preview)
                        && spec.operation_kind != OperationKind::Preview
                    || matches!(self.purpose, PlanPurpose::MediaOp)
                        && spec.operation_kind != OperationKind::MediaOp
                {
                    return Err(CoreError::new(
                        ErrorCode::PlanStructure,
                        "operation plan purpose and operation_kind must match",
                    ));
                }
            }
            (PlanPurpose::Prepare, PlanBody::Preparation(_)) => {}
            (PlanPurpose::Production, PlanBody::Production(spec)) => {
                if self.scope.project_id().is_none() {
                    return Err(CoreError::new(
                        ErrorCode::InvalidPlanScope,
                        "Production plans require Project scope",
                    ));
                }
                let _ = &spec.revision_id;
            }
            (_, PlanBody::Production(_)) => {
                return Err(CoreError::new(
                    ErrorCode::InvalidPlanScope,
                    "Production plans require purpose=production",
                ));
            }
            (PlanPurpose::Production, _) => {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    "production purpose requires a production body",
                ));
            }
            _ => {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    "plan purpose and body kind must match",
                ));
            }
        }
        if self.compiler_version.trim().is_empty() || self.rule_version.trim().is_empty() {
            return Err(CoreError::new(
                ErrorCode::PlanStructure,
                "compiler_version and rule_version must be non-empty",
            ));
        }
        self.resource_limits.validate()?;
        if self.cost_upper_bound < 0 {
            return Err(CoreError::new(
                ErrorCode::PlanStructure,
                "cost_upper_bound must not be negative",
            ));
        }
        for destination in &self.approved_data_destinations {
            if destination.trim().is_empty() {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    "approved destination must not be empty",
                ));
            }
        }
        self.graph.validate()?;
        if self.graph.nodes.is_empty() {
            return Err(CoreError::new(
                ErrorCode::PlanStructure,
                "plan graph must contain at least one node",
            ));
        }
        let mut node_ids = HashSet::new();
        for node in &self.graph.nodes {
            if !node_ids.insert(node.node_id.clone()) {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    format!("duplicate graph node {}", node.node_id),
                ));
            }
            if node.capability != node.parameters.capability() {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    format!(
                        "node {} capability does not match parameter type",
                        node.node_id
                    ),
                ));
            }
            validate_output_contract(&node.output_contract, &node.node_id)?;
            let binding = self.node_bindings.get(&node.node_id).ok_or_else(|| {
                CoreError::new(
                    ErrorCode::PlanStructure,
                    format!("node {} has no approved binding", node.node_id),
                )
            })?;
            if binding.capability != node.capability {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    format!("node {} binding capability mismatch", node.node_id),
                ));
            }
            let provider = self
                .provider_builds
                .get(&binding.provider_id)
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::PlanStructure,
                        format!(
                            "node {} binding references missing provider {}",
                            node.node_id, binding.provider_id
                        ),
                    )
                })?;
            if provider.version != binding.provider_version {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    format!("node {} binding provider version mismatch", node.node_id),
                ));
            }
            if let NodeParameters::RenderScene2D { spec } = &node.parameters {
                if spec.width == 0 || spec.height == 0 {
                    return Err(CoreError::new(
                        ErrorCode::PlanStructure,
                        "render spec dimensions must be positive",
                    ));
                }
                if spec.fonts.is_empty() {
                    return Err(CoreError::new(
                        ErrorCode::PlanStructure,
                        "render spec requires at least one font resource",
                    ));
                }
                spec.fps.validate()?;
                if spec.frame_range.frame_count == 0 {
                    return Err(CoreError::new(
                        ErrorCode::PlanStructure,
                        "render spec frame count must be positive",
                    ));
                }
            }
        }
        if self.node_bindings.len() != node_ids.len() {
            return Err(CoreError::new(
                ErrorCode::PlanStructure,
                "node_bindings must contain exactly the graph nodes",
            ));
        }
        let mut fallback_nodes = HashSet::new();
        let mut previous: Option<&NodeId> = None;
        for rule in &self.fallback_allowlist {
            if !node_ids.contains(&rule.node_id) {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    format!("fallback rule references unknown node {}", rule.node_id),
                ));
            }
            if !fallback_nodes.insert(rule.node_id.clone()) {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    format!("fallback rule repeats node {}", rule.node_id),
                ));
            }
            if let Some(prev) = previous {
                if prev >= &rule.node_id {
                    return Err(CoreError::new(
                        ErrorCode::PlanStructure,
                        "fallback_allowlist must be sorted by node_id",
                    ));
                }
            }
            previous = Some(&rule.node_id);
        }
        if let PlanBody::Production(_) = &self.body {
            if !self
                .graph
                .nodes
                .iter()
                .any(|node| node.capability == CapabilityId::Scene2DRender)
                || !self
                    .graph
                    .nodes
                    .iter()
                    .any(|node| node.capability == CapabilityId::MediaCompose)
            {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    "M0 production plans require scene2d.render and media.compose nodes",
                ));
            }
        }
        Ok(())
    }
}

impl MediaGraph {
    pub fn validate(&self) -> CoreResult<()> {
        if self.nodes.len() > MAX_PLAN_NODES {
            return Err(CoreError::new(
                ErrorCode::PlanLimitReached,
                format!("plan node limit {MAX_PLAN_NODES} exceeded"),
            ));
        }
        let mut ids = HashSet::new();
        for node in &self.nodes {
            if !ids.insert(node.node_id.clone()) {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    format!("duplicate graph node {}", node.node_id),
                ));
            }
        }
        let mut previous: Option<&NodeId> = None;
        for node in &self.nodes {
            if let Some(prev) = previous {
                if prev >= &node.node_id {
                    return Err(CoreError::new(
                        ErrorCode::PlanStructure,
                        "graph nodes must be sorted by node_id",
                    ));
                }
            }
            previous = Some(&node.node_id);
        }
        let mut seen_edges = BTreeSet::new();
        for edge in &self.edges {
            if !ids.contains(&edge.from) || !ids.contains(&edge.to) {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    "graph edge references an unknown node",
                ));
            }
            let from_node = self
                .nodes
                .iter()
                .find(|node| node.node_id == edge.from)
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::PlanStructure,
                        "graph edge source node disappeared",
                    )
                })?;
            let to_node = self
                .nodes
                .iter()
                .find(|node| node.node_id == edge.to)
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::PlanStructure,
                        "graph edge target node disappeared",
                    )
                })?;
            // M0 has one typed edge: RenderScene2D frames -> MediaCompose frames.
            // Unknown ports and implicit conversions are rejected rather than
            // silently passing arbitrary strings through the graph.
            if !matches!(
                (&from_node.parameters, edge.from_port.as_str()),
                (NodeParameters::RenderScene2D { .. }, "frames")
            ) {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    format!(
                        "node {} has no typed output port {}",
                        from_node.node_id, edge.from_port
                    ),
                ));
            }
            if !matches!(
                (&to_node.parameters, edge.to_port.as_str()),
                (NodeParameters::MediaCompose { .. }, "frames")
            ) {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    format!(
                        "node {} has no typed input port {}",
                        to_node.node_id, edge.to_port
                    ),
                ));
            }
            if edge.from == edge.to {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    "graph cannot contain a self edge",
                ));
            }
            if edge.from_port.trim().is_empty() || edge.to_port.trim().is_empty() {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    "graph edge ports must not be empty",
                ));
            }
            if !seen_edges.insert((
                edge.from.clone(),
                edge.to.clone(),
                edge.from_port.clone(),
                edge.to_port.clone(),
            )) {
                return Err(CoreError::new(
                    ErrorCode::PlanStructure,
                    "duplicate graph edge",
                ));
            }
        }
        let mut adjacency: HashMap<&NodeId, Vec<&NodeId>> = HashMap::new();
        for edge in &self.edges {
            adjacency.entry(&edge.from).or_default().push(&edge.to);
        }
        let mut visit_state: HashMap<&NodeId, u8> = HashMap::new();
        for node in &self.nodes {
            let depth = graph_depth(&node.node_id, &adjacency, &mut visit_state)?;
            if depth > MAX_PLAN_DEPTH {
                return Err(CoreError::new(
                    ErrorCode::PlanLimitReached,
                    format!("plan graph depth limit {MAX_PLAN_DEPTH} exceeded"),
                ));
            }
        }
        Ok(())
    }
}

fn graph_depth<'a>(
    node: &'a NodeId,
    adjacency: &HashMap<&'a NodeId, Vec<&'a NodeId>>,
    state: &mut HashMap<&'a NodeId, u8>,
) -> CoreResult<usize> {
    match state.get(node) {
        Some(1) => {
            return Err(CoreError::new(
                ErrorCode::PlanStructure,
                "plan graph contains a cycle",
            ));
        }
        Some(2) => return Ok(0),
        _ => {}
    }
    state.insert(node, 1);
    let mut maximum = 0;
    if let Some(children) = adjacency.get(node) {
        for child in children {
            let depth = graph_depth(child, adjacency, state)?;
            maximum = maximum.max(depth.saturating_add(1));
        }
    }
    state.insert(node, 2);
    Ok(maximum)
}

fn validate_output_contract(contract: &OutputContract, node_id: &NodeId) -> CoreResult<()> {
    if contract.media_type.trim().is_empty() {
        return Err(CoreError::new(
            ErrorCode::PlanStructure,
            format!("node {node_id} has an empty output media type"),
        ));
    }
    if contract.width == Some(0) || contract.height == Some(0) || contract.frame_count == Some(0) {
        return Err(CoreError::new(
            ErrorCode::PlanStructure,
            format!("node {node_id} output dimensions/frame count must be positive"),
        ));
    }
    if let Some(fps) = contract.fps {
        fps.validate()?;
    }
    Ok(())
}

impl PlanEnvelope {
    pub fn new(plan_id: PlanId, contract: PlanContract) -> CoreResult<Self> {
        contract.validate()?;
        let hash = contract.canonical_hash()?;
        Ok(Self {
            plan_id,
            contract,
            canonical_plan_hash: hash,
        })
    }

    pub fn verify_hash(&self) -> CoreResult<()> {
        let actual = self.contract.canonical_hash()?;
        if actual != self.canonical_plan_hash {
            return Err(CoreError::new(
                ErrorCode::PlanStructure,
                "canonical plan hash does not match the contract",
            ));
        }
        Ok(())
    }
}

/// Conservative declared dependency record used by execution/cache code. It
/// never participates in plan identity; observed reads are recorded separately.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DependencyRef {
    pub kind: String,
    pub id: String,
    pub content_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DependencyManifest {
    pub schema_version: u32,
    pub plan_node_id: NodeId,
    pub refs: Vec<DependencyRef>,
    pub spec_hash: ContentHash,
    pub provider_fingerprint: String,
    pub output_contract_hash: ContentHash,
    pub upstream_hashes: Vec<ContentHash>,
}

impl DependencyManifest {
    /// Conservative cache key built only from the declared dependency manifest.
    /// Observed reads are audit data and must not participate in this key.
    pub fn cache_key(&self) -> CoreResult<String> {
        let mut normalized = self.clone();
        normalized.refs.sort_by(|left, right| {
            (
                left.kind.as_str(),
                left.id.as_str(),
                left.content_hash.as_str(),
            )
                .cmp(&(
                    right.kind.as_str(),
                    right.id.as_str(),
                    right.content_hash.as_str(),
                ))
        });
        normalized
            .upstream_hashes
            .sort_by(|left, right| left.as_str().cmp(right.as_str()));
        canonical_hash(&normalized)
    }
}
