//! Local-HTTP byte limits, timeout and cooperative cancellation coverage.

mod support;

use autov_glink_security::error::{ErrorCode, LinkError};
use autov_glink_security::fetch::{CancellationToken, FetchEventKind, FetchLimits, LinkImporter};
use autov_glink_security::policy::DestinationPolicy;
use autov_glink_security::store::{AssetStore, ReadyAsset};
use std::time::{Duration, Instant};
use support::{
    assert_store_clean, fixture, origin_of, request, FakeResolver, RecordingObserver, Route,
    TempDir, TestServer,
};

fn importer_with_limits<'a>(resolver: &'a FakeResolver, limits: FetchLimits) -> LinkImporter<'a> {
    LinkImporter::new(
        resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        limits,
    )
}

#[test]
fn declared_content_length_over_limit_fails_closed() {
    let route = Route::bytes("image/png", fixture("samples/pixel.png"))
        .with_header("Content-Length", "999999");
    let server = TestServer::start(vec![("/lied.png", route)]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = importer_with_limits(&resolver, FetchLimits::fixture());
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.http_url("files.test", "/lied.png");
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("declared length over limit");
    assert_eq!(error.code(), ErrorCode::SizeLimitExceeded);
    assert_eq!(
        error.stage(),
        autov_glink_security::error::Stage::ResponseHeaders
    );
    assert_store_clean(&store);
    assert_eq!(server.request_count(), 1);
}

#[test]
fn chunked_and_close_delimited_bodies_over_limit_are_rejected_while_streaming() {
    let chunked = TestServer::start(vec![(
        "/chunked",
        Route::chunked(
            "image/png",
            vec![fixture("samples/pixel.png")[..16].to_vec(), vec![0u8; 400]],
        ),
    )]);
    let close_delimited = TestServer::start(vec![(
        "/eof",
        Route::close_delimited("image/png", vec![0u8; 400]),
    )]);
    for (server, path) in [(chunked, "/chunked"), (close_delimited, "/eof")] {
        let resolver = FakeResolver::new();
        resolver.map("files.test", &["127.0.0.1"]);
        let temp = TempDir::new();
        let mut store = AssetStore::open(temp.path()).expect("store opens");
        let limits = FetchLimits {
            max_bytes: 128,
            ..FetchLimits::fixture()
        };
        let importer = importer_with_limits(&resolver, limits);
        let observer = RecordingObserver::new();
        let cancel = CancellationToken::new();
        let url = server.http_url("files.test", path);
        let error = importer
            .fetch_and_stage(
                &request(&url, vec![origin_of(&url)]),
                &mut store,
                &observer,
                &cancel,
            )
            .expect_err("over-limit body");
        assert_eq!(error.code(), ErrorCode::SizeLimitExceeded, "{path}");
        assert_store_clean(&store);
        assert_eq!(server.request_count(), 1, "{path}");
    }
}

#[test]
fn byte_limit_is_inclusive_and_one_byte_over_fails() {
    let pixel = fixture("samples/pixel.png");
    let exact = TestServer::start(vec![(
        "/exact.png",
        Route::bytes("image/png", pixel.clone()),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);

    // Exactly at the limit succeeds.
    {
        let temp = TempDir::new();
        let mut store = AssetStore::open(temp.path()).expect("store opens");
        let limits = FetchLimits {
            max_bytes: pixel.len() as u64,
            ..FetchLimits::fixture()
        };
        let importer = importer_with_limits(&resolver, limits);
        let observer = RecordingObserver::new();
        let cancel = CancellationToken::new();
        let url = exact.http_url("files.test", "/exact.png");
        let asset = importer
            .fetch_and_stage(
                &request(&url, vec![origin_of(&url)]),
                &mut store,
                &observer,
                &cancel,
            )
            .expect("exactly at limit succeeds");
        assert_eq!(asset.byte_length, pixel.len() as u64);
        assert_eq!(store.ready_assets().len(), 1);
    }

    // One byte over fails and leaves nothing ready.
    {
        let mut oversize = pixel.clone();
        oversize.push(0);
        let server =
            TestServer::start(vec![("/oversize.png", Route::bytes("image/png", oversize))]);
        let temp = TempDir::new();
        let mut store = AssetStore::open(temp.path()).expect("store opens");
        let limits = FetchLimits {
            max_bytes: pixel.len() as u64,
            ..FetchLimits::fixture()
        };
        let importer = importer_with_limits(&resolver, limits);
        let observer = RecordingObserver::new();
        let cancel = CancellationToken::new();
        let url = server.http_url("files.test", "/oversize.png");
        let error = importer
            .fetch_and_stage(
                &request(&url, vec![origin_of(&url)]),
                &mut store,
                &observer,
                &cancel,
            )
            .expect_err("one byte over limit");
        assert_eq!(error.code(), ErrorCode::SizeLimitExceeded);
        assert_store_clean(&store);
    }
}

#[test]
fn stalled_body_times_out_without_registering_an_asset() {
    let server = TestServer::start(vec![(
        "/stall.png",
        Route::stall("image/png", 100, Duration::from_secs(2)),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let limits = FetchLimits {
        io_idle_timeout: Duration::from_millis(150),
        request_deadline: Duration::from_millis(600),
        ..FetchLimits::fixture()
    };
    let importer = importer_with_limits(&resolver, limits);
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.http_url("files.test", "/stall.png");
    let started = Instant::now();
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("stalled body must time out");
    let elapsed = started.elapsed();
    assert_eq!(error.code(), ErrorCode::Timeout);
    assert!(elapsed < Duration::from_millis(1500), "elapsed {elapsed:?}");
    assert_store_clean(&store);
    assert_eq!(
        observer.events().last().map(|event| event.kind),
        Some(FetchEventKind::RequestFailed)
    );
}

#[test]
fn slow_drip_times_out_at_the_total_deadline() {
    let server = TestServer::start(vec![(
        "/drip.png",
        Route::drip("image/png", vec![0u8; 8], 100, Duration::from_millis(40)),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let limits = FetchLimits {
        io_idle_timeout: Duration::from_millis(1000),
        request_deadline: Duration::from_millis(300),
        ..FetchLimits::fixture()
    };
    let importer = importer_with_limits(&resolver, limits);
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.http_url("files.test", "/drip.png");
    let started = Instant::now();
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("slow drip must hit the deadline");
    let elapsed = started.elapsed();
    assert_eq!(error.code(), ErrorCode::Timeout);
    assert_eq!(
        error.stage(),
        autov_glink_security::error::Stage::ResponseBody
    );
    assert!(elapsed < Duration::from_millis(1500), "elapsed {elapsed:?}");
    assert_store_clean(&store);
    assert_eq!(server.request_count(), 1);
}

#[test]
fn cancellation_interrupts_a_slow_download_and_cleans_staging() {
    let server = TestServer::start(vec![(
        "/drip.png",
        Route::drip("image/png", vec![0u8; 8], 500, Duration::from_millis(30)),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.http_url("files.test", "/drip.png");
    let request = request(&url, vec![origin_of(&url)]);
    let started = Instant::now();

    let result: Result<ReadyAsset, LinkError> = std::thread::scope(|scope| {
        let limits = FetchLimits {
            io_idle_timeout: Duration::from_millis(1000),
            request_deadline: Duration::from_secs(5),
            ..FetchLimits::fixture()
        };
        let importer = importer_with_limits(&resolver, limits);
        let worker_store = &mut store;
        let worker_cancel = cancel.clone();
        let worker_observer = &observer;
        let handle = scope.spawn(move || {
            importer.fetch_and_stage(&request, worker_store, worker_observer, &worker_cancel)
        });
        std::thread::sleep(Duration::from_millis(150));
        cancel.cancel();
        handle.join().expect("worker thread must not panic")
    });
    let elapsed = started.elapsed();
    let error = result.expect_err("cancelled download must fail");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    assert!(elapsed < Duration::from_millis(1500), "elapsed {elapsed:?}");
    assert_store_clean(&store);
    assert_eq!(server.request_count(), 1);
    let last = observer.events().last().cloned().expect("failure event");
    assert_eq!(last.kind, FetchEventKind::RequestFailed);
    assert!(last.detail.contains("code=cancelled"), "{}", last.detail);
}

#[test]
fn cancelling_before_start_performs_no_network_work() {
    let server = TestServer::start(vec![(
        "/pixel.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = importer_with_limits(&resolver, FetchLimits::fixture());
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    cancel.cancel();
    let url = server.http_url("files.test", "/pixel.png");
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("pre-cancelled request");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    assert!(resolver.calls().is_empty());
    assert_eq!(server.request_count(), 0);
    assert_store_clean(&store);
}
