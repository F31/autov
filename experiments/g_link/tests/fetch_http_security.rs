//! Local-HTTP authorization, SSRF, redirect, DNS-rebinding and redaction
//! coverage.

mod support;

use autov_glink_security::error::ErrorCode;
use autov_glink_security::fetch::{CancellationToken, FetchEventKind, FetchLimits, LinkImporter};
use autov_glink_security::policy::DestinationPolicy;
use autov_glink_security::store::AssetStore;
use support::{
    assert_store_clean, fixture, origin_of, request, FakeResolver, RecordingObserver, Route,
    TempDir, TestServer,
};

#[test]
fn unsupported_schemes_and_userinfo_are_rejected_before_network() {
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    );
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let cases: &[(&str, ErrorCode)] = &[
        ("file:///etc/passwd", ErrorCode::UnsupportedScheme),
        ("ftp://files.test/x", ErrorCode::UnsupportedScheme),
        ("ws://files.test/x", ErrorCode::UnsupportedScheme),
        ("gopher://files.test/x", ErrorCode::UnsupportedScheme),
        ("javascript:alert(1)", ErrorCode::InvalidUrl),
        ("data:text/plain,hello", ErrorCode::InvalidUrl),
        (
            "http://user:pass@files.test/x",
            ErrorCode::UserInfoNotAllowed,
        ),
        ("http://@files.test/x", ErrorCode::UserInfoNotAllowed),
        (
            "http://files.test@evil.test/x",
            ErrorCode::UserInfoNotAllowed,
        ),
        ("http://localhost/x", ErrorCode::InvalidHost),
        ("http://127.1/x", ErrorCode::InvalidHost),
    ];
    for (url, expected) in cases {
        let request = request(url, Vec::new());
        let error = importer
            .fetch_and_stage(&request, &mut store, &observer, &cancel)
            .expect_err(url);
        assert_eq!(error.code(), *expected, "{url}: {error}");
        assert_store_clean(&store);
    }
    assert!(
        resolver.calls().is_empty(),
        "URL validation must precede DNS"
    );
    assert_eq!(
        observer.events().last().map(|event| event.kind),
        Some(FetchEventKind::RequestFailed)
    );
}

#[test]
fn authorization_confirmation_and_origin_approval_are_required_before_network() {
    let server = TestServer::start(vec![(
        "/pixel.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    );
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.http_url("files.test", "/pixel.png");

    let without_access = {
        let mut request = request(&url, vec![origin_of(&url)]);
        request.authorization.confirmed_access_right = false;
        request
    };
    let error = importer
        .fetch_and_stage(&without_access, &mut store, &observer, &cancel)
        .expect_err("missing access confirmation must fail");
    assert_eq!(error.code(), ErrorCode::AuthorizationNotConfirmed);

    let without_use = {
        let mut request = request(&url, vec![origin_of(&url)]);
        request.authorization.confirmed_use_right = false;
        request
    };
    let error = importer
        .fetch_and_stage(&without_use, &mut store, &observer, &cancel)
        .expect_err("missing use confirmation must fail");
    assert_eq!(error.code(), ErrorCode::AuthorizationNotConfirmed);

    let unauthorized_origin = request(&url, Vec::new());
    let error = importer
        .fetch_and_stage(&unauthorized_origin, &mut store, &observer, &cancel)
        .expect_err("origin not in authorized set must fail");
    assert_eq!(error.code(), ErrorCode::DestinationNotAuthorized);

    assert_store_clean(&store);
    assert!(resolver.calls().is_empty());
    assert_eq!(server.request_count(), 0);

    // The same fixture succeeds once authorization is explicit.
    let authorized = request(&url, vec![origin_of(&url)]);
    importer
        .fetch_and_stage(&authorized, &mut store, &observer, &cancel)
        .expect("authorized request succeeds");
    assert_eq!(store.ready_assets().len(), 1);
    assert_eq!(server.request_count(), 1);
}

#[test]
fn initial_private_loopback_metadata_mapped_and_mixed_addresses_are_rejected() {
    let server = TestServer::start(vec![(
        "/pixel.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let port = server.port();

    let cases: Vec<(&str, DestinationPolicy, Vec<&str>)> = vec![
        (
            "production rejects loopback",
            DestinationPolicy::PublicOnly,
            vec!["127.0.0.1"],
        ),
        (
            "fixture still rejects private",
            DestinationPolicy::fixture_loopback(&["files.test"]),
            vec!["10.0.0.5"],
        ),
        (
            "fixture still rejects metadata",
            DestinationPolicy::fixture_loopback(&["metadata.test"]),
            vec!["169.254.169.254"],
        ),
        (
            "fixture still rejects link-local",
            DestinationPolicy::fixture_loopback(&["files.test"]),
            vec!["169.254.1.1"],
        ),
        (
            "fixture still rejects IPv4-mapped loopback",
            DestinationPolicy::fixture_loopback(&["files.test"]),
            vec!["::ffff:127.0.0.1"],
        ),
        (
            "any disallowed record rejects the host",
            DestinationPolicy::fixture_loopback(&["files.test"]),
            vec!["127.0.0.1", "10.0.0.5"],
        ),
    ];
    for (label, policy, ips) in cases {
        resolver.map("files.test", &ips);
        resolver.map("metadata.test", &ips);
        let importer = LinkImporter::new(&resolver, policy, FetchLimits::fixture());
        let url = server.http_url("files.test", "/pixel.png");
        let request = request(&url, vec![origin_of(&url)]);
        let error = importer
            .fetch_and_stage(&request, &mut store, &observer, &cancel)
            .expect_err(label);
        assert_eq!(
            error.code(),
            ErrorCode::AddressNotAllowed,
            "{label}: {error}"
        );
        assert!(
            error.message().contains("rejected"),
            "{label}: {}",
            error.message()
        );
        assert_store_clean(&store);
    }

    // A metadata host name that is otherwise fixture-allowlisted is still
    // rejected by address class.
    resolver.map("metadata.test", &["169.254.169.254"]);
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["metadata.test"]),
        FetchLimits::fixture(),
    );
    let metadata_url = server.http_url("metadata.test", "/latest/meta-data/");
    let error = importer
        .fetch_and_stage(
            &request(&metadata_url, vec![origin_of(&metadata_url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("metadata host must be rejected");
    assert_eq!(error.code(), ErrorCode::AddressNotAllowed);
    assert_store_clean(&store);

    // IP-literal loopback is not covered by the fixture DNS host allowlist.
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    );
    let literal_url = format!("http://127.0.0.1:{port}/pixel.png");
    let error = importer
        .fetch_and_stage(
            &request(&literal_url, vec![origin_of(&literal_url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("literal loopback must be rejected");
    assert_eq!(error.code(), ErrorCode::AddressNotAllowed);
    assert_eq!(resolver.call_count("127.0.0.1"), 0);
    assert_store_clean(&store);
    assert_eq!(
        server.request_count(),
        0,
        "no rejection may contact the server"
    );
}

#[test]
fn dns_rebinding_uses_one_resolution_and_pins_the_validated_ip() {
    let server = TestServer::start(vec![(
        "/pixel.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    resolver.sequence(
        "files.test",
        vec![vec!["127.0.0.1"], vec!["169.254.169.254"]],
    );
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    );
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.http_url("files.test", "/pixel.png");

    importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect("first validated answer is used");

    assert_eq!(resolver.call_count("files.test"), 1);
    assert_eq!(store.ready_assets().len(), 1);
    let events = observer.events();
    let started = events
        .iter()
        .find(|event| event.kind == FetchEventKind::RequestStarted)
        .expect("request_started event");
    assert!(
        started.detail.contains("ip=127.0.0.1"),
        "{}",
        started.detail
    );
    assert_eq!(server.request_count(), 1);
}

#[test]
fn same_origin_redirect_drops_the_signed_query_and_keeps_logs_redacted() {
    let server = TestServer::start(vec![
        ("/start", Route::redirect(302, "/final.png")),
        (
            "/final.png",
            Route::bytes("image/png", fixture("samples/pixel.png")),
        ),
    ]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    );
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let signed_url = format!(
        "{}?X-Amz-Signature=TOP_SECRET_VALUE&Expires=1700000000",
        server.http_url("files.test", "/start")
    );

    let asset = importer
        .fetch_and_stage(
            &request(&signed_url, vec![origin_of(&signed_url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect("redirect succeeds");

    assert_eq!(asset.redirect_count, 1);
    assert_eq!(asset.final_url.path(), "/final.png");
    assert_eq!(asset.requested_url.path(), "/start");
    assert_eq!(asset.source_fingerprint, asset.rights.source_fingerprint);
    let source = asset.requested_url.to_string();
    assert_eq!(
        source,
        format!("http://files.test:{}/start?<redacted>", server.port())
    );
    assert!(!source.contains("TOP_SECRET_VALUE"));
    assert!(!asset.final_url.to_string().contains("TOP_SECRET_VALUE"));

    let captured = server.captured();
    assert_eq!(captured.len(), 2);
    assert!(
        captured[0]
            .target
            .contains("X-Amz-Signature=TOP_SECRET_VALUE"),
        "the signed query must reach the authorized origin that issued it"
    );
    assert_eq!(
        captured[1].target, "/final.png",
        "a relative redirect must not forward the old query"
    );

    let logs = observer.all_logs();
    assert!(!logs.contains("TOP_SECRET_VALUE"), "{logs}");
    assert!(!logs.contains("X-Amz-Signature"), "{logs}");
    assert!(!logs.contains("Expires=1700000000"), "{logs}");
    assert!(logs.contains("?<redacted>"), "{logs}");
    let events = observer.events();
    assert!(events
        .iter()
        .any(|event| event.kind == FetchEventKind::RedirectFollowed
            && event.detail.contains("status=302")));
    assert_eq!(
        events.last().map(|event| event.kind),
        Some(FetchEventKind::DownloadCompleted)
    );
    assert_eq!(store.ready_assets().len(), 1);
    assert!(store.staging_entries().expect("staging list").is_empty());
}

#[test]
fn cross_origin_redirect_requires_authorization_and_never_forwards_query_or_credentials() {
    let target = TestServer::start(vec![(
        "/cdn.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let redirect_location = target.http_url("cdn.test", "/cdn.png");
    let source = TestServer::start(vec![("/start", Route::redirect(302, &redirect_location))]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    resolver.map("cdn.test", &["127.0.0.1"]);

    // Not approved: stop before contacting the target.
    {
        let temp = TempDir::new();
        let mut store = AssetStore::open(temp.path()).expect("store opens");
        let importer = LinkImporter::new(
            &resolver,
            DestinationPolicy::fixture_loopback(&["files.test", "cdn.test"]),
            FetchLimits::fixture(),
        );
        let observer = RecordingObserver::new();
        let cancel = CancellationToken::new();
        let signed_url = format!(
            "{}?X-Amz-Signature=CROSS_SECRET",
            source.http_url("files.test", "/start")
        );
        let error = importer
            .fetch_and_stage(
                &request(&signed_url, vec![origin_of(&signed_url)]),
                &mut store,
                &observer,
                &cancel,
            )
            .expect_err("cross-origin redirect needs approval");
        assert_eq!(error.code(), ErrorCode::UnauthorizedRedirectOrigin);
        assert_store_clean(&store);
        assert_eq!(target.request_count(), 0, "target must not be contacted");
        assert!(!observer.all_logs().contains("CROSS_SECRET"));
    }

    // Approved: follow after revalidation, without forwarding the old query
    // or any Authorization/Cookie header.
    {
        let temp = TempDir::new();
        let mut store = AssetStore::open(temp.path()).expect("store opens");
        let importer = LinkImporter::new(
            &resolver,
            DestinationPolicy::fixture_loopback(&["files.test", "cdn.test"]),
            FetchLimits::fixture(),
        );
        let observer = RecordingObserver::new();
        let cancel = CancellationToken::new();
        let signed_url = format!(
            "{}?X-Amz-Signature=CROSS_SECRET",
            source.http_url("files.test", "/start")
        );
        let request = request(
            &signed_url,
            vec![origin_of(&signed_url), origin_of(&redirect_location)],
        );
        let asset = importer
            .fetch_and_stage(&request, &mut store, &observer, &cancel)
            .expect("approved cross-origin redirect succeeds");
        assert_eq!(asset.redirect_count, 1);
        assert_eq!(asset.final_url.path(), "/cdn.png");
        assert_eq!(store.ready_assets().len(), 1);

        let target_requests = target.captured();
        assert_eq!(target_requests.len(), 1);
        assert_eq!(target_requests[0].target, "/cdn.png");
        assert!(!target_requests[0].has_header("authorization"));
        assert!(!target_requests[0].has_header("cookie"));
        assert!(!observer.all_logs().contains("CROSS_SECRET"));
    }
}

#[test]
fn redirects_to_private_metadata_or_missing_location_are_rejected() {
    let target = TestServer::start(vec![(
        "/x",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    resolver.map("evil.test", &["10.0.0.5"]);
    resolver.map("metadata.test", &["169.254.169.254"]);

    let cases = [
        ("private", format!("http://evil.test:{}/x", target.port())),
        (
            "metadata",
            format!("http://metadata.test:{}/x", target.port()),
        ),
        ("disallowed scheme", "file:///etc/passwd".to_string()),
        ("redirect userinfo", "http://user@evil.test/x".to_string()),
    ];
    for (label, location) in cases {
        let source = TestServer::start(vec![("/start", Route::redirect(302, &location))]);
        let temp = TempDir::new();
        let mut store = AssetStore::open(temp.path()).expect("store opens");
        let importer = LinkImporter::new(
            &resolver,
            DestinationPolicy::fixture_loopback(&["files.test", "evil.test", "metadata.test"]),
            FetchLimits::fixture(),
        );
        let observer = RecordingObserver::new();
        let cancel = CancellationToken::new();
        let url = source.http_url("files.test", "/start");
        // Approve the redirect host/origin explicitly so this exercises the
        // per-hop address policy rather than the origin-authorization gate.
        let mut origins = vec![origin_of(&url)];
        origins.push(origin_of(&format!("http://evil.test:{}/x", target.port())));
        origins.push(origin_of(&format!(
            "http://metadata.test:{}/x",
            target.port()
        )));
        let error = importer
            .fetch_and_stage(&request(&url, origins), &mut store, &observer, &cancel)
            .expect_err(label);
        match label {
            "private" | "metadata" => {
                assert_eq!(
                    error.code(),
                    ErrorCode::AddressNotAllowed,
                    "{label}: {error}"
                );
            }
            "disallowed scheme" => {
                assert_eq!(
                    error.code(),
                    ErrorCode::UnsupportedScheme,
                    "{label}: {error}"
                );
            }
            "redirect userinfo" => {
                assert_eq!(
                    error.code(),
                    ErrorCode::UserInfoNotAllowed,
                    "{label}: {error}"
                );
            }
            _ => unreachable!(),
        }
        assert_store_clean(&store);
        assert_eq!(source.request_count(), 1, "{label}");
    }
    assert_eq!(
        target.request_count(),
        0,
        "no redirect target may be contacted"
    );

    let missing_location = TestServer::start(vec![(
        "/start",
        Route {
            status: 302,
            headers: Vec::new(),
            body: support::BodySpec::Bytes(Vec::new()),
        },
    )]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    );
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = missing_location.http_url("files.test", "/start");
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("redirect without Location");
    assert_eq!(error.code(), ErrorCode::RedirectWithoutLocation);
    assert_store_clean(&store);
}

#[test]
fn redirect_loops_stop_at_the_redirect_limit() {
    let server = TestServer::start(vec![("/loop", Route::redirect(302, "/loop"))]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let limits = FetchLimits::fixture();
    let max_redirects = limits.max_redirects;
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        limits,
    );
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.http_url("files.test", "/loop");
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("redirect loop must stop");
    assert_eq!(error.code(), ErrorCode::RedirectLimitExceeded);
    assert_eq!(server.request_count(), max_redirects as usize + 1);
    assert_eq!(
        resolver.call_count("files.test"),
        max_redirects as usize + 1
    );
    assert_store_clean(&store);
}

#[test]
fn signed_url_secret_is_absent_from_error_and_event_output() {
    let server = TestServer::start(vec![(
        "/secret",
        Route::status_bytes(403, "text/plain", b"forbidden".to_vec()),
    )]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    );
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = format!(
        "{}?token=SUPER_SECRET_123&X-Amz-Signature=SIGNED_SECRET_456&X-Amz-Credential=CRED_789",
        server.http_url("files.test", "/secret")
    );
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("403 fails");
    assert_eq!(error.code(), ErrorCode::HttpStatus);
    assert!(!error.retryable());

    let error_text = format!("{error} {error:?}");
    for secret in [
        "SUPER_SECRET_123",
        "SIGNED_SECRET_456",
        "CRED_789",
        "token=",
        "X-Amz-Signature",
        "X-Amz-Credential",
    ] {
        assert!(
            !error_text.contains(secret),
            "error leaked {secret}: {error_text}"
        );
    }
    assert_eq!(
        error.target().expect("error target").to_string(),
        format!("http://files.test:{}/secret?<redacted>", server.port())
    );
    assert!(!error.message().contains("secret"));

    let logs = observer.all_logs();
    for secret in [
        "SUPER_SECRET_123",
        "SIGNED_SECRET_456",
        "CRED_789",
        "token=",
        "X-Amz-Signature",
        "X-Amz-Credential",
    ] {
        assert!(!logs.contains(secret), "logs leaked {secret}: {logs}");
    }
    assert!(logs.contains("?<redacted>"), "{logs}");
    let failed = observer
        .events()
        .into_iter()
        .find(|event| event.kind == FetchEventKind::RequestFailed)
        .expect("failure event");
    assert_eq!(
        failed.target.as_ref().map(ToString::to_string),
        Some(format!(
            "http://files.test:{}/secret?<redacted>",
            server.port()
        ))
    );
    assert_eq!(failed.fingerprint.as_deref().map(str::len), Some(64));
    assert_store_clean(&store);
}

#[test]
fn oversized_response_headers_are_rejected_without_ready_asset() {
    let oversized = "a".repeat(9000);
    let route = Route::bytes("image/png", fixture("samples/pixel.png"))
        .with_header("X-Oversized", &oversized);
    let server = TestServer::start(vec![("/huge.png", route)]);
    let resolver = FakeResolver::new();
    resolver.map("files.test", &["127.0.0.1"]);
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    );
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.http_url("files.test", "/huge.png");
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("oversized headers fail");
    assert_eq!(error.code(), ErrorCode::HeaderLimitExceeded);
    assert_store_clean(&store);
}

#[test]
fn missing_dns_answers_fail_before_connect() {
    let server = TestServer::start(vec![(
        "/pixel.png",
        Route::bytes("image/png", fixture("samples/pixel.png")),
    )]);
    let resolver = FakeResolver::new();
    let temp = TempDir::new();
    let mut store = AssetStore::open(temp.path()).expect("store opens");
    let importer = LinkImporter::new(
        &resolver,
        DestinationPolicy::fixture_loopback(&["files.test"]),
        FetchLimits::fixture(),
    );
    let observer = RecordingObserver::new();
    let cancel = CancellationToken::new();
    let url = server.http_url("files.test", "/pixel.png");
    let error = importer
        .fetch_and_stage(
            &request(&url, vec![origin_of(&url)]),
            &mut store,
            &observer,
            &cancel,
        )
        .expect_err("no DNS records");
    assert_eq!(error.code(), ErrorCode::NoResolvedAddresses);
    assert_eq!(resolver.call_count("files.test"), 1);
    assert_eq!(server.request_count(), 0);
    assert_store_clean(&store);
}
