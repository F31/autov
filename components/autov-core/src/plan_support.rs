use autov_contracts::capability::{
    CapabilityDescriptor, CapabilityId, CapabilitySnapshot, ProviderBuild,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult};
use autov_contracts::plan::NodeBinding;
use std::collections::BTreeMap;

pub const M0_RULE_VERSION: &str = "m0-fixed-topology-v1";
pub const PROVIDER_VERSION: &str = "0.1.0";
pub const SCENE2D_PROVIDER_ID: &str = "autov-providers-skia";
pub const FFMPEG_PROVIDER_ID: &str = "autov-providers-ffmpeg";
pub const SOURCE_FETCH_PROVIDER_ID: &str = "autov-providers-source-fetch";
pub const LOCAL_IMPORT_PROVIDER_ID: &str = "autov-providers-local-import";
/// Logical staging label recorded in an import Plan. The Host always replaces
/// it with a controlled per-attempt staging directory before calling a
/// provider; the label itself is never used as a filesystem path.
pub const SOURCE_FETCH_STAGING_LABEL: &str = "staging/source-fetch";
pub const LOCAL_IMPORT_STAGING_LABEL: &str = "staging/local-import";

pub fn default_provider_builds() -> BTreeMap<String, ProviderBuild> {
    let mut builds = BTreeMap::new();
    builds.insert(
        SCENE2D_PROVIDER_ID.to_owned(),
        ProviderBuild {
            provider_id: SCENE2D_PROVIDER_ID.to_owned(),
            version: PROVIDER_VERSION.to_owned(),
            build_hash: ContentHash::from_bytes(b"autov-providers-skia=0.1.0;skia-safe=0.159.0;m0"),
        },
    );
    builds.insert(
        FFMPEG_PROVIDER_ID.to_owned(),
        ProviderBuild {
            provider_id: FFMPEG_PROVIDER_ID.to_owned(),
            version: PROVIDER_VERSION.to_owned(),
            build_hash: ContentHash::from_bytes(b"autov-providers-ffmpeg=0.1.0;m0"),
        },
    );
    builds
}

pub fn capability_snapshot(
    provider_builds: &BTreeMap<String, ProviderBuild>,
) -> CoreResult<CapabilitySnapshot> {
    Ok(CapabilitySnapshot {
        schema_version: 1,
        capabilities: vec![
            CapabilityDescriptor {
                capability_id: CapabilityId::Scene2DRender,
                version: PROVIDER_VERSION.to_owned(),
                input_type: "RenderSpec".to_owned(),
                output_type: "FrameSequence".to_owned(),
                supports_cancel: true,
            },
            CapabilityDescriptor {
                capability_id: CapabilityId::MediaProbe,
                version: PROVIDER_VERSION.to_owned(),
                input_type: "FileSource".to_owned(),
                output_type: "MediaProbeResult".to_owned(),
                supports_cancel: false,
            },
            CapabilityDescriptor {
                capability_id: CapabilityId::MediaCompose,
                version: PROVIDER_VERSION.to_owned(),
                input_type: "FrameSequence".to_owned(),
                output_type: "VideoArtifact".to_owned(),
                supports_cancel: true,
            },
            CapabilityDescriptor {
                capability_id: CapabilityId::MediaOps,
                version: PROVIDER_VERSION.to_owned(),
                input_type: "MediaOpRequest".to_owned(),
                output_type: "MediaOpResult".to_owned(),
                supports_cancel: true,
            },
        ],
        provider_builds: provider_builds.values().cloned().collect(),
    })
}

pub fn source_fetch_provider_builds() -> BTreeMap<String, ProviderBuild> {
    let mut builds = default_provider_builds();
    builds.insert(
        SOURCE_FETCH_PROVIDER_ID.to_owned(),
        ProviderBuild {
            provider_id: SOURCE_FETCH_PROVIDER_ID.to_owned(),
            version: PROVIDER_VERSION.to_owned(),
            build_hash: ContentHash::from_bytes(
                b"autov-providers-source-fetch=0.1.0;glink=1;rustls=0.23.46",
            ),
        },
    );
    builds
}

pub fn source_fetch_capability_snapshot(
    provider_builds: &BTreeMap<String, ProviderBuild>,
) -> CoreResult<CapabilitySnapshot> {
    let mut snapshot = capability_snapshot(provider_builds)?;
    snapshot.capabilities.push(CapabilityDescriptor {
        capability_id: CapabilityId::SourceFetch,
        version: PROVIDER_VERSION.to_owned(),
        input_type: "SourceFetchRequest".to_owned(),
        output_type: "SourceFetchResult".to_owned(),
        supports_cancel: true,
    });
    Ok(snapshot)
}

pub fn local_import_provider_builds() -> BTreeMap<String, ProviderBuild> {
    let mut builds = default_provider_builds();
    builds.insert(
        LOCAL_IMPORT_PROVIDER_ID.to_owned(),
        ProviderBuild {
            provider_id: LOCAL_IMPORT_PROVIDER_ID.to_owned(),
            version: PROVIDER_VERSION.to_owned(),
            build_hash: ContentHash::from_bytes(
                b"autov-providers-local-import=0.1.0;skia-safe=0.159.0;ffmpeg=approved",
            ),
        },
    );
    builds
}

/// Current provider builds available to this Host. The M0 renderer/probe/compose
/// providers are always present; source fetch and local import remain optional.
pub fn available_provider_builds(
    has_source_fetch: bool,
    has_local_import: bool,
) -> BTreeMap<String, ProviderBuild> {
    let mut builds = if has_source_fetch {
        source_fetch_provider_builds()
    } else {
        default_provider_builds()
    };
    if has_local_import {
        if let Some(build) = local_import_provider_builds().get(LOCAL_IMPORT_PROVIDER_ID) {
            builds.insert(LOCAL_IMPORT_PROVIDER_ID.to_owned(), build.clone());
        }
    }
    builds
}

pub fn available_capability_snapshot(
    has_source_fetch: bool,
    has_local_import: bool,
) -> CoreResult<CapabilitySnapshot> {
    let builds = available_provider_builds(has_source_fetch, has_local_import);
    let mut snapshot = capability_snapshot(&builds)?;
    if has_source_fetch {
        snapshot.capabilities.push(CapabilityDescriptor {
            capability_id: CapabilityId::SourceFetch,
            version: PROVIDER_VERSION.to_owned(),
            input_type: "SourceFetchRequest".to_owned(),
            output_type: "SourceFetchResult".to_owned(),
            supports_cancel: true,
        });
    }
    if has_local_import {
        snapshot.capabilities.push(CapabilityDescriptor {
            capability_id: CapabilityId::ContentImport,
            version: PROVIDER_VERSION.to_owned(),
            input_type: "LocalImportRequest".to_owned(),
            output_type: "LocalImportResult".to_owned(),
            supports_cancel: true,
        });
    }
    Ok(snapshot)
}

pub fn all_provider_builds() -> BTreeMap<String, ProviderBuild> {
    available_provider_builds(true, true)
}

pub fn all_capability_snapshot() -> CoreResult<CapabilitySnapshot> {
    available_capability_snapshot(true, true)
}

pub fn provider_id_for_capability(capability: CapabilityId) -> &'static str {
    match capability {
        CapabilityId::Scene2DRender => SCENE2D_PROVIDER_ID,
        CapabilityId::MediaProbe | CapabilityId::MediaCompose | CapabilityId::MediaOps => {
            FFMPEG_PROVIDER_ID
        }
        CapabilityId::SourceFetch => SOURCE_FETCH_PROVIDER_ID,
        CapabilityId::ContentImport => LOCAL_IMPORT_PROVIDER_ID,
    }
}

pub fn local_import_capability_snapshot(
    provider_builds: &BTreeMap<String, ProviderBuild>,
) -> CoreResult<CapabilitySnapshot> {
    let mut snapshot = capability_snapshot(provider_builds)?;
    snapshot.capabilities.push(CapabilityDescriptor {
        capability_id: CapabilityId::ContentImport,
        version: PROVIDER_VERSION.to_owned(),
        input_type: "LocalImportRequest".to_owned(),
        output_type: "LocalImportResult".to_owned(),
        supports_cancel: true,
    });
    Ok(snapshot)
}

pub fn provider_binding(
    capability: CapabilityId,
    provider_id: &str,
    builds: &BTreeMap<String, ProviderBuild>,
) -> CoreResult<NodeBinding> {
    let provider = builds.get(provider_id).ok_or_else(|| {
        CoreError::new(
            autov_contracts::error::ErrorCode::UnsupportedCapability,
            format!("provider {provider_id} is not registered"),
        )
    })?;
    Ok(NodeBinding {
        capability,
        provider_id: provider.provider_id.clone(),
        provider_version: provider.version.clone(),
    })
}
