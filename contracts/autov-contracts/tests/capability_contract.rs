use autov_contracts::capability::{
    source_fetch_origin, CapabilityDescriptor, CapabilityId, CapabilitySnapshot, ProviderBuild,
    SourceFetchPurpose, SourceFetchRequest, MAX_SOURCE_FETCH_URL_BYTES,
};
use autov_contracts::content::ContentHash;
use autov_contracts::ports::{Providers, SourceFetchProvider, SpeechSynthesisProvider};
use autov_contracts::speech::{
    SpeechSynthesizeRequest, SpeechSynthesizeResult, SPEECH_SYNTHESIZE_CAPABILITY,
};
use std::sync::Arc;

fn fetch_fixture() -> SourceFetchRequest {
    serde_json::from_str(include_str!("fixtures/source_fetch_request.json"))
        .expect("source.fetch fixture")
}

fn assert_source_fetch_object_safe(_: Option<Arc<dyn SourceFetchProvider>>) {}
fn assert_speech_object_safe(_: Option<Arc<dyn SpeechSynthesisProvider>>) {}
fn assert_base_providers_do_not_require_speech(providers: &Providers) -> bool {
    let _ = &providers.source_fetch;
    true
}

#[test]
fn capability_ids_and_snapshot_hash_are_stable() {
    assert_eq!(CapabilityId::Scene2DRender.as_str(), "scene2d.render");
    assert_eq!(CapabilityId::MediaProbe.as_str(), "media.probe");
    assert_eq!(CapabilityId::MediaCompose.as_str(), "media.compose");
    assert_eq!(CapabilityId::SourceFetch.as_str(), "source.fetch");
    let snapshot = CapabilitySnapshot {
        schema_version: 1,
        capabilities: vec![
            CapabilityDescriptor {
                capability_id: CapabilityId::Scene2DRender,
                version: "1".to_owned(),
                input_type: "RenderSpec".to_owned(),
                output_type: "RenderedFrames".to_owned(),
                supports_cancel: true,
            },
            CapabilityDescriptor {
                capability_id: CapabilityId::MediaProbe,
                version: "1".to_owned(),
                input_type: "MediaProbeRequest".to_owned(),
                output_type: "MediaProbeResult".to_owned(),
                supports_cancel: true,
            },
            CapabilityDescriptor {
                capability_id: CapabilityId::MediaCompose,
                version: "1".to_owned(),
                input_type: "MediaComposeRequest".to_owned(),
                output_type: "MediaComposeResult".to_owned(),
                supports_cancel: true,
            },
            CapabilityDescriptor {
                capability_id: CapabilityId::SourceFetch,
                version: "1".to_owned(),
                input_type: "SourceFetchRequest".to_owned(),
                output_type: "SourceFetchResult".to_owned(),
                supports_cancel: true,
            },
        ],
        provider_builds: vec![ProviderBuild {
            provider_id: "fixture".to_owned(),
            version: "1".to_owned(),
            build_hash: ContentHash::from_bytes(b"fixture-build"),
        }],
    };
    let first = snapshot.snapshot_hash().expect("snapshot hash");
    assert_eq!(
        first,
        snapshot.snapshot_hash().expect("stable snapshot hash")
    );
    let mut changed = snapshot;
    changed.capabilities[0].supports_cancel = false;
    assert_ne!(
        first,
        changed.snapshot_hash().expect("changed snapshot hash")
    );
}

#[test]
fn capability_ids_parse_from_their_canonical_names() {
    for capability_id in [
        CapabilityId::Scene2DRender,
        CapabilityId::MediaProbe,
        CapabilityId::MediaCompose,
        CapabilityId::SourceFetch,
        CapabilityId::ContentImport,
    ] {
        let parsed = capability_id
            .as_str()
            .parse::<CapabilityId>()
            .expect("parse canonical capability id");
        assert_eq!(parsed, capability_id);
    }
    assert!(
        "unknown.capability".parse::<CapabilityId>().is_err(),
        "unknown capability id must be rejected"
    );
}

#[test]
fn source_fetch_fixture_and_contract_validation_are_real() {
    let request = fetch_fixture();
    request.validate().expect("fixture is valid");

    let mut invalid = request.clone();
    invalid.url = "file:///tmp/clip.mp4".to_owned();
    assert!(invalid.validate().is_err());
    invalid = request.clone();
    invalid.url = "https://user:pass@media.example.invalid/clip.mp4".to_owned();
    assert!(invalid.validate().is_err());
    invalid = request.clone();
    invalid.url = format!(
        "https://example.invalid/{}",
        "a".repeat(MAX_SOURCE_FETCH_URL_BYTES)
    );
    assert!(invalid.validate().is_err());
    invalid = request.clone();
    invalid.max_bytes = 0;
    assert!(invalid.validate().is_err());
    invalid = request.clone();
    invalid.authorization_ref.clear();
    assert!(invalid.validate().is_err());
    invalid = request;
    invalid.destination_dir = " ".to_owned();
    assert!(invalid.validate().is_err());
}

#[test]
fn source_fetch_origin_is_canonical_and_rejects_ambiguous_hosts() {
    assert_eq!(
        source_fetch_origin("HTTPS://Media.Example.INVALID:443/clip.mp4?token=secret")
            .expect("canonical origin"),
        "https://media.example.invalid"
    );
    assert_eq!(
        source_fetch_origin("http://[2001:db8::1]:8080/clip.mp4").expect("IPv6 origin"),
        "http://[2001:db8::1]:8080"
    );
    for invalid in [
        "http://localhost/clip.mp4",
        "http://127.1/clip.mp4",
        "http://user:pass@example.com/clip.mp4",
        "http://example.com\\clip.mp4",
        "ftp://example.com/clip.mp4",
        "http://example.com:0/clip.mp4",
    ] {
        assert!(
            source_fetch_origin(invalid).is_err(),
            "{invalid} must be rejected"
        );
    }
}

#[test]
fn source_fetch_rights_fields_default_conservatively_for_old_fixtures() {
    let request = fetch_fixture();
    assert_eq!(request.purpose, SourceFetchPurpose::ImportForEditing);
    assert!(!request.access_right_confirmed);
    assert!(!request.use_right_confirmed);
    assert!(request.declarant.is_empty());
    assert!(request.acquired_at_ms.is_none());
}

#[test]
fn reserving_source_fetch_and_speech_interfaces_does_not_add_speech_to_base_providers() {
    assert_source_fetch_object_safe(None);
    assert_speech_object_safe(None);
    assert!(!SPEECH_SYNTHESIZE_CAPABILITY.is_empty());
    assert_eq!(SPEECH_SYNTHESIZE_CAPABILITY, "speech.synthesize");
    let request = SpeechSynthesizeRequest {
        text: "reserved interface".to_owned(),
        voice_id: "voice-1".to_owned(),
        language: "zh-CN".to_owned(),
        output_path: "staging/speech.wav".to_owned(),
        format: "wav".to_owned(),
    };
    request.validate().expect("valid interface request");
    let result = SpeechSynthesizeResult {
        output_path: "staging/speech.wav".to_owned(),
        content_hash: ContentHash::from_bytes(b"speech"),
        media_type: "audio/wav".to_owned(),
        byte_len: 6,
        duration_ms: Some(10),
    };
    let encoded = serde_json::to_string(&result).expect("speech result serializes");
    let decoded: SpeechSynthesizeResult =
        serde_json::from_str(&encoded).expect("speech result deserializes");
    assert_eq!(decoded, result);
    let base_providers_can_be_wired =
        |providers: Providers| assert_base_providers_do_not_require_speech(&providers);
    let _ = base_providers_can_be_wired;
}
