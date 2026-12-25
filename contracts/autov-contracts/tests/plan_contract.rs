use autov_contracts::capability::{CapabilityId, FileSource, MediaProbeRequest, ProviderBuild};
use autov_contracts::content::{ArtifactKind, ContentHash};
use autov_contracts::error::ErrorCode;
use autov_contracts::ids::{JobId, NodeId, PlanId, WorkspaceId};
use autov_contracts::job::ExecutionRecord;
use autov_contracts::plan::{
    DependencyManifest, DependencyRef, EffectKind, GraphNode, InputRef, MediaGraph, NodeBinding,
    NodeParameters, OperationKind, OperationSpec, OutputContract, PlanBody, PlanContract,
    PlanEnvelope, PlanEstimate, PlanPurpose, PlanScope, PreparationKind, PreparationSpec,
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
fn resource_limits_reject_zero_or_unbounded_cpu_and_worker_values() {
    let mut contract = probe_contract();
    contract.resource_limits.cpu_cores = 0;
    assert_eq!(
        contract
            .validate()
            .expect_err("cpu cores must be bounded")
            .code,
        ErrorCode::ValidationFailed
    );
    let mut contract = probe_contract();
    contract.resource_limits.cpu_cores = 257;
    assert_eq!(
        contract
            .validate()
            .expect_err("cpu cores must be bounded")
            .code,
        ErrorCode::ValidationFailed
    );
    let mut contract = probe_contract();
    contract.resource_limits.max_workers = 0;
    assert_eq!(
        contract
            .validate()
            .expect_err("max workers must be bounded")
            .code,
        ErrorCode::ValidationFailed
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

#[test]
fn c05_fixed_plan_hash_vectors_are_stable() {
    let first = probe_contract();
    assert_eq!(
        first.canonical_hash().expect("hash").as_str(),
        "75a39dfec9ba271a183e942373b5a13052c66f0876839939b1ec7a7664876f68"
    );
    let mut second = probe_contract();
    second.cost_upper_bound = 125_000;
    second
        .approved_data_destinations
        .insert("https://example.invalid/export".to_owned());
    second.expiry_ms = Some(1_700_000_000_000);
    assert_eq!(
        second.canonical_hash().expect("hash").as_str(),
        "f3450f4f721e53ab5530eab7027f7257afeb6a1a2f5f3d31ef672a3271060f6f"
    );
}

#[test]
fn preparation_plan_uses_the_same_typed_envelope() {
    let mut contract = probe_contract();
    let PlanBody::Operation(operation) = contract.body.clone() else {
        panic!("expected operation test fixture");
    };
    contract.purpose = PlanPurpose::Prepare;
    contract.body = PlanBody::Preparation(PreparationSpec {
        preparation_kind: PreparationKind::Generic,
        input_refs: operation.input_refs,
        candidate_output_contract: operation.output_contract,
        adoption_target_base_revision: None,
    });
    contract.validate().expect("preparation plan validates");
}

#[test]
fn estimates_and_execution_observations_do_not_change_plan_identity() {
    let contract = probe_contract();
    let envelope = PlanEnvelope::new(PlanId::new("plan-observation").expect("id"), contract)
        .expect("envelope");
    let estimate = PlanEstimate {
        estimate_id: "estimate-1".to_owned(),
        plan_id: envelope.plan_id.clone(),
        plan_hash: envelope.canonical_plan_hash.clone(),
        observed_at_ms: 1_700_000_000_000,
        estimator_version: "estimator-1".to_owned(),
        estimated_duration_ms: Some(3_000),
        peak_memory_mb: Some(512),
        cost_estimate: 0,
        cache_candidates: Vec::new(),
        confidence: 80,
        warnings: Vec::new(),
        evidence_refs: Vec::new(),
    };
    estimate.validate().expect("valid estimate");
    let execution = ExecutionRecord {
        job_id: JobId::new("job-observation").expect("job id"),
        plan_hash: envelope.canonical_plan_hash.clone(),
        node_id: NodeId::new("probe-1").expect("node id"),
        attempt_no: 1,
        lease_epoch: 1,
        actual_provider: "test-ffmpeg".to_owned(),
        actual_route: "local".to_owned(),
        actual_cache_hit: false,
        input_output_hashes: vec![envelope.canonical_plan_hash.clone()],
        actual_duration_ms: Some(42),
        resource_use: Some("test".to_owned()),
        billed_or_unknown_cost: 0,
        cost_unknown: false,
        diagnostic_refs: Vec::new(),
        observed_dependencies: Vec::new(),
        cache_undeclared: false,
    };
    assert_eq!(estimate.plan_hash, envelope.canonical_plan_hash);
    assert_eq!(execution.plan_hash, envelope.canonical_plan_hash);
    assert_eq!(
        envelope.canonical_plan_hash,
        envelope.contract.canonical_hash().expect("same plan hash")
    );
}

#[test]
fn dependency_manifest_round_trips_without_entering_plan_identity() {
    let plan_hash = probe_contract().canonical_hash().expect("hash");
    let manifest = DependencyManifest {
        schema_version: 1,
        plan_node_id: NodeId::new("probe-1").expect("id"),
        refs: vec![DependencyRef {
            kind: "source".to_owned(),
            id: "source-file".to_owned(),
            content_hash: ContentHash::from_bytes(b"source"),
        }],
        spec_hash: plan_hash.clone(),
        provider_fingerprint: "test-ffmpeg-0.1.0".to_owned(),
        output_contract_hash: ContentHash::from_bytes(b"output-contract"),
        upstream_hashes: Vec::new(),
    };
    let json = serde_json::to_string(&manifest).expect("manifest serializes");
    let decoded: DependencyManifest = serde_json::from_str(&json).expect("manifest deserializes");
    assert_eq!(decoded, manifest);
    assert_eq!(probe_contract().canonical_hash().expect("hash"), plan_hash);
}

#[test]
fn dependency_manifest_cache_key_uses_only_normalized_declared_dependencies() {
    use autov_contracts::content::ContentHash;
    use autov_contracts::ids::NodeId;
    use autov_contracts::plan::{DependencyManifest, DependencyRef};

    let base = DependencyManifest {
        schema_version: 1,
        plan_node_id: NodeId::new("probe-1").expect("id"),
        refs: vec![
            DependencyRef {
                kind: "asset".to_owned(),
                id: "asset-1".to_owned(),
                content_hash: ContentHash::from_bytes(b"asset"),
            },
            DependencyRef {
                kind: "font".to_owned(),
                id: "font-1".to_owned(),
                content_hash: ContentHash::from_bytes(b"font"),
            },
        ],
        spec_hash: ContentHash::from_bytes(b"spec"),
        provider_fingerprint: "provider-v1".to_owned(),
        output_contract_hash: ContentHash::from_bytes(b"output"),
        upstream_hashes: vec![
            ContentHash::from_bytes(b"upstream-b"),
            ContentHash::from_bytes(b"upstream-a"),
        ],
    };
    let mut reordered = base.clone();
    reordered.refs.reverse();
    reordered.upstream_hashes.reverse();
    assert_eq!(
        base.cache_key().expect("key"),
        reordered.cache_key().expect("key")
    );

    let mut changed_ref = base.clone();
    changed_ref.refs[0].content_hash = ContentHash::from_bytes(b"asset-changed");
    assert_ne!(
        base.cache_key().expect("key"),
        changed_ref.cache_key().expect("key")
    );

    let mut changed_spec = base.clone();
    changed_spec.spec_hash = ContentHash::from_bytes(b"spec-changed");
    assert_ne!(
        base.cache_key().expect("key"),
        changed_spec.cache_key().expect("key")
    );

    let mut changed_provider = base.clone();
    changed_provider.provider_fingerprint.push_str("-changed");
    assert_ne!(
        base.cache_key().expect("key"),
        changed_provider.cache_key().expect("key")
    );

    let mut changed_output = base.clone();
    changed_output.output_contract_hash = ContentHash::from_bytes(b"output-changed");
    assert_ne!(
        base.cache_key().expect("key"),
        changed_output.cache_key().expect("key")
    );

    let mut changed_upstream = base.clone();
    changed_upstream.upstream_hashes[0] = ContentHash::from_bytes(b"upstream-changed");
    assert_ne!(
        base.cache_key().expect("key"),
        changed_upstream.cache_key().expect("key")
    );
}
