//! Local HTTPS coverage with a test-only CA, explicit trust anchors, IP
//! pinning and host-name verification.

mod support;

use autov_glink_security::error::ErrorCode;
use autov_glink_security::fetch::{CancellationToken, FetchEventKind, FetchLimits, LinkImporter};
use autov_glink_security::policy::DestinationPolicy;
use autov_glink_security::sha256;
use autov_glink_security::store::AssetStore;
use support::{
    assert_store_clean, fixture, origin_of, request, tls_ca_der, tls_server_der,
    tls_server_key_der, FakeResolver, RecordingObserver, Route, TempDir, TestServer,
};

fn tls_server(routes: Vec<(&str, Route)>) -> TestServer {
    TestServer::start_tls(routes, &tls_server_der(), &tls_server_key_der())
}

#[test]
fn https_success_with_explicit_test_root_pins_ip_and_verifies_hostname() {
    let server = tls_server(vec![(
        "/pixel.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let ca = tls_ca_der();
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    )
    .with_root_certificates(&[ca.as_slice()])
    .expect("test CA installed");
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = format!(
        "{}?X-Amz-Signature=TLS_SECRET_TOKEN",
        server.https_url("files.test", "/pixel.png")
    );

    let asset = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect("TLS download succeeds with the test root");

    let bytes = fixture("samples/pixel.png");
    assert_eq!(asset.content_hash, sha256::hex(&sha256::digest(&bytes)));
    assert_eq!(asset.byte_length, bytes.len() as u64);
    assert_eq!(store.ready_assets().len(), 1);
    assert!(store.staging_entries().expect("staging list").is_empty());
    assert_eq!(
        resolver.calls(),
        vec![("files.test".to_string(), server.port())]
    );
    let captured = server.captured();
    assert_eq!(captured.len(), 1);
    assert_eq!(
        captured[0].header("host"),
        Some(format!("files.test:{}", server.port())).as_deref()
    );
    assert!(
        captured[0].target.contains("TLS_SECRET_TOKEN"),
        "signed query reaches the authorized https origin"
    );
    assert!(!observer.all_logs().contains("TLS_SECRET_TOKEN"));
    assert!(observer
        .events()
        .iter()
        .any(|event| event.kind == FetchEventKind::RequestStarted
            && event.detail.contains("ip=127.0.0.1")));
}

#[test]
fn https_without_explicit_trust_store_fails_closed_before_network() {
    let server = tls_server(vec![(
        "/pixel.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    );
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.https_url("files.test", "/pixel.png");
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("https without roots must fail closed");
    assert_eq!(error.code(), ErrorCode::TlsTrustNotConfigured);
    assert!(resolver.calls().is_empty());
    assert_eq!(server.request_count(), 0);
    assert_store_clean(&store);
}

#[test]
fn https_hostname_mismatch_is_rejected_even_though_the_ip_was_pinned() {
    let server = tls_server(vec![(
        "/pixel.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("other.test", &["127.0.0.1"]);
    let ca = tls_ca_der();
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["other.test"]),
        FetchLimits::fixture(),
    )
    .with_root_certificates(&[ca.as_slice()])
    .expect("test CA installed");
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.https_url("other.test", "/pixel.png");
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("certificate does not cover other.test");
    assert_eq!(error.code(), ErrorCode::TlsHandshakeFailed, "{error}");
    assert_store_clean(&store);
    assert_eq!(
        server.request_count(),
        0,
        "no HTTP request may follow a failed handshake"
    );
    assert_eq!(resolver.call_count("other.test"), 1);
}

#[test]
fn https_chain_not_anchored_in_configured_roots_is_rejected() {
    let server = tls_server(vec![(
        "/pixel.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    // Trust the leaf directly instead of the CA: the leaf is not self-signed,
    // so chain validation must fail.
    let leaf = tls_server_der();
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    )
    .with_root_certificates(&[leaf.as_slice()])
    .expect("leaf can be loaded as a trust anchor");
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.https_url("files.test", "/pixel.png");
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("untrusted chain must fail");
    assert_eq!(error.code(), ErrorCode::TlsHandshakeFailed, "{error}");
    assert_store_clean(&store);
    assert_eq!(server.request_count(), 0);
}
