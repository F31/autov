//! Safe direct-link source fetching.
//!
//! This module implements the production `SourceFetchProvider` port with the
//! destination, DNS-pinning, redirect, TLS, size, timeout, cancellation and
//! staging-cleanup rules proven by the isolated GLink security slice.
//!
//! Rights/purpose confirmation is intentionally not inferred here. The
//! provider records unknown rights and leaves that policy with the Host/Plan
//! authorization layer.

pub(crate) mod content;
mod error;
mod fetch;
mod policy;
mod sha256;
mod store;
mod url;

use std::net::{IpAddr, ToSocketAddrs};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use autov_contracts::capability::{
    SourceFetchPurpose, SourceFetchRequest, SourceFetchResult, MAX_SOURCE_FETCH_URL_BYTES,
};
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode as CoreErrorCode};
use autov_contracts::ports::{CancelToken, SourceFetchProvider};

use crate::source_fetch::error::{ErrorCode as LinkErrorCode, LinkError};
use crate::source_fetch::fetch::{
    CancellationToken, FetchLimits, ImportRequest, LinkImporter, NoopObserver,
};
use crate::source_fetch::policy::{DestinationPolicy, HostResolver, ResolveFailure};
use crate::source_fetch::store::{AssetStore, DownloadPurpose, ImportAuthorization};
use crate::source_fetch::url::LinkUrl;

const SOURCE_FETCH_MAX_REDIRECTS: u32 = 3;
const SOURCE_FETCH_MAX_HEADER_BYTES: usize = 16 * 1024;
const SOURCE_FETCH_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const SOURCE_FETCH_IO_IDLE_TIMEOUT: Duration = Duration::from_secs(10);
const SOURCE_FETCH_REQUEST_DEADLINE: Duration = Duration::from_secs(60);

/// Production source-fetch provider using the operating system resolver and
/// trust store with the `PublicOnly` destination policy.
pub struct SafeSourceFetchProvider {
    resolver: Arc<dyn HostResolver>,
    roots_der: Vec<Vec<u8>>,
    policy: DestinationPolicy,
}

impl SafeSourceFetchProvider {
    pub fn from_system_roots() -> CoreResult<Self> {
        let native = rustls_native_certs::load_native_certs();
        if native.certs.is_empty() {
            return Err(CoreError::new(
                CoreErrorCode::UnsupportedCapability,
                "source.fetch TLS trust store is unavailable",
            )
            .with_stage("source.fetch.tls"));
        }
        let roots_der = native
            .certs
            .iter()
            .map(|certificate| certificate.as_ref().to_vec())
            .collect();
        Ok(Self {
            resolver: Arc::new(OsResolver),
            roots_der,
            policy: DestinationPolicy::PublicOnly,
        })
    }

    fn fetch_result(
        &self,
        request: &SourceFetchRequest,
        cancel: &CancelToken,
    ) -> CoreResult<SourceFetchResult> {
        request.validate()?;
        if !request.access_right_confirmed || !request.use_right_confirmed {
            return Err(CoreError::authorization_required(
                "source.fetch requires access and use right confirmation",
            )
            .with_stage("source.fetch.authorize"));
        }
        if request.declarant.trim().is_empty() {
            return Err(
                CoreError::validation("source.fetch rights declarant must not be empty")
                    .with_stage("source.fetch.authorize"),
            );
        }
        if cancel.is_cancelled() {
            return Err(
                CoreError::new(CoreErrorCode::Cancelled, "source.fetch was cancelled")
                    .with_stage("source.fetch"),
            );
        }
        let url = LinkUrl::parse(&request.url, MAX_SOURCE_FETCH_URL_BYTES).map_err(|error| {
            CoreError::invalid_input(error.message()).with_stage("source.fetch.validate")
        })?;
        let mut store = AssetStore::open(Path::new(&request.destination_dir)).map_err(|error| {
            CoreError::new(
                CoreErrorCode::Io,
                format!("source.fetch destination is not writable: {error}"),
            )
            .with_stage("source.fetch.stage")
        })?;
        let limits = FetchLimits {
            max_url_bytes: MAX_SOURCE_FETCH_URL_BYTES,
            max_redirects: SOURCE_FETCH_MAX_REDIRECTS,
            max_bytes: request.max_bytes,
            max_header_bytes: SOURCE_FETCH_MAX_HEADER_BYTES,
            connect_timeout: SOURCE_FETCH_CONNECT_TIMEOUT,
            io_idle_timeout: SOURCE_FETCH_IO_IDLE_TIMEOUT,
            request_deadline: SOURCE_FETCH_REQUEST_DEADLINE,
        };
        let roots: Vec<&[u8]> = self.roots_der.iter().map(Vec::as_slice).collect();
        let mut importer = LinkImporter::new(self.resolver.as_ref(), self.policy.clone(), limits);
        if !roots.is_empty() {
            importer = importer
                .with_root_certificates(&roots)
                .map_err(map_link_error)?;
        }
        let import = ImportRequest {
            url: request.url.clone(),
            authorization: ImportAuthorization {
                purpose: match request.purpose {
                    SourceFetchPurpose::ImportForEditing => DownloadPurpose::ImportForEditing,
                    SourceFetchPurpose::Archive => DownloadPurpose::Archive,
                },
                declarant: request.declarant.clone(),
                acquired_at: request
                    .acquired_at_ms
                    .map(|value| value.to_string())
                    .unwrap_or_else(now_millis_string),
                confirmed_access_right: request.access_right_confirmed,
                confirmed_use_right: request.use_right_confirmed,
            },
            authorized_origins: vec![url.origin()],
        };
        let token = CancellationToken::new();
        let result = thread::scope(|scope| {
            let stop = Arc::new(AtomicBool::new(false));
            let watcher_stop = Arc::clone(&stop);
            let watcher_token = token.clone();
            scope.spawn(move || {
                while !watcher_stop.load(Ordering::Acquire) {
                    if cancel.is_cancelled() {
                        watcher_token.cancel();
                        break;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
            });
            let result = importer.fetch_and_stage(&import, &mut store, &NoopObserver, &token);
            stop.store(true, Ordering::Release);
            result
        });
        let asset = result.map_err(map_link_error)?;
        let media_type = if asset.declared_content_type.is_empty() {
            media_type_for(asset.media_kind).to_owned()
        } else {
            asset.declared_content_type
        };
        let content_hash = ContentHash::new(asset.content_hash).map_err(|error| {
            CoreError::new(
                CoreErrorCode::Internal,
                format!("source.fetch produced an invalid content hash: {error}"),
            )
            .with_stage("source.fetch.commit")
        })?;
        Ok(SourceFetchResult {
            output_path: asset.ready_path,
            content_hash,
            media_type,
            byte_len: asset.byte_length,
            requested_url: asset.requested_url.to_string(),
            final_url: asset.final_url.to_string(),
            redirect_count: asset.redirect_count,
        })
    }
}

impl SourceFetchProvider for SafeSourceFetchProvider {
    fn fetch(
        &self,
        request: &SourceFetchRequest,
        cancel: &CancelToken,
    ) -> CoreResult<SourceFetchResult> {
        self.fetch_result(request, cancel)
    }
}

struct OsResolver;

impl HostResolver for OsResolver {
    fn resolve(&self, host: &str, port: u16) -> Result<Vec<IpAddr>, ResolveFailure> {
        let addresses = (host, port)
            .to_socket_addrs()
            .map_err(|_| ResolveFailure::Temporary)?;
        let addresses: Vec<IpAddr> = addresses.map(|address| address.ip()).collect();
        if addresses.is_empty() {
            Err(ResolveFailure::NoRecords)
        } else {
            Ok(addresses)
        }
    }
}

fn now_millis_string() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().to_string())
        .unwrap_or_else(|_| "0".to_owned())
}

fn media_type_for(kind: content::MediaKind) -> &'static str {
    match kind {
        content::MediaKind::Png => "image/png",
        content::MediaKind::Jpeg => "image/jpeg",
        content::MediaKind::Mp4 => "video/mp4",
        content::MediaKind::Wav => "audio/wav",
        content::MediaKind::Mp3 => "audio/mpeg",
        content::MediaKind::Vtt => "text/vtt",
        content::MediaKind::Srt => "application/x-subrip",
    }
}

fn map_link_error(error: LinkError) -> CoreError {
    let code = match error.code() {
        LinkErrorCode::InvalidUrl
        | LinkErrorCode::UrlTooLong
        | LinkErrorCode::NonAsciiUrl
        | LinkErrorCode::BackslashInUrl
        | LinkErrorCode::UserInfoNotAllowed
        | LinkErrorCode::UnsupportedScheme
        | LinkErrorCode::InvalidHost
        | LinkErrorCode::InvalidPort => CoreErrorCode::InvalidInput,
        LinkErrorCode::DestinationNotAuthorized
        | LinkErrorCode::AuthorizationNotConfirmed
        | LinkErrorCode::UnauthorizedRedirectOrigin
        | LinkErrorCode::AddressNotAllowed => CoreErrorCode::AuthorizationRequired,
        LinkErrorCode::ResolveFailed
        | LinkErrorCode::NoResolvedAddresses
        | LinkErrorCode::TlsHostnameInvalid
        | LinkErrorCode::TlsHandshakeFailed
        | LinkErrorCode::RedirectLimitExceeded
        | LinkErrorCode::RedirectWithoutLocation
        | LinkErrorCode::HttpStatus
        | LinkErrorCode::HeaderLimitExceeded
        | LinkErrorCode::MalformedResponse
        | LinkErrorCode::ContentEncodingUnsupported
        | LinkErrorCode::SizeLimitExceeded
        | LinkErrorCode::ConnectFailed
        | LinkErrorCode::TransportFailed
        | LinkErrorCode::StagingFailed
        | LinkErrorCode::CommitFailed => CoreErrorCode::Io,
        LinkErrorCode::Timeout => CoreErrorCode::RemoteTimeout,
        LinkErrorCode::TlsTrustNotConfigured => CoreErrorCode::UnsupportedCapability,
        LinkErrorCode::UnsupportedContentType
        | LinkErrorCode::UnsupportedSource
        | LinkErrorCode::ContentTypeMismatch => CoreErrorCode::ValidationFailed,
        LinkErrorCode::Cancelled => CoreErrorCode::Cancelled,
        LinkErrorCode::Internal => CoreErrorCode::Internal,
    };
    let mut mapped = CoreError::new(code, error.message())
        .with_stage(format!("source.fetch.{}", error.stage().as_str()));
    if error.retryable() && mapped.code != CoreErrorCode::RemoteTimeout {
        mapped = mapped.with_retryable(true);
    }
    if !error.suggestion().is_empty() {
        mapped = mapped.with_suggestion(error.suggestion());
    }
    mapped.with_details(serde_json::json!({
        "provider_code": error.code().as_str(),
        "provider_stage": error.stage().as_str()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use autov_contracts::ports::SourceFetchProvider;
    use std::fs;
    use std::io::{ErrorKind, Read, Write};
    use std::net::{Ipv4Addr, TcpListener};
    use std::path::{Path, PathBuf};
    use std::process;
    use std::sync::atomic::{AtomicU64, AtomicUsize};
    use std::sync::Mutex;
    use std::time::Instant;

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new() -> Self {
            let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("autov-source-fetch-{}-{id}", process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create test directory");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    struct FakeResolver {
        addresses: Vec<IpAddr>,
    }

    impl HostResolver for FakeResolver {
        fn resolve(&self, _host: &str, _port: u16) -> Result<Vec<IpAddr>, ResolveFailure> {
            Ok(self.addresses.clone())
        }
    }

    struct SequenceResolver {
        answers: Mutex<Vec<Vec<IpAddr>>>,
        calls: AtomicUsize,
    }

    impl HostResolver for SequenceResolver {
        fn resolve(&self, _host: &str, _port: u16) -> Result<Vec<IpAddr>, ResolveFailure> {
            let index = self.calls.fetch_add(1, Ordering::SeqCst);
            let answers = self.answers.lock().expect("resolver answers");
            Ok(answers
                .get(index)
                .or_else(|| answers.last())
                .cloned()
                .unwrap_or_default())
        }
    }

    fn test_provider(policy: DestinationPolicy, addresses: Vec<IpAddr>) -> SafeSourceFetchProvider {
        SafeSourceFetchProvider {
            resolver: Arc::new(FakeResolver { addresses }),
            roots_der: Vec::new(),
            policy,
        }
    }

    fn request(url: String, destination: &Path, max_bytes: u64) -> SourceFetchRequest {
        SourceFetchRequest {
            url,
            destination_dir: destination.to_string_lossy().into_owned(),
            max_bytes,
            authorization_ref: "grant-test".to_owned(),
            purpose: SourceFetchPurpose::ImportForEditing,
            access_right_confirmed: true,
            use_right_confirmed: true,
            declarant: "test-user".to_owned(),
            acquired_at_ms: Some(1_700_000_000_000),
        }
    }

    fn png_bytes() -> Vec<u8> {
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
    }

    fn png_response() -> Vec<u8> {
        let body = png_bytes();
        let mut response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        response.extend_from_slice(&body);
        response
    }

    struct TestServer {
        port: u16,
        stop: Arc<AtomicBool>,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl TestServer {
        fn start(response: Vec<u8>) -> Self {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind loopback");
            let port = listener.local_addr().expect("local address").port();
            listener
                .set_nonblocking(true)
                .expect("nonblocking listener");
            let stop = Arc::new(AtomicBool::new(false));
            let thread_stop = Arc::clone(&stop);
            let thread = thread::spawn(move || {
                let mut buffer = [0_u8; 8192];
                while !thread_stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.read(&mut buffer);
                            let _ = stream.write_all(&response);
                            let _ = stream.flush();
                            break;
                        }
                        Err(error) if error.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                port,
                stop,
                thread: Some(thread),
            }
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    struct SlowServer {
        port: u16,
        stop: Arc<AtomicBool>,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl SlowServer {
        fn start() -> Self {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind loopback");
            let port = listener.local_addr().expect("local address").port();
            listener
                .set_nonblocking(true)
                .expect("nonblocking listener");
            let stop = Arc::new(AtomicBool::new(false));
            let thread_stop = Arc::clone(&stop);
            let thread = thread::spawn(move || {
                let mut buffer = [0_u8; 8192];
                while !thread_stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.read(&mut buffer);
                            let _ = stream.write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 8\r\nConnection: close\r\n\r\n",
                            );
                            let _ = stream.flush();
                            while !thread_stop.load(Ordering::Acquire) {
                                thread::sleep(Duration::from_millis(10));
                            }
                            break;
                        }
                        Err(error) if error.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                port,
                stop,
                thread: Some(thread),
            }
        }
    }

    impl Drop for SlowServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    fn staging_is_empty(destination: &Path) -> bool {
        AssetStore::open(destination)
            .expect("open asset store")
            .staging_entries()
            .expect("list staging")
            .is_empty()
    }

    fn ready_is_empty(destination: &Path) -> bool {
        fs::read_dir(destination.join("ready"))
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(true)
    }

    fn provider_code(error: &CoreError) -> Option<&str> {
        error
            .details
            .as_ref()
            .and_then(|details| details.get("provider_code"))
            .and_then(serde_json::Value::as_str)
    }

    #[test]
    fn fixture_loopback_fetch_hashes_and_stages_png() {
        let directory = TestDir::new();
        let server = TestServer::start(png_response());
        let provider = test_provider(
            DestinationPolicy::fixture_loopback(&["source.test"]),
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        );
        let bytes = png_bytes();
        let result = provider
            .fetch(
                &request(
                    format!(
                        "http://source.test:{}/image.png?token=very-secret",
                        server.port
                    ),
                    directory.path(),
                    1024,
                ),
                &CancelToken::new(),
            )
            .expect("fetch png");
        assert_eq!(result.byte_len, bytes.len() as u64);
        assert_eq!(result.media_type, "image/png");
        assert_eq!(result.content_hash, ContentHash::from_bytes(&bytes));
        assert!(result.requested_url.contains("?<redacted>"));
        assert!(!result.requested_url.contains("very-secret"));
        assert!(!result.final_url.contains("very-secret"));
        let output = Path::new(&result.output_path);
        assert!(output.is_file());
        assert!(output.starts_with(directory.path()));
        assert!(staging_is_empty(directory.path()));
    }

    #[test]
    fn system_trust_store_constructs_the_production_provider() {
        SafeSourceFetchProvider::from_system_roots().expect("system trust store must be available");
    }

    #[test]
    fn public_only_rejects_non_public_destinations() {
        let directory = TestDir::new();
        let provider = test_provider(
            DestinationPolicy::PublicOnly,
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        );
        for url in [
            "http://127.0.0.1:9/file",
            "http://10.0.0.1:9/file",
            "http://169.254.169.254/latest/meta-data",
            "http://[::1]:9/file",
            "http://[::ffff:127.0.0.1]:9/file",
        ] {
            let error = provider
                .fetch(
                    &request(url.to_owned(), directory.path(), 1024),
                    &CancelToken::new(),
                )
                .expect_err("non-public destination must be rejected");
            assert_eq!(error.code, CoreErrorCode::AuthorizationRequired, "{url}");
            assert_eq!(provider_code(&error), Some("address_not_allowed"), "{url}");
        }
    }

    #[test]
    fn public_only_rejects_a_host_if_any_resolved_address_is_non_public() {
        let directory = TestDir::new();
        let provider = test_provider(
            DestinationPolicy::PublicOnly,
            vec![
                IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
                IpAddr::V4(Ipv4Addr::LOCALHOST),
            ],
        );
        let error = provider
            .fetch(
                &request("http://mixed.test/file".to_owned(), directory.path(), 1024),
                &CancelToken::new(),
            )
            .expect_err("a mixed public/private resolution must be rejected");
        assert_eq!(error.code, CoreErrorCode::AuthorizationRequired);
        assert_eq!(provider_code(&error), Some("address_not_allowed"));
    }

    #[test]
    fn public_only_rejects_reserved_and_transition_address_literals() {
        let directory = TestDir::new();
        let provider = test_provider(
            DestinationPolicy::PublicOnly,
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        );
        for url in [
            "http://100.64.0.1:9/file",
            "http://192.0.2.1:9/file",
            "http://198.18.0.1:9/file",
            "http://0.0.0.0:9/file",
            "http://224.0.0.1:9/file",
            "http://240.0.0.1:9/file",
            "http://[64:ff9b::7f00:1]:9/file",
            "http://[64:ff9b:1::7f00:1]:9/file",
            "http://[2002:7f00:1::]:9/file",
            "http://[2001::1]:9/file",
            "http://[fe80::1]:9/file",
            "http://[fd00::1]:9/file",
            "http://[ff02::1]:9/file",
            "http://[::]:9/file",
            "http://[2001:db8::1]:9/file",
        ] {
            let error = provider
                .fetch(
                    &request(url.to_owned(), directory.path(), 1024),
                    &CancelToken::new(),
                )
                .expect_err("reserved or transition destination must be rejected");
            assert_eq!(error.code, CoreErrorCode::AuthorizationRequired, "{url}");
            assert_eq!(provider_code(&error), Some("address_not_allowed"), "{url}");
        }
    }

    #[test]
    fn same_origin_redirect_revalidates_private_dns_rebinding() {
        let directory = TestDir::new();
        let server = TestServer::start(
            b"HTTP/1.1 302 Found\r\nLocation: /second\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_vec(),
        );
        let resolver = Arc::new(SequenceResolver {
            answers: Mutex::new(vec![
                vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
                vec![IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))],
            ]),
            calls: AtomicUsize::new(0),
        });
        let observed = Arc::clone(&resolver);
        let provider = SafeSourceFetchProvider {
            resolver,
            roots_der: Vec::new(),
            policy: DestinationPolicy::fixture_loopback(&["source.test"]),
        };
        let error = provider
            .fetch(
                &request(
                    format!("http://source.test:{}/file", server.port),
                    directory.path(),
                    1024,
                ),
                &CancelToken::new(),
            )
            .expect_err("a rebound private resolution after redirect must be rejected");
        assert_eq!(error.code, CoreErrorCode::AuthorizationRequired);
        assert_eq!(provider_code(&error), Some("address_not_allowed"));
        assert_eq!(observed.calls.load(Ordering::SeqCst), 2);
        assert!(staging_is_empty(directory.path()));
        assert!(ready_is_empty(directory.path()));
    }

    #[test]
    fn url_path_traversal_attempt_stays_in_content_addressed_ready_dir() {
        let directory = TestDir::new();
        let server = TestServer::start(png_response());
        let provider = test_provider(
            DestinationPolicy::fixture_loopback(&["source.test"]),
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        );
        let result = provider
            .fetch(
                &request(
                    format!("http://source.test:{}/../../escape.png", server.port),
                    directory.path(),
                    1024,
                ),
                &CancelToken::new(),
            )
            .expect("URL path traversal attempt must not affect controlled output naming");
        let output = Path::new(&result.output_path);
        let ready_dir = directory.path().join("ready");
        assert_eq!(output.parent(), Some(ready_dir.as_path()));
        assert_eq!(
            output.file_name().and_then(|name| name.to_str()),
            Some(result.content_hash.as_str())
        );
        assert!(!directory.path().join("escape.png").exists());
        assert!(!ready_dir.join("escape.png").exists());
    }

    #[test]
    fn unconfirmed_rights_are_rejected_before_network_access() {
        let directory = TestDir::new();
        let provider = test_provider(
            DestinationPolicy::fixture_loopback(&["source.test"]),
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        );
        let mut request = request("http://source.test/file".to_owned(), directory.path(), 1024);
        request.use_right_confirmed = false;
        let error = provider
            .fetch(&request, &CancelToken::new())
            .expect_err("unconfirmed use right must be rejected");
        assert_eq!(error.code, CoreErrorCode::AuthorizationRequired);
    }

    #[test]
    fn contract_origin_helper_matches_the_provider_parser() {
        for url in [
            "HTTPS://Media.Example.INVALID:443/clip.mp4?token=secret",
            "http://example.com:80/file",
            "http://example.com:8080/file",
            "http://[2001:db8::1]:8080/file",
        ] {
            let parsed = LinkUrl::parse(url, MAX_SOURCE_FETCH_URL_BYTES).expect("provider URL");
            assert_eq!(
                autov_contracts::capability::source_fetch_origin(url).expect("contract origin"),
                parsed.origin().to_string(),
                "{url}"
            );
        }
    }

    #[test]
    fn https_without_configured_roots_fails_closed() {
        let directory = TestDir::new();
        let provider = test_provider(
            DestinationPolicy::fixture_loopback(&["source.test"]),
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        );
        let error = provider
            .fetch(
                &request(
                    "https://source.test/file".to_owned(),
                    directory.path(),
                    1024,
                ),
                &CancelToken::new(),
            )
            .expect_err("https without trust roots must fail");
        assert_eq!(error.code, CoreErrorCode::UnsupportedCapability);
        assert_eq!(provider_code(&error), Some("tls_trust_not_configured"));
    }

    #[test]
    fn redirect_to_unlisted_origin_is_rejected_and_staging_cleaned() {
        let directory = TestDir::new();
        let server = TestServer::start(
            b"HTTP/1.1 302 Found\r\nLocation: http://redirect.test:9/file\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_vec(),
        );
        let provider = test_provider(
            DestinationPolicy::fixture_loopback(&["source.test", "redirect.test"]),
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        );
        let error = provider
            .fetch(
                &request(
                    format!("http://source.test:{}/file", server.port),
                    directory.path(),
                    1024,
                ),
                &CancelToken::new(),
            )
            .expect_err("cross-origin redirect must be rejected");
        assert_eq!(error.code, CoreErrorCode::AuthorizationRequired);
        assert_eq!(provider_code(&error), Some("unauthorized_redirect_origin"));
        assert!(staging_is_empty(directory.path()));
        assert!(ready_is_empty(directory.path()));
    }

    #[test]
    fn oversized_response_leaves_no_staged_or_ready_asset() {
        let directory = TestDir::new();
        let server = TestServer::start(png_response());
        let provider = test_provider(
            DestinationPolicy::fixture_loopback(&["source.test"]),
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        );
        let error = provider
            .fetch(
                &request(
                    format!("http://source.test:{}/image.png", server.port),
                    directory.path(),
                    4,
                ),
                &CancelToken::new(),
            )
            .expect_err("response above max_bytes must fail");
        assert_eq!(provider_code(&error), Some("size_limit_exceeded"));
        assert!(staging_is_empty(directory.path()));
        assert!(ready_is_empty(directory.path()));
    }

    #[test]
    fn cancelled_token_is_reported_without_network_access() {
        let directory = TestDir::new();
        let provider = test_provider(
            DestinationPolicy::fixture_loopback(&["source.test"]),
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        );
        let cancel = CancelToken::new();
        cancel.cancel();
        let error = provider
            .fetch(
                &request("http://source.test/file".to_owned(), directory.path(), 1024),
                &cancel,
            )
            .expect_err("cancelled fetch must fail");
        assert_eq!(error.code, CoreErrorCode::Cancelled);
    }

    #[test]
    fn cancellation_interrupts_an_in_progress_body_read() {
        let directory = TestDir::new();
        let server = SlowServer::start();
        let provider = test_provider(
            DestinationPolicy::fixture_loopback(&["source.test"]),
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        );
        let cancel = CancelToken::new();
        let cancel_from_thread = cancel.clone();
        let canceller = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            cancel_from_thread.cancel();
        });
        let started = Instant::now();
        let error = provider
            .fetch(
                &request(
                    format!("http://source.test:{}/slow.png", server.port),
                    directory.path(),
                    1024,
                ),
                &cancel,
            )
            .expect_err("in-progress fetch must observe cancellation");
        let elapsed = started.elapsed();
        let _ = canceller.join();
        assert_eq!(error.code, CoreErrorCode::Cancelled);
        assert!(
            elapsed < Duration::from_secs(2),
            "cancellation took too long: {elapsed:?}"
        );
        assert!(staging_is_empty(directory.path()));
    }

    #[test]
    fn timeout_maps_to_remote_timeout_without_automatic_retry() {
        let mapped = map_link_error(LinkError::new(
            LinkErrorCode::Timeout,
            crate::source_fetch::error::Stage::ResponseBody,
            None,
            "timed out",
        ));
        assert_eq!(mapped.code, CoreErrorCode::RemoteTimeout);
        assert!(!mapped.retryable);
    }
}
