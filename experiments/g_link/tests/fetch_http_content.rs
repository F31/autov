//! Local-HTTP content validation: allowed media types, HTML/HLS/archive
//! rejection, spoofed Content-Type, encodings and HTTP status failures.

mod support;

use autov_glink_security::content::MediaKind;
use autov_glink_security::error::ErrorCode;
use autov_glink_security::fetch::{CancellationToken, FetchEventKind, FetchLimits, LinkImporter};
use autov_glink_security::policy::DestinationPolicy;
use autov_glink_security::sha256;
use autov_glink_security::store::{AssetStore, RightStatus};
use std::fs;
use support::{
    assert_store_clean, fixture, origin_of, request, FakeResolver, RecordingObserver, Route,
    TempDir, TestServer,
};

fn importer<'a>(resolver: &'a FakeResolver, hosts: &[&str]) -> LinkImporter<'a> {
    LinkImporter::new(
        resolver,
        DestinationPolicy::fixture_loopback(hosts),
        FetchLimits::fixture(),
    )
}

#[test]
fn success_png_over_http_registers_ready_asset_with_hash_and_rights() {
    let server = TestServer::start(vec![(
        "/files/pixel.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = importer(&resolver, &["files.test"]);
    let url = server.http_url("files.test", "/files/pixel.png");
    let request = request(&url, vec![origin_of(&url)]);
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();

    let asset = importer
        .fetch_and_stage(&request, &mut store, &observer, &cancel)
        .expect("download succeeds");

    let bytes = fixture("samples/pixel.png");
    assert_eq!(asset.content_hash, sha256::hex(&sha256::digest(&bytes)));
    assert_eq!(asset.byte_length, bytes.len() as u64);
    assert_eq!(asset.media_kind, MediaKind::Png);
    assert_eq!(asset.declared_content_type, "image/png");
    assert_eq!(asset.redirect_count, 0);
    assert_eq!(asset.rights.access, RightStatus::DeclaredByUser);
    assert_eq!(asset.rights.use_right, RightStatus::DeclaredByUser);
    assert_eq!(asset.rights.commercial, RightStatus::Unknown);
    assert_eq!(asset.rights.distribution, RightStatus::Unknown);
    assert_eq!(asset.rights.attribution, RightStatus::Unknown);
    assert_eq!(asset.rights.declarant, "glink-fixture");
    assert_eq!(asset.rights.acquired_at, "2026-12-15T00:00:00Z");

    assert_eq!(store.ready_assets().len(), 1);
    assert!(store.staging_entries().expect("staging list").is_empty());
    assert_eq!(fs::read(&asset.ready_path).expect("ready file"), bytes);

    assert_eq!(
        resolver.calls(),
        vec![("files.test".to_string(), server.port())]
    );
    let captured = server.captured();
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].method, "GET");
    assert_eq!(captured[0].target, "/files/pixel.png");
    assert_eq!(
        captured[0].header("host"),
        Some(format!("files.test:{}", server.port()).as_str())
    );
    assert!(!captured[0].has_header("authorization"));
    assert!(!captured[0].has_header("cookie"));

    let events = observer.events();
    assert_eq!(
        events.first().map(|event| event.kind),
        Some(FetchEventKind::RequestStarted)
    );
    assert!(events
        .iter()
        .any(|event| event.kind == FetchEventKind::ResponseReceived));
    assert_eq!(
        events.last().map(|event| event.kind),
        Some(FetchEventKind::DownloadCompleted)
    );
    assert!(events
        .iter()
        .any(|event| event.detail.contains("ip=127.0.0.1")));
    assert!(observer
        .log_lines()
        .iter()
        .all(|line| !line.contains("password") && !line.contains("token=")));
}

#[test]
fn all_allowed_media_fixture_types_succeed_with_matching_hashes() {
    let table: &[(&str, &str, &str, MediaKind)] = &[
        (
            "samples/pixel.png",
            "/samples/pixel.png",
            "image/png",
            MediaKind::Png,
        ),
        (
            "samples/photo.jpg",
            "/samples/photo.jpg",
            "image/jpeg",
            MediaKind::Jpeg,
        ),
        (
            "samples/clip.mp4",
            "/samples/clip.mp4",
            "video/mp4",
            MediaKind::Mp4,
        ),
        (
            "samples/tone.wav",
            "/samples/tone.wav",
            "audio/wav",
            MediaKind::Wav,
        ),
        (
            "samples/tone.mp3",
            "/samples/tone.mp3",
            "audio/mpeg",
            MediaKind::Mp3,
        ),
        (
            "samples/subs.vtt",
            "/samples/subs.vtt",
            "text/vtt",
            MediaKind::Vtt,
        ),
        (
            "samples/subs.srt",
            "/samples/subs.srt",
            "application/x-subrip",
            MediaKind::Srt,
        ),
    ];
    let routes: Vec<(&str, Route)> = table
        .iter()
        .map(|(file, path, content_type, _)| (*path, Route::bytes(content_type, fixture(file))))
        .collect();
    let server = TestServer::start(routes);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = importer(&resolver, &["files.test"]);
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();

    for (index, (file, path, content_type, expected_kind)) in table.iter().enumerate() {
        let url = server.http_url("files.test", path);
        let request = request(&url, vec![origin_of(&url)]);
        let asset = importer
            .fetch_and_stage(&request, &mut store, &observer, &cancel)
            .unwrap_or_else(|error| panic!("{file} must succeed: {error}"));
        let bytes = fixture(file);
        assert_eq!(asset.content_hash, sha256::hex(&sha256::digest(&bytes)));
        assert_eq!(asset.byte_length, bytes.len() as u64);
        assert_eq!(asset.media_kind, *expected_kind);
        assert_eq!(asset.declared_content_type, *content_type);
        assert_eq!(store.ready_assets().len(), index + 1);
    }
    assert!(store.staging_entries().expect("staging list").is_empty());
    assert_eq!(server.request_count(), table.len());
}

#[test]
fn chunked_and_close_delimited_downloads_succeed() {
    let pixel = fixture("samples/pixel.png");
    let split = pixel.len() / 2;
    let server = TestServer::start(vec![
        (
            "/chunked.png",
            Route::chunked(
                "image/png",
                vec![pixel[..split].to_vec(), pixel[split..].to_vec()],
            ),
        ),
        (
            "/eof.png",
            Route::close_delimited("image/png", pixel.clone()),
        ),
    ]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = importer(&resolver, &["files.test"]);
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let expected_hash = sha256::hex(&sha256::digest(&pixel));

    for path in ["/chunked.png", "/eof.png"] {
        let url = server.http_url("files.test", path);
        let request = request(&url, vec![origin_of(&url)]);
        let asset = importer
            .fetch_and_stage(&request, &mut store, &observer, &cancel)
            .unwrap_or_else(|error| panic!("{path} must succeed: {error}"));
        assert_eq!(asset.content_hash, expected_hash, "{path}");
        assert_eq!(asset.byte_length, pixel.len() as u64, "{path}");
        assert_eq!(asset.media_kind, MediaKind::Png, "{path}");
    }
    assert_eq!(store.ready_assets().len(), 2);
    assert!(store.staging_entries().expect("staging list").is_empty());
}

fn expect_failure(file: &str, path: &str, route: Route, expected_code: ErrorCode) {
    let server = TestServer::start(vec![(path, route)]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = importer(&resolver, &["files.test"]);
    let url = server.http_url("files.test", path);
    let request = request(&url, vec![origin_of(&url)]);
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();

    let error = importer
        .fetch_and_stage(&request, &mut store, &observer, &cancel)
        .expect_err(file);
    assert_eq!(error.code(), expected_code, "{file}: {error}");
    assert_store_clean(&store);
    assert_eq!(server.request_count(), 1, "{file}");
    let last = observer.events().last().cloned().expect("failure event");
    assert_eq!(last.kind, FetchEventKind::RequestFailed);
    assert!(last.detail.contains(expected_code.as_str()), "{file}");
}

#[test]
fn html_login_page_and_hls_playlist_are_unsupported_sources() {
    expect_failure(
        "login.html",
        "/login",
        Route::bytes("text/html", fixture("samples/login.html")),
        ErrorCode::UnsupportedSource,
    );
    expect_failure(
        "playlist.m3u8",
        "/playlist.m3u8",
        Route::bytes(
            "application/vnd.apple.mpegurl",
            fixture("samples/playlist.m3u8"),
        ),
        ErrorCode::UnsupportedSource,
    );
}

#[test]
fn html_body_with_image_content_type_is_still_unsupported_source() {
    expect_failure(
        "html-as-png",
        "/fake.png",
        Route::bytes("image/png", fixture("samples/login.html")),
        ErrorCode::UnsupportedSource,
    );
}

#[test]
fn wrong_declared_type_and_unsupported_archives_are_rejected() {
    expect_failure(
        "png-declared-jpeg",
        "/pixel.jpg",
        Route::bytes("image/jpeg", fixture("samples/pixel.png")),
        ErrorCode::ContentTypeMismatch,
    );
    expect_failure(
        "archive.zip",
        "/archive.zip",
        Route::bytes("application/zip", fixture("samples/archive.zip")),
        ErrorCode::UnsupportedContentType,
    );
    expect_failure(
        "unknown.bin",
        "/unknown.bin",
        Route::bytes("application/octet-stream", fixture("samples/unknown.bin")),
        ErrorCode::UnsupportedContentType,
    );
}

#[test]
fn missing_content_type_and_compressed_body_are_rejected() {
    let pixel = fixture("samples/pixel.png");
    expect_failure(
        "missing content type",
        "/no-type.png",
        Route {
            status: 200,
            headers: Vec::new(),
            body: support::BodySpec::Bytes(pixel.clone()),
        },
        ErrorCode::UnsupportedContentType,
    );
    expect_failure(
        "gzip content encoding",
        "/gzip.png",
        Route::bytes("image/png", pixel).with_header("Content-Encoding", "gzip"),
        ErrorCode::ContentEncodingUnsupported,
    );
}

#[test]
fn http_error_statuses_fail_without_registering_assets() {
    let server = TestServer::start(vec![
        (
            "/missing",
            Route::status_bytes(404, "text/plain", b"not found".to_vec()),
        ),
        (
            "/unavailable",
            Route::status_bytes(503, "text/plain", b"try later".to_vec()),
        ),
    ]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = importer(&resolver, &["files.test"]);
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();

    for (path, retryable) in [("/missing", false), ("/unavailable", true)] {
        let url = server.http_url("files.test", path);
        let request = request(&url, vec![origin_of(&url)]);
        let error = importer
            .fetch_and_stage(&request, &mut store, &observer, &cancel)
            .expect_err("HTTP error must fail");
        assert_eq!(error.code(), ErrorCode::HttpStatus);
        assert_eq!(error.retryable(), retryable, "{path}");
        assert_no_ready(&store);
    }
    assert_eq!(server.request_count(), 2);
}

fn assert_no_ready(store: &AssetStore) {
    assert!(store.ready_assets().is_empty());
    assert!(store.staging_entries().expect("staging list").is_empty());
}
