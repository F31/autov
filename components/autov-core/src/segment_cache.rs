//! Conservative, dependency-keyed segment cache (6.6 contract slice).
//!
//! Entries are addressed only by `DependencyManifest::cache_key()`; observed
//! reads are deliberately not accepted by this API. This module does not
//! persist or execute jobs yet.

use autov_contracts::content::ContentHash;
use autov_contracts::error::CoreResult;
use autov_contracts::plan::{DependencyManifest, DependencyRef, NodeParameters, PlanEnvelope};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentCacheEntry {
    pub key: String,
    pub plan_node_id: String,
    pub content_hash: ContentHash,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SegmentCacheStats {
    pub hits: u64,
    pub misses: u64,
}

#[derive(Debug, Default)]
pub struct SegmentCache {
    entries: HashMap<String, SegmentCacheEntry>,
    stats: SegmentCacheStats,
}

/// Build a conservative declared-dependency manifest from a compiled plan.
/// This reads only the immutable PlanContract; it does not observe runtime
/// reads and therefore cannot feed observed dependencies back into the key.
pub fn manifest_from_plan(plan: &PlanEnvelope) -> CoreResult<Option<DependencyManifest>> {
    let Some((node_id, spec, output_contract)) =
        plan.contract
            .graph
            .nodes
            .iter()
            .find_map(|node| match &node.parameters {
                NodeParameters::RenderScene2D { spec } => {
                    Some((node.node_id.clone(), spec.as_ref(), &node.output_contract))
                }
                _ => None,
            })
    else {
        return Ok(None);
    };
    let mut refs = Vec::new();
    for (id, hash) in &plan.contract.input_asset_hashes {
        refs.push(DependencyRef {
            kind: "asset".to_owned(),
            id: id.clone(),
            content_hash: hash.clone(),
        });
    }
    for font in &spec.fonts {
        refs.push(DependencyRef {
            kind: "font".to_owned(),
            id: font.family.clone(),
            content_hash: font.sha256.clone(),
        });
    }
    let provider_fingerprint = autov_contracts::canonical::canonical_hash(&(
        &plan.contract.provider_builds,
        &plan.contract.adapter_hashes,
        &plan.contract.compiler_version,
        &plan.contract.rule_version,
    ))?;
    let spec_hash = autov_contracts::canonical::canonical_hash(spec)?;
    let output_contract_hash = autov_contracts::canonical::canonical_hash(output_contract)?;
    Ok(Some(DependencyManifest {
        schema_version: 1,
        plan_node_id: node_id,
        refs,
        spec_hash: ContentHash::new(spec_hash)?,
        provider_fingerprint,
        output_contract_hash: ContentHash::new(output_contract_hash)?,
        upstream_hashes: plan.contract.input_asset_hashes.values().cloned().collect(),
    }))
}

/// Conservative whole-plan manifest for production caching: the plan's
/// canonical hash covers every node/spec/output, while assets and fonts are
/// listed as explicit refs. Observed reads remain audit-only.
pub fn manifest_from_production_plan(
    plan: &PlanEnvelope,
) -> CoreResult<Option<DependencyManifest>> {
    let mut refs = Vec::new();
    let mut render_node_id = None;
    for node in &plan.contract.graph.nodes {
        if let NodeParameters::RenderScene2D { spec } = &node.parameters {
            render_node_id.get_or_insert_with(|| node.node_id.clone());
            for font in &spec.fonts {
                refs.push(DependencyRef {
                    kind: "font".to_owned(),
                    id: font.family.clone(),
                    content_hash: font.sha256.clone(),
                });
            }
        }
    }
    let Some(render_node_id) = render_node_id else {
        return Ok(None);
    };
    for (id, hash) in &plan.contract.input_asset_hashes {
        refs.push(DependencyRef {
            kind: "asset".to_owned(),
            id: id.clone(),
            content_hash: hash.clone(),
        });
    }
    let provider_fingerprint = autov_contracts::canonical::canonical_hash(&(
        &plan.contract.provider_builds,
        &plan.contract.adapter_hashes,
        &plan.contract.compiler_version,
        &plan.contract.rule_version,
        &plan.contract.relevant_capability_snapshot_hash,
    ))?;
    let output_contracts = plan
        .contract
        .graph
        .nodes
        .iter()
        .map(|node| &node.output_contract)
        .collect::<Vec<_>>();
    Ok(Some(DependencyManifest {
        schema_version: 1,
        plan_node_id: render_node_id,
        refs,
        spec_hash: plan.canonical_plan_hash.clone(),
        provider_fingerprint,
        output_contract_hash: ContentHash::new(autov_contracts::canonical::canonical_hash(
            &output_contracts,
        )?)?,
        upstream_hashes: plan.contract.input_asset_hashes.values().cloned().collect(),
    }))
}

/// Node-level manifest for a future Worker segment cache. It deliberately does
/// not use the whole-plan canonical hash; unrelated node changes therefore do
/// not invalidate this node's key. Upstream hashes are derived from declared
/// graph-node parameters until executed upstream NodeResults are available.
pub fn manifest_for_node(
    plan: &PlanEnvelope,
    node_id: &autov_contracts::ids::NodeId,
) -> CoreResult<Option<DependencyManifest>> {
    let Some(node) = plan
        .contract
        .graph
        .nodes
        .iter()
        .find(|node| &node.node_id == node_id)
    else {
        return Ok(None);
    };
    let mut refs = Vec::new();
    let mut segment_spec_hash_value = None;
    if let NodeParameters::RenderScene2D { spec } = &node.parameters {
        for font in &spec.fonts {
            refs.push(DependencyRef {
                kind: "font".to_owned(),
                id: font.family.clone(),
                content_hash: font.sha256.clone(),
            });
        }
        let (value, assets) = segment_spec_hash(spec)?;
        segment_spec_hash_value = Some(value);
        for (asset_id, content_hash) in assets {
            refs.push(DependencyRef {
                kind: "asset".to_owned(),
                id: asset_id,
                content_hash,
            });
        }
    }
    for (id, hash) in &plan.contract.input_asset_hashes {
        refs.push(DependencyRef {
            kind: "asset".to_owned(),
            id: id.clone(),
            content_hash: hash.clone(),
        });
    }
    let binding = plan.contract.node_bindings.get(node_id);
    let provider_fingerprint = autov_contracts::canonical::canonical_hash(&(
        &plan.contract.provider_builds,
        &plan.contract.adapter_hashes,
        &plan.contract.compiler_version,
        &plan.contract.rule_version,
        &plan.contract.relevant_capability_snapshot_hash,
        binding,
    ))?;
    let mut upstream_hashes = Vec::new();
    for edge in &plan.contract.graph.edges {
        if &edge.to == node_id {
            if let Some(upstream) = plan
                .contract
                .graph
                .nodes
                .iter()
                .find(|candidate| candidate.node_id == edge.from)
            {
                upstream_hashes.push(ContentHash::new(
                    autov_contracts::canonical::canonical_hash(&upstream.parameters)?,
                )?);
            }
        }
    }
    let spec_hash = match segment_spec_hash_value {
        Some(value) => value,
        None => ContentHash::new(autov_contracts::canonical::canonical_hash(
            &node.parameters,
        )?)?,
    };
    Ok(Some(DependencyManifest {
        schema_version: 1,
        plan_node_id: node_id.clone(),
        refs,
        spec_hash,
        provider_fingerprint,
        output_contract_hash: ContentHash::new(autov_contracts::canonical::canonical_hash(
            &node.output_contract,
        )?)?,
        upstream_hashes,
    }))
}

fn scoped_render_composition(
    spec: &autov_contracts::capability::RenderSpec,
) -> CoreResult<(
    autov_contracts::composition::Composition,
    autov_contracts::composition::ResolvedTimeline,
)> {
    let mut scene_ids = BTreeSet::new();
    let mut placements = Vec::new();
    for placement in &spec.timeline.placements {
        let interval = autov_contracts::time::TimeInterval::new(placement.start, placement.end)?;
        let range = autov_contracts::time::frame_range(interval, spec.fps)?;
        if range.first_frame < spec.frame_range.end_frame_exclusive
            && spec.frame_range.first_frame < range.end_frame_exclusive
        {
            scene_ids.insert(placement.scene_id.clone());
            placements.push(placement.clone());
        }
    }
    let mut composition = spec.composition.clone();
    composition
        .scenes
        .retain(|scene| scene_ids.contains(&scene.id));
    let mut timeline = spec.timeline.clone();
    timeline.placements = placements;
    Ok((composition, timeline))
}

fn segment_spec_hash(
    spec: &autov_contracts::capability::RenderSpec,
) -> CoreResult<(ContentHash, Vec<(String, ContentHash)>)> {
    let (composition, timeline) = scoped_render_composition(spec)?;
    let assets = crate::content_refs::composition_asset_refs(&composition)
        .into_iter()
        .map(|asset| (asset.asset_id.as_str().to_owned(), asset.content_hash))
        .collect();
    Ok((
        ContentHash::new(autov_contracts::canonical::canonical_hash(&(
            spec.schema_version,
            &composition,
            &timeline,
            spec.frame_range,
            spec.fps,
            spec.width,
            spec.height,
            &spec.fonts,
        ))?)?,
        assets,
    ))
}

/// Dependencies actually consumed by a render node's input. This is used only
/// for execution audit and undeclared-dependency detection; the cache key is
/// still built exclusively from the pre-execution DependencyManifest.
pub fn observed_dependencies_for_node(
    plan: &PlanEnvelope,
    node_id: &autov_contracts::ids::NodeId,
) -> CoreResult<Vec<DependencyRef>> {
    let Some(node) = plan
        .contract
        .graph
        .nodes
        .iter()
        .find(|node| &node.node_id == node_id)
    else {
        return Ok(Vec::new());
    };
    let NodeParameters::RenderScene2D { spec } = &node.parameters else {
        return Ok(Vec::new());
    };
    let mut observed = Vec::new();
    for font in &spec.fonts {
        observed.push(DependencyRef {
            kind: "font".to_owned(),
            id: font.family.clone(),
            content_hash: font.sha256.clone(),
        });
    }
    let (composition, _) = scoped_render_composition(spec)?;
    for asset in crate::content_refs::composition_asset_refs(&composition) {
        observed.push(DependencyRef {
            kind: "asset".to_owned(),
            id: asset.asset_id.as_str().to_owned(),
            content_hash: asset.content_hash,
        });
    }
    for (id, content_hash) in &plan.contract.input_asset_hashes {
        observed.push(DependencyRef {
            kind: "asset".to_owned(),
            id: id.clone(),
            content_hash: content_hash.clone(),
        });
    }
    Ok(observed)
}

pub fn has_undeclared_dependencies(
    manifest: &DependencyManifest,
    observed: &[DependencyRef],
) -> bool {
    observed.iter().any(|observed| {
        !manifest.refs.iter().any(|declared| {
            declared.kind == observed.kind
                && declared.id == observed.id
                && declared.content_hash == observed.content_hash
        })
    })
}

pub fn segment_asset_refs_for_node(
    plan: &PlanEnvelope,
    node_id: &autov_contracts::ids::NodeId,
) -> CoreResult<Vec<autov_contracts::content::AssetRef>> {
    let Some(node) = plan
        .contract
        .graph
        .nodes
        .iter()
        .find(|node| &node.node_id == node_id)
    else {
        return Ok(Vec::new());
    };
    let NodeParameters::RenderScene2D { spec } = &node.parameters else {
        return Ok(Vec::new());
    };
    let (composition, _) = scoped_render_composition(spec)?;
    Ok(crate::content_refs::composition_asset_refs(&composition))
}

impl SegmentCache {
    pub fn lookup(
        &mut self,
        manifest: &DependencyManifest,
    ) -> CoreResult<Option<&SegmentCacheEntry>> {
        let key = manifest.cache_key()?;
        if self.entries.contains_key(&key) {
            self.stats.hits += 1;
        } else {
            self.stats.misses += 1;
        }
        Ok(self.entries.get(&key))
    }

    pub fn record(
        &mut self,
        manifest: &DependencyManifest,
        content_hash: ContentHash,
    ) -> CoreResult<String> {
        let key = manifest.cache_key()?;
        self.entries.insert(
            key.clone(),
            SegmentCacheEntry {
                key: key.clone(),
                plan_node_id: manifest.plan_node_id.as_str().to_owned(),
                content_hash,
            },
        );
        Ok(key)
    }

    pub fn stats(&self) -> SegmentCacheStats {
        self.stats
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autov_contracts::content::ContentHash;
    use autov_contracts::ids::NodeId;
    use autov_contracts::plan::DependencyRef;

    fn manifest(node: &str, spec: &[u8], provider: &str, font_hash: &[u8]) -> DependencyManifest {
        DependencyManifest {
            schema_version: 1,
            plan_node_id: NodeId::new(node).expect("node id"),
            refs: vec![DependencyRef {
                kind: "font".to_owned(),
                id: "font-1".to_owned(),
                content_hash: ContentHash::from_bytes(font_hash),
            }],
            spec_hash: ContentHash::from_bytes(spec),
            provider_fingerprint: provider.to_owned(),
            output_contract_hash: ContentHash::from_bytes(b"output"),
            upstream_hashes: Vec::new(),
        }
    }

    #[test]
    fn independent_segments_reuse_while_modified_segment_misses() {
        let mut cache = SegmentCache::default();
        let a = manifest("scene-a", b"spec-a", "provider-v1", b"font-v1");
        let b = manifest("scene-b", b"spec-b", "provider-v1", b"font-v1");
        let a_key = cache
            .record(&a, ContentHash::from_bytes(b"artifact-a"))
            .expect("record a");
        cache
            .record(&b, ContentHash::from_bytes(b"artifact-b"))
            .expect("record b");
        assert_eq!(
            cache.lookup(&a).expect("lookup a").map(|e| e.key.clone()),
            Some(a_key)
        );
        let a_changed = manifest("scene-a", b"spec-a-v2", "provider-v1", b"font-v1");
        assert!(cache
            .lookup(&a_changed)
            .expect("lookup changed a")
            .is_none());
        assert!(cache.lookup(&b).expect("lookup b").is_some());
        assert_eq!(cache.stats(), SegmentCacheStats { hits: 2, misses: 1 });
    }

    #[test]
    fn provider_and_font_changes_invalidate_via_key() {
        let mut cache = SegmentCache::default();
        let base = manifest("scene-a", b"spec-a", "provider-v1", b"font-v1");
        cache
            .record(&base, ContentHash::from_bytes(b"artifact"))
            .expect("record");
        let provider_changed = manifest("scene-a", b"spec-a", "provider-v2", b"font-v1");
        let font_changed = manifest("scene-a", b"spec-a", "provider-v1", b"font-v2");
        assert!(cache.lookup(&provider_changed).expect("lookup").is_none());
        assert!(cache.lookup(&font_changed).expect("lookup").is_none());
        assert!(cache.lookup(&base).expect("lookup").is_some());
        assert_eq!(cache.stats().misses, 2);
    }
}
