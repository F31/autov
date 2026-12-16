use autov_contracts::capability::{CapabilityId, FileSource, MediaProbeRequest, ProviderBuild};
use autov_contracts::content::{ArtifactKind, ContentHash};
use autov_contracts::ids::{NodeId, PlanId, WorkspaceId};
use autov_contracts::plan::{
    EffectKind, GraphNode, InputRef, MediaGraph, NodeBinding, NodeParameters, OperationKind,
    OperationSpec, OutputContract, PlanBody, PlanContract, PlanEnvelope, PlanPurpose, PlanScope,
    ResourceLimits, PLAN_SCHEMA_VERSION,
};
use std::collections::{BTreeMap, BTreeSet};

fn probe_contract() -> PlanContract {
    let source = FileSource {
        path: "fixture.mp4".to_owned(),
        content_hash: ContentHash::from_bytes(b"source"),
        byte_len: 7,
    };
    let node_id = NodeId::new("probe-1").expect("id");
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
    let mut node_bindings = BTreeMap::new();
    node_bindings.insert(
        node_id,
        NodeBinding {
            capability: CapabilityId::MediaProbe,
            provider_id: "test-ffmpeg".to_owned(),
            provider_version: "0.1.0".to_owned(),
        },
    );
    let mut provider_builds = BTreeMap::new();
    provider_builds.insert(
        "test-ffmpeg".to_owned(),
        ProviderBuild {
            provider_id: "test-ffmpeg".to_owned(),
            version: "0.1.0".to_owned(),
            build_hash: ContentHash::from_bytes(b"provider"),
        },
    );
    let mut input_asset_hashes = BTreeMap::new();
    input_asset_hashes.insert("source".to_owned(), source.content_hash.clone());
    PlanContract {
        schema_version: PLAN_SCHEMA_VERSION,
        scope: PlanScope::Workspace {
            workspace_id: WorkspaceId::new("default").expect("id"),
        },
        purpose: PlanPurpose::Probe,
        body: PlanBody::Operation(OperationSpec {
            operation_kind: OperationKind::Probe,
            input_refs: vec![InputRef::File(source)],
            output_contract,
        }),
        compiler_version: "test-1".to_owned(),
        rule_version: "test-rules-1".to_owned(),
        graph,
        node_bindings,
        fallback_allowlist: Vec::new(),
        input_asset_hashes,
        provider_builds,
        adapter_hashes: BTreeMap::new(),
        relevant_capability_snapshot_hash: ContentHash::from_bytes(b"snapshot"),
        effects: BTreeSet::from([EffectKind::LocalCompute]),
        approved_data_destinations: BTreeSet::new(),
        cost_upper_bound: 0,
        resource_limits: ResourceLimits::default(),
        expiry_ms: None,
    }
}

#[test]
fn plan_identity_excludes_plan_id_but_includes_scope_and_limits() {
    let contract = probe_contract();
    contract.validate().expect("valid probe plan");
    let first =
        PlanEnvelope::new(PlanId::new("plan-a").expect("id"), contract.clone()).expect("envelope");
    let second =
        PlanEnvelope::new(PlanId::new("plan-b").expect("id"), contract.clone()).expect("envelope");
    assert_eq!(first.canonical_plan_hash, second.canonical_plan_hash);
    let mut changed = contract;
    changed.cost_upper_bound = 1;
    assert_ne!(
        first.contract.canonical_hash().expect("hash"),
        changed.canonical_hash().expect("hash")
    );
}

#[test]
fn canonical_plan_hash_is_stable_for_the_same_contract() {
    let contract = probe_contract();
    let hash = contract.canonical_hash().expect("hash");
    assert_eq!(
        hash,
        probe_contract().canonical_hash().expect("same contract")
    );
}
