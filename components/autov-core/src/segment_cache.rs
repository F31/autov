//! Conservative, dependency-keyed segment cache (6.6 contract slice).
//!
//! Entries are addressed only by `DependencyManifest::cache_key()`; observed
//! reads are deliberately not accepted by this API. This module does not
//! persist or execute jobs yet.

use autov_contracts::content::ContentHash;
use autov_contracts::error::CoreResult;
use autov_contracts::plan::DependencyManifest;
use std::collections::HashMap;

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
