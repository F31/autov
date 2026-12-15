//! Direct-link fetch pipeline with per-hop resolution, pinned connections,
//! redirect authorization, streaming byte limits, timeouts and cancellation.
//!
//! The fixture connects only to addresses returned by its injected resolver
//! and validated by `DestinationPolicy`; it never re-resolves between
//! validation and connect. HTTPS uses rustls with an explicit trust store and
//! verifies the certificate against the URL host while the socket is connected
//! to the already validated IP.

use crate::content::{self, ContentRejection};
use crate::error::{ErrorCode, LinkError, Stage};
use crate::policy::{
    DestinationError, DestinationPolicy, HostResolver, ResolveFailure, ValidatedDestination,
};
use crate::sha256::{self, Sha256};
use crate::store::{AssetStore, ImportAuthorization, ReadyAsset, RightsRecord};
use crate::url::{LinkUrl, Origin, RedactedUrl, Scheme, UrlError};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CONTROL_POLL_INTERVAL: Duration = Duration::from_millis(25);
const SNIFF_PREFIX_LIMIT: usize = 512;
const MAX_RESPONSE_HEADER_COUNT: usize = 128;
const MAX_CHUNK_SIZE_LINE: usize = 64;
const MAX_TRAILER_LINE: usize = 1024;
static NEXT_STAGING_ID: AtomicU64 = AtomicU64::new(0);

/// Fixture limits. These are explicit test configuration, not product
/// defaults; the product must freeze its own limits separately.
#[derive(Debug, Clone)]
pub struct FetchLimits {
    pub max_url_bytes: usize,
    pub max_redirects: u32,
    pub max_bytes: u64,
    pub max_header_bytes: usize,
    pub connect_timeout: Duration,
    pub io_idle_timeout: Duration,
    pub request_deadline: Duration,
}

impl FetchLimits {
    pub fn fixture() -> Self {
        Self {
            max_url_bytes: 2048,
            max_redirects: 3,
            max_bytes: 4096,
            max_header_bytes: 8192,
            connect_timeout: Duration::from_millis(500),
            io_idle_timeout: Duration::from_millis(300),
            request_deadline: Duration::from_secs(4),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchEventKind {
    RequestStarted,
    ResponseReceived,
    RedirectFollowed,
    DownloadCompleted,
    RequestFailed,
}

impl FetchEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RequestStarted => "request_started",
            Self::ResponseReceived => "response_received",
            Self::RedirectFollowed => "redirect_followed",
            Self::DownloadCompleted => "download_completed",
            Self::RequestFailed => "request_failed",
        }
    }
}

/// Redacted audit event. It never carries query strings, credentials, raw
/// response headers or bodies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchEvent {
    pub kind: FetchEventKind,
    pub target: Option<RedactedUrl>,
    pub fingerprint: Option<String>,
    pub detail: String,
}

impl FetchEvent {
    pub fn log_line(&self) -> String {
        format!(
            "event={} target={} fingerprint={} detail={}",
            self.kind.as_str(),
            self.target
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_else(|| "<none>".to_string()),
            self.fingerprint.as_deref().unwrap_or("<none>"),
            self.detail
        )
    }
}

pub trait FetchObserver: Send + Sync {
    fn on_event(&self, event: &FetchEvent);
}

pub struct NoopObserver;

impl FetchObserver for NoopObserver {
    fn on_event(&self, _event: &FetchEvent) {}
}

/// Cooperative cancellation flag shared with the fetch call.
#[derive(Clone, Default)]
pub struct CancellationToken {
    flag: Arc<AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// Explicit user authorization for one direct-link import.
#[derive(Debug, Clone)]
pub struct ImportRequest {
    pub url: String,
    pub authorization: ImportAuthorization,
    pub authorized_origins: Vec<Origin>,
}

pub struct LinkImporter<'a> {
    resolver: &'a dyn HostResolver,
    policy: DestinationPolicy,
    limits: FetchLimits,
    tls_config: Option<Arc<ClientConfig>>,
}

impl<'a> LinkImporter<'a> {
    pub fn new(
        resolver: &'a dyn HostResolver,
        policy: DestinationPolicy,
        limits: FetchLimits,
    ) -> Self {
        Self {
            resolver,
            policy,
            limits,
            tls_config: None,
        }
    }

    /// Install explicit trust anchors (DER) for https. No system root store is
    /// loaded implicitly; without roots https fails closed.
    pub fn with_root_certificates(mut self, roots_der: &[&[u8]]) -> Result<Self, LinkError> {
        if roots_der.is_empty() {
            return Err(LinkError::new(
                ErrorCode::TlsTrustNotConfigured,
                Stage::Validate,
                None,
                "no TLS root certificates were provided",
            ));
        }
        let mut roots = RootCertStore::empty();
        for der in roots_der {
            let certificate = rustls::pki_types::CertificateDer::from(der.to_vec());
            roots.add(certificate).map_err(|_| {
                LinkError::new(
                    ErrorCode::TlsTrustNotConfigured,
                    Stage::Validate,
                    None,
                    "TLS root certificate is not valid DER",
                )
            })?;
        }
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| {
                LinkError::new(
                    ErrorCode::TlsTrustNotConfigured,
                    Stage::Validate,
                    None,
                    "TLS protocol versions are unavailable",
                )
            })?
            .with_root_certificates(roots)
            .with_no_client_auth();
        self.tls_config = Some(Arc::new(config));
        Ok(self)
    }

    pub fn limits(&self) -> &FetchLimits {
        &self.limits
    }

    /// Fetch one authorized link, validate its bytes and register a ready
    /// asset only on complete success.
    pub fn fetch_and_stage(
        &self,
        request: &ImportRequest,
        store: &mut AssetStore,
        observer: &dyn FetchObserver,
        cancel: &CancellationToken,
    ) -> Result<ReadyAsset, LinkError> {
        let initial = LinkUrl::parse(&request.url, self.limits.max_url_bytes).ok();
        let initial_target = initial.as_ref().map(LinkUrl::redacted);
        let initial_fingerprint = initial.as_ref().map(LinkUrl::secret_fingerprint);
        let result = self.run(request, store, observer, cancel);
        match &result {
            Ok(asset) => observer.on_event(&FetchEvent {
                kind: FetchEventKind::DownloadCompleted,
                target: Some(asset.final_url.clone()),
                fingerprint: Some(asset.source_fingerprint.clone()),
                detail: format!(
                    "bytes={} sha256={} redirects={}",
                    asset.byte_length, asset.content_hash, asset.redirect_count
                ),
            }),
            Err(error) => observer.on_event(&FetchEvent {
                kind: FetchEventKind::RequestFailed,
                target: error.target().cloned().or(initial_target),
                fingerprint: initial_fingerprint,
                detail: format!(
                    "code={} stage={}",
                    error.code().as_str(),
                    error.stage().as_str()
                ),
            }),
        }
        result
    }

    fn run(
        &self,
        request: &ImportRequest,
        store: &mut AssetStore,
        observer: &dyn FetchObserver,
        cancel: &CancellationToken,
    ) -> Result<ReadyAsset, LinkError> {
        let limits = &self.limits;
        let mut url = LinkUrl::parse(&request.url, limits.max_url_bytes).map_err(map_url_error)?;
        let initial_target = url.redacted();
        let initial_fingerprint = url.secret_fingerprint();

        if !request.authorization.confirmed_access_right
            || !request.authorization.confirmed_use_right
        {
            return Err(LinkError::new(
                ErrorCode::AuthorizationNotConfirmed,
                Stage::Validate,
                Some(initial_target),
                "access and use right confirmation is required before download",
            ));
        }
        if !request
            .authorized_origins
            .iter()
            .any(|origin| origin == &url.origin())
        {
            return Err(LinkError::new(
                ErrorCode::DestinationNotAuthorized,
                Stage::Validate,
                Some(initial_target),
                "origin is not in the authorized destination set",
            ));
        }
        if cancel.is_cancelled() {
            return Err(cancelled_error(&initial_target, Stage::Validate));
        }
        let deadline = Instant::now()
            .checked_add(limits.request_deadline)
            .ok_or_else(|| {
                LinkError::new(
                    ErrorCode::Internal,
                    Stage::Validate,
                    Some(initial_target.clone()),
                    "request deadline could not be represented",
                )
            })?;

        let mut redirects = 0u32;
        loop {
            let target = url.redacted();

            if url.scheme() == Scheme::Https && self.tls_config.is_none() {
                return Err(LinkError::new(
                    ErrorCode::TlsTrustNotConfigured,
                    Stage::Validate,
                    Some(target),
                    "https requested without an explicit trust store",
                ));
            }

            // Resolve once per hop. A literal IP skips DNS but still goes
            // through the same address policy.
            let resolved: Vec<IpAddr> = match url.host().ip_literal() {
                Some(ip) => vec![ip],
                None => self
                    .resolver
                    .resolve(&url.host().resolver_name(), url.port())
                    .map_err(|failure| match failure {
                        ResolveFailure::NoRecords => LinkError::new(
                            ErrorCode::NoResolvedAddresses,
                            Stage::Resolve,
                            Some(target.clone()),
                            "host has no resolved addresses",
                        ),
                        ResolveFailure::Temporary => LinkError::new(
                            ErrorCode::ResolveFailed,
                            Stage::Resolve,
                            Some(target.clone()),
                            "host resolution failed",
                        ),
                    })?,
            };
            let validated = self
                .policy
                .check_resolved(url.host(), &resolved)
                .map_err(|error| match error {
                    DestinationError::NoAddresses => LinkError::new(
                        ErrorCode::NoResolvedAddresses,
                        Stage::Resolve,
                        Some(target.clone()),
                        "host has no resolved addresses",
                    ),
                    DestinationError::AddressRejected { ip, class } => LinkError::new(
                        ErrorCode::AddressNotAllowed,
                        Stage::Resolve,
                        Some(target.clone()),
                        format!("resolved address {} rejected ({})", ip, class.as_str()),
                    ),
                })?;

            observer.on_event(&FetchEvent {
                kind: FetchEventKind::RequestStarted,
                target: Some(target.clone()),
                fingerprint: Some(initial_fingerprint.clone()),
                detail: format!("hop={} ip={}", redirects, validated.ip),
            });

            let connection = self.connect(&url, &validated, deadline, cancel, &target)?;
            let mut reader =
                ResponseReader::new(connection, limits, deadline, cancel.clone(), target.clone());
            reader.send_request(&url)?;
            let head = reader.read_head()?;

            if matches!(head.status, 301 | 302 | 303 | 307 | 308) {
                let location = head.location.ok_or_else(|| {
                    LinkError::new(
                        ErrorCode::RedirectWithoutLocation,
                        Stage::ResponseHeaders,
                        Some(target.clone()),
                        "redirect response has no Location header",
                    )
                })?;
                if redirects >= limits.max_redirects {
                    return Err(LinkError::new(
                        ErrorCode::RedirectLimitExceeded,
                        Stage::ResponseHeaders,
                        Some(target),
                        format!("redirect limit {} exceeded", limits.max_redirects),
                    ));
                }
                let next = url
                    .resolve_redirect(&location, limits.max_url_bytes)
                    .map_err(|error| redirect_url_error(error, &target))?;
                if next.origin() != url.origin()
                    && !request
                        .authorized_origins
                        .iter()
                        .any(|origin| origin == &next.origin())
                {
                    return Err(LinkError::new(
                        ErrorCode::UnauthorizedRedirectOrigin,
                        Stage::ResponseHeaders,
                        Some(target),
                        "cross-origin redirect target is not in the authorized destination set",
                    ));
                }
                redirects += 1;
                observer.on_event(&FetchEvent {
                    kind: FetchEventKind::RedirectFollowed,
                    target: Some(next.redacted()),
                    fingerprint: Some(initial_fingerprint.clone()),
                    detail: format!("status={} redirects={}", head.status, redirects),
                });
                url = next;
                continue;
            }

            if !(200..=299).contains(&head.status) {
                let retryable = head.status >= 500 || head.status == 408 || head.status == 429;
                return Err(LinkError::new(
                    ErrorCode::HttpStatus,
                    Stage::ResponseHeaders,
                    Some(target),
                    format!("http status {}", head.status),
                )
                .with_retryable(retryable));
            }

            observer.on_event(&FetchEvent {
                kind: FetchEventKind::ResponseReceived,
                target: Some(target.clone()),
                fingerprint: Some(initial_fingerprint.clone()),
                detail: format!("status={}", head.status),
            });

            let guard = StagingGuard::create(store, &target)?;
            let mut collector = BodyCollector::new(limits.max_bytes, &target, guard);
            reader.stage = Stage::ResponseBody;
            match head.framing {
                Framing::Chunked => read_chunked_body(&mut reader, &mut collector)?,
                Framing::Length(length) => {
                    reader.take_exact(length, |data| collector.insert(data))?;
                }
                Framing::UntilClose => read_until_close(&mut reader, &mut collector)?,
            }
            let collected = collector.finish()?;

            let detected = content::sniff(&collected.prefix);
            let media_kind =
                content::validate_declared(head.declared_content_type.as_deref(), detected)
                    .map_err(|rejection| content_error(rejection, &target))?;

            // A cancel that arrived after the body completed still prevents
            // registration. The Job-level cancel/commit race is out of scope
            // for this fixture.
            if cancel.is_cancelled() {
                return Err(cancelled_error(&target, Stage::Commit));
            }

            let declared_content_type = head
                .declared_content_type
                .as_deref()
                .map(content::normalize_media_type)
                .unwrap_or_default();
            let rights = RightsRecord::from_authorization(
                &request.authorization,
                initial_target.clone(),
                initial_fingerprint.clone(),
            );
            let asset = ReadyAsset {
                content_hash: sha256::hex(&collected.digest),
                byte_length: collected.total_bytes,
                media_kind,
                declared_content_type,
                requested_url: initial_target.clone(),
                final_url: target.clone(),
                source_fingerprint: initial_fingerprint.clone(),
                redirect_count: redirects,
                rights,
                ready_path: String::new(),
            };
            let mut guard = collected.guard;
            let staged_path = guard.path().to_path_buf();
            let ready = store
                .commit_staged(&staged_path, asset)
                .map_err(|error| error.with_target(target.clone()))?;
            guard.mark_committed();
            return Ok(ready);
        }
    }

    fn connect(
        &self,
        url: &LinkUrl,
        validated: &ValidatedDestination,
        deadline: Instant,
        cancel: &CancellationToken,
        target: &RedactedUrl,
    ) -> Result<Conn, LinkError> {
        if cancel.is_cancelled() {
            return Err(cancelled_error(target, Stage::Connect));
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(timeout_error(
                target,
                Stage::Connect,
                "request deadline exceeded before connect",
            ));
        }
        let remaining = deadline.saturating_duration_since(now);
        let connect_timeout = self.limits.connect_timeout.min(remaining);
        let socket = SocketAddr::new(validated.ip, url.port());
        let stream = TcpStream::connect_timeout(&socket, connect_timeout).map_err(|_| {
            LinkError::new(
                ErrorCode::ConnectFailed,
                Stage::Connect,
                Some(target.clone()),
                "tcp connect failed",
            )
        })?;
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(CONTROL_POLL_INTERVAL))
            .map_err(|_| transport_setup_error(target))?;
        let write_timeout = remaining.min(self.limits.io_idle_timeout);
        stream
            .set_write_timeout(Some(write_timeout.max(Duration::from_millis(1))))
            .map_err(|_| transport_setup_error(target))?;

        match url.scheme() {
            Scheme::Http => Ok(Conn::Plain(stream)),
            Scheme::Https => {
                let config = self.tls_config.as_ref().ok_or_else(|| {
                    LinkError::new(
                        ErrorCode::TlsTrustNotConfigured,
                        Stage::Validate,
                        Some(target.clone()),
                        "https requested without an explicit trust store",
                    )
                })?;
                let server_name =
                    ServerName::try_from(url.host().resolver_name()).map_err(|_| {
                        LinkError::new(
                            ErrorCode::TlsHostnameInvalid,
                            Stage::Connect,
                            Some(target.clone()),
                            "host name is not a valid TLS server name",
                        )
                    })?;
                let connection =
                    ClientConnection::new(Arc::clone(config), server_name).map_err(|_| {
                        LinkError::new(
                            ErrorCode::TlsHandshakeFailed,
                            Stage::Connect,
                            Some(target.clone()),
                            "TLS client setup failed",
                        )
                    })?;
                Ok(Conn::Tls(Box::new(StreamOwned::new(connection, stream))))
            }
        }
    }
}

fn map_url_error(error: UrlError) -> LinkError {
    LinkError::new(error.code(), Stage::Validate, None, error.message())
}

fn redirect_url_error(error: UrlError, target: &RedactedUrl) -> LinkError {
    LinkError::new(
        error.code(),
        Stage::ResponseHeaders,
        Some(target.clone()),
        error.message(),
    )
}

fn cancelled_error(target: &RedactedUrl, stage: Stage) -> LinkError {
    LinkError::new(
        ErrorCode::Cancelled,
        stage,
        Some(target.clone()),
        "download cancelled",
    )
}

fn timeout_error(target: &RedactedUrl, stage: Stage, message: &'static str) -> LinkError {
    LinkError::new(ErrorCode::Timeout, stage, Some(target.clone()), message)
}

fn transport_setup_error(target: &RedactedUrl) -> LinkError {
    LinkError::new(
        ErrorCode::TransportFailed,
        Stage::Connect,
        Some(target.clone()),
        "socket timeout configuration failed",
    )
}

fn content_error(rejection: ContentRejection, target: &RedactedUrl) -> LinkError {
    let code = match rejection {
        ContentRejection::MissingContentType | ContentRejection::UnsupportedContentType => {
            ErrorCode::UnsupportedContentType
        }
        ContentRejection::UnsupportedSource => ErrorCode::UnsupportedSource,
        ContentRejection::ContentTypeMismatch => ErrorCode::ContentTypeMismatch,
    };
    LinkError::new(
        code,
        Stage::ContentValidation,
        Some(target.clone()),
        rejection.message(),
    )
}

enum Conn {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Conn {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buffer),
            Self::Tls(stream) => stream.read(buffer),
        }
    }

    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(buffer),
            Self::Tls(stream) => stream.write(buffer),
        }
    }

    fn is_handshaking(&self) -> bool {
        match self {
            Self::Plain(_) => false,
            Self::Tls(stream) => stream.conn.is_handshaking(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Framing {
    Chunked,
    Length(u64),
    UntilClose,
}

struct ResponseHead {
    status: u16,
    framing: Framing,
    declared_content_type: Option<String>,
    location: Option<String>,
}

struct ResponseReader {
    conn: Conn,
    buffer: Vec<u8>,
    position: usize,
    stage: Stage,
    cancel: CancellationToken,
    target: RedactedUrl,
    deadline: Instant,
    io_idle_timeout: Duration,
    max_header_bytes: usize,
    max_bytes: u64,
    last_progress: Instant,
}

impl ResponseReader {
    fn new(
        conn: Conn,
        limits: &FetchLimits,
        deadline: Instant,
        cancel: CancellationToken,
        target: RedactedUrl,
    ) -> Self {
        Self {
            conn,
            buffer: Vec::new(),
            position: 0,
            stage: Stage::Request,
            cancel,
            target,
            deadline,
            io_idle_timeout: limits.io_idle_timeout,
            max_header_bytes: limits.max_header_bytes,
            max_bytes: limits.max_bytes,
            last_progress: Instant::now(),
        }
    }

    fn send_request(&mut self, url: &LinkUrl) -> Result<(), LinkError> {
        self.stage = Stage::Request;
        // No Authorization or Cookie header exists in this slice; credentials
        // travel only as URL query parameters to the original origin.
        let request = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: autov-glink-fixture/0.1\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
            url.request_target(),
            url.authority_header()
        );
        let bytes = request.as_bytes();
        let mut offset = 0usize;
        while offset < bytes.len() {
            self.check_control()?;
            match self.conn.write(&bytes[offset..]) {
                Ok(0) => {
                    return Err(self.transport_error("connection closed while sending request"))
                }
                Ok(written) => {
                    offset += written;
                    self.last_progress = Instant::now();
                }
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock
                        || error.kind() == io::ErrorKind::TimedOut =>
                {
                    self.check_control()?;
                }
                Err(_) => return Err(self.io_error()),
            }
        }
        Ok(())
    }

    fn read_head(&mut self) -> Result<ResponseHead, LinkError> {
        self.stage = Stage::ResponseHeaders;
        loop {
            if let Some(relative) = find_bytes(&self.buffer[self.position..], b"\r\n\r\n") {
                let end = self.position + relative + 4;
                if end - self.position > self.max_header_bytes {
                    return Err(self.protocol_error(
                        ErrorCode::HeaderLimitExceeded,
                        "response headers exceed the configured byte limit",
                    ));
                }
                let head_bytes = self.buffer[self.position..end - 4].to_vec();
                self.position = end;
                let head = parse_response_head(&head_bytes, self.max_bytes, &self.target)?;
                if (100..200).contains(&head.status) {
                    continue;
                }
                return Ok(head);
            }
            if self.buffer.len() - self.position > self.max_header_bytes {
                return Err(self.protocol_error(
                    ErrorCode::HeaderLimitExceeded,
                    "response headers exceed the configured byte limit",
                ));
            }
            if !self.fill_or_eof()? {
                return Err(
                    self.transport_error("connection closed before the response headers completed")
                );
            }
        }
    }

    fn fill_or_eof(&mut self) -> Result<bool, LinkError> {
        if self.position > 0 {
            self.buffer.drain(..self.position);
            self.position = 0;
        }
        loop {
            self.check_control()?;
            let mut chunk = [0u8; 4096];
            match self.conn.read(&mut chunk) {
                Ok(0) => return Ok(false),
                Ok(count) => {
                    self.last_progress = Instant::now();
                    self.buffer.extend_from_slice(&chunk[..count]);
                    return Ok(true);
                }
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock
                        || error.kind() == io::ErrorKind::TimedOut =>
                {
                    self.check_control()?;
                }
                Err(_) => return Err(self.io_error()),
            }
        }
    }

    fn check_control(&self) -> Result<(), LinkError> {
        if self.cancel.is_cancelled() {
            return Err(cancelled_error(&self.target, self.stage));
        }
        let now = Instant::now();
        if now >= self.deadline {
            return Err(timeout_error(
                &self.target,
                self.stage,
                "request deadline exceeded",
            ));
        }
        if now.duration_since(self.last_progress) >= self.io_idle_timeout {
            return Err(timeout_error(
                &self.target,
                self.stage,
                "io idle timeout exceeded",
            ));
        }
        Ok(())
    }

    fn io_error(&self) -> LinkError {
        if self.conn.is_handshaking() {
            LinkError::new(
                ErrorCode::TlsHandshakeFailed,
                Stage::Connect,
                Some(self.target.clone()),
                "TLS handshake or certificate verification failed",
            )
        } else {
            self.transport_error("transport read or write failed")
        }
    }

    fn transport_error(&self, message: &'static str) -> LinkError {
        LinkError::new(
            ErrorCode::TransportFailed,
            self.stage,
            Some(self.target.clone()),
            message,
        )
    }

    fn protocol_error(&self, code: ErrorCode, message: &'static str) -> LinkError {
        LinkError::new(code, self.stage, Some(self.target.clone()), message)
    }

    fn take_exact(
        &mut self,
        mut remaining: u64,
        mut sink: impl FnMut(&[u8]) -> Result<(), LinkError>,
    ) -> Result<(), LinkError> {
        while remaining > 0 {
            if self.position == self.buffer.len() {
                if !self.fill_or_eof()? {
                    return Err(self.transport_error("connection closed before the body completed"));
                }
                continue;
            }
            let available = self.buffer.len() - self.position;
            let take = usize::min(available, remaining as usize);
            sink(&self.buffer[self.position..self.position + take])?;
            self.position += take;
            remaining -= take as u64;
        }
        Ok(())
    }

    fn take_available(
        &mut self,
        mut sink: impl FnMut(&[u8]) -> Result<(), LinkError>,
    ) -> Result<usize, LinkError> {
        let start = self.position;
        let end = self.buffer.len();
        if end > start {
            sink(&self.buffer[start..end])?;
            self.position = end;
        }
        Ok(end - start)
    }

    fn read_line_limited(&mut self, max_len: usize) -> Result<Vec<u8>, LinkError> {
        loop {
            if let Some(relative) = find_bytes(&self.buffer[self.position..], b"\r\n") {
                if relative > max_len {
                    return Err(self.protocol_error(
                        ErrorCode::MalformedResponse,
                        "HTTP framing line exceeds the allowed length",
                    ));
                }
                let start = self.position;
                let end = start + relative;
                let line = self.buffer[start..end].to_vec();
                self.position = end + 2;
                return Ok(line);
            }
            if self.buffer.len() - self.position > max_len {
                return Err(self.protocol_error(
                    ErrorCode::MalformedResponse,
                    "HTTP framing line exceeds the allowed length",
                ));
            }
            if !self.fill_or_eof()? {
                return Err(
                    self.transport_error("connection closed while reading an HTTP framing line")
                );
            }
        }
    }

    fn read_exact_into(&mut self, output: &mut [u8]) -> Result<(), LinkError> {
        let mut offset = 0usize;
        while offset < output.len() {
            if self.position == self.buffer.len() {
                if !self.fill_or_eof()? {
                    return Err(self.transport_error("connection closed before the body completed"));
                }
                continue;
            }
            let available = self.buffer.len() - self.position;
            let take = usize::min(available, output.len() - offset);
            output[offset..offset + take]
                .copy_from_slice(&self.buffer[self.position..self.position + take]);
            self.position += take;
            offset += take;
        }
        Ok(())
    }
}

fn parse_response_head(
    head_bytes: &[u8],
    max_bytes: u64,
    target: &RedactedUrl,
) -> Result<ResponseHead, LinkError> {
    let head_error = |code: ErrorCode, message: &'static str| {
        LinkError::new(code, Stage::ResponseHeaders, Some(target.clone()), message)
    };
    let text = std::str::from_utf8(head_bytes).map_err(|_| {
        head_error(
            ErrorCode::MalformedResponse,
            "response headers are not ASCII/UTF-8",
        )
    })?;
    let mut lines = text.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| head_error(ErrorCode::MalformedResponse, "response has no status line"))?;
    let mut status_parts = status_line.split_whitespace();
    let version = status_parts
        .next()
        .ok_or_else(|| head_error(ErrorCode::MalformedResponse, "response has no HTTP version"))?;
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(head_error(
            ErrorCode::MalformedResponse,
            "unsupported HTTP response version",
        ));
    }
    let status_text = status_parts
        .next()
        .ok_or_else(|| head_error(ErrorCode::MalformedResponse, "response has no status code"))?;
    let status: u16 = status_text.parse().map_err(|_| {
        head_error(
            ErrorCode::MalformedResponse,
            "response status code is malformed",
        )
    })?;
    if !(100..=599).contains(&status) {
        return Err(head_error(
            ErrorCode::MalformedResponse,
            "response status code is out of range",
        ));
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(head_error(
                ErrorCode::MalformedResponse,
                "folded response headers are not accepted",
            ));
        }
        let (name, value) = line.split_once(':').ok_or_else(|| {
            head_error(ErrorCode::MalformedResponse, "response header has no colon")
        })?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
        {
            return Err(head_error(
                ErrorCode::MalformedResponse,
                "response header name is malformed",
            ));
        }
        if headers.len() >= MAX_RESPONSE_HEADER_COUNT {
            return Err(head_error(
                ErrorCode::HeaderLimitExceeded,
                "too many response headers",
            ));
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }

    for (name, value) in &headers {
        if name == "content-encoding" {
            for token in value.split(',') {
                if !token.trim().eq_ignore_ascii_case("identity") {
                    return Err(head_error(
                        ErrorCode::ContentEncodingUnsupported,
                        "compressed or coded response bodies are not accepted",
                    ));
                }
            }
        }
    }

    let transfer_encoding: Vec<&str> = headers
        .iter()
        .filter(|(name, _)| name == "transfer-encoding")
        .flat_map(|(_, value)| value.split(','))
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .collect();
    let content_lengths: Vec<&str> = headers
        .iter()
        .filter(|(name, _)| name == "content-length")
        .map(|(_, value)| value.trim())
        .collect();

    let framing = if !transfer_encoding.is_empty() {
        if transfer_encoding.len() == 1 && transfer_encoding[0].eq_ignore_ascii_case("chunked") {
            Framing::Chunked
        } else {
            return Err(head_error(
                ErrorCode::ContentEncodingUnsupported,
                "unsupported Transfer-Encoding",
            ));
        }
    } else if !content_lengths.is_empty() {
        let mut parsed: Option<u64> = None;
        for value in content_lengths {
            if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(head_error(
                    ErrorCode::MalformedResponse,
                    "Content-Length is malformed",
                ));
            }
            let length: u64 = value.parse().map_err(|_| {
                head_error(
                    ErrorCode::MalformedResponse,
                    "Content-Length is out of range",
                )
            })?;
            match parsed {
                Some(existing) if existing != length => {
                    return Err(head_error(
                        ErrorCode::MalformedResponse,
                        "conflicting Content-Length headers",
                    ));
                }
                _ => parsed = Some(length),
            }
        }
        let length = parsed.unwrap_or(0);
        if length > max_bytes {
            // Fail closed on a declared size over the limit; the limit is
            // still enforced on actual streamed bytes for other framings.
            return Err(head_error(
                ErrorCode::SizeLimitExceeded,
                "declared Content-Length exceeds the byte limit",
            ));
        }
        Framing::Length(length)
    } else {
        Framing::UntilClose
    };

    let declared_content_type = headers
        .iter()
        .find(|(name, _)| name == "content-type")
        .map(|(_, value)| value.clone());
    let location = headers
        .iter()
        .find(|(name, _)| name == "location")
        .map(|(_, value)| value.clone());

    Ok(ResponseHead {
        status,
        framing,
        declared_content_type,
        location,
    })
}

fn read_chunked_body(
    reader: &mut ResponseReader,
    collector: &mut BodyCollector<'_>,
) -> Result<(), LinkError> {
    reader.stage = Stage::ResponseBody;
    loop {
        let line = reader.read_line_limited(MAX_CHUNK_SIZE_LINE)?;
        let line_text = std::str::from_utf8(&line).map_err(|_| {
            LinkError::new(
                ErrorCode::MalformedResponse,
                Stage::ResponseBody,
                Some(collector.target.clone()),
                "chunk size line is not ASCII",
            )
        })?;
        let size_text = line_text.split(';').next().unwrap_or("").trim();
        if size_text.is_empty() || !size_text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(LinkError::new(
                ErrorCode::MalformedResponse,
                Stage::ResponseBody,
                Some(collector.target.clone()),
                "chunk size is malformed",
            ));
        }
        let size = u64::from_str_radix(size_text, 16).map_err(|_| {
            LinkError::new(
                ErrorCode::MalformedResponse,
                Stage::ResponseBody,
                Some(collector.target.clone()),
                "chunk size is out of range",
            )
        })?;
        if size == 0 {
            loop {
                let trailer = reader.read_line_limited(MAX_TRAILER_LINE)?;
                if trailer.is_empty() {
                    return Ok(());
                }
            }
        }
        reader.take_exact(size, |data| collector.insert(data))?;
        let mut terminator = [0u8; 2];
        reader.read_exact_into(&mut terminator)?;
        if &terminator != b"\r\n" {
            return Err(LinkError::new(
                ErrorCode::MalformedResponse,
                Stage::ResponseBody,
                Some(collector.target.clone()),
                "chunk data is not terminated by CRLF",
            ));
        }
    }
}

fn read_until_close(
    reader: &mut ResponseReader,
    collector: &mut BodyCollector<'_>,
) -> Result<(), LinkError> {
    reader.stage = Stage::ResponseBody;
    loop {
        let consumed = reader.take_available(|data| collector.insert(data))?;
        if consumed == 0 && !reader.fill_or_eof()? {
            return Ok(());
        }
    }
}

struct CollectedBody {
    digest: [u8; 32],
    total_bytes: u64,
    prefix: Vec<u8>,
    guard: StagingGuard,
}

struct BodyCollector<'a> {
    max_bytes: u64,
    total_bytes: u64,
    hasher: Sha256,
    prefix: Vec<u8>,
    guard: StagingGuard,
    target: &'a RedactedUrl,
}

impl<'a> BodyCollector<'a> {
    fn new(max_bytes: u64, target: &'a RedactedUrl, guard: StagingGuard) -> Self {
        Self {
            max_bytes,
            total_bytes: 0,
            hasher: Sha256::new(),
            prefix: Vec::with_capacity(SNIFF_PREFIX_LIMIT),
            guard,
            target,
        }
    }

    fn insert(&mut self, data: &[u8]) -> Result<(), LinkError> {
        let next_total = self.total_bytes.saturating_add(data.len() as u64);
        if next_total > self.max_bytes {
            return Err(LinkError::new(
                ErrorCode::SizeLimitExceeded,
                Stage::ResponseBody,
                Some(self.target.clone()),
                format!("streamed body exceeds the {} byte limit", self.max_bytes),
            ));
        }
        self.total_bytes = next_total;
        if self.prefix.len() < SNIFF_PREFIX_LIMIT {
            let take = usize::min(SNIFF_PREFIX_LIMIT - self.prefix.len(), data.len());
            self.prefix.extend_from_slice(&data[..take]);
        }
        self.hasher.update(data);
        self.guard.write(data)
    }

    fn finish(mut self) -> Result<CollectedBody, LinkError> {
        self.guard.close()?;
        Ok(CollectedBody {
            digest: self.hasher.finalize(),
            total_bytes: self.total_bytes,
            prefix: self.prefix,
            guard: self.guard,
        })
    }
}

struct StagingGuard {
    path: PathBuf,
    file: Option<File>,
    committed: bool,
}

impl StagingGuard {
    fn create(store: &AssetStore, target: &RedactedUrl) -> Result<Self, LinkError> {
        let id = NEXT_STAGING_ID.fetch_add(1, Ordering::Relaxed);
        let name = format!("glink-{}-{}.part", std::process::id(), id);
        let (file, path) = store.create_staging_file(&name).map_err(|_| {
            LinkError::new(
                ErrorCode::StagingFailed,
                Stage::Stage,
                Some(target.clone()),
                "could not create a staging file",
            )
        })?;
        Ok(Self {
            path,
            file: Some(file),
            committed: false,
        })
    }

    fn write(&mut self, data: &[u8]) -> Result<(), LinkError> {
        let file = self.file.as_mut().ok_or_else(|| {
            LinkError::new(
                ErrorCode::StagingFailed,
                Stage::Stage,
                None,
                "staging file is already closed",
            )
        })?;
        file.write_all(data).map_err(|_| {
            LinkError::new(
                ErrorCode::StagingFailed,
                Stage::Stage,
                None,
                "could not write to the staging file",
            )
        })
    }

    fn close(&mut self) -> Result<(), LinkError> {
        if let Some(mut file) = self.file.take() {
            file.flush().map_err(|_| staging_finish_error())?;
            file.sync_all().map_err(|_| staging_finish_error())?;
        }
        Ok(())
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn mark_committed(&mut self) {
        self.committed = true;
    }
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        if !self.committed {
            if let Some(file) = self.file.take() {
                drop(file);
            }
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn staging_finish_error() -> LinkError {
    LinkError::new(
        ErrorCode::StagingFailed,
        Stage::Stage,
        None,
        "could not flush the staging file",
    )
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

impl std::fmt::Debug for LinkImporter<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LinkImporter")
            .field("policy", &self.policy)
            .field("limits", &self.limits)
            .field("has_tls_roots", &self.tls_config.is_some())
            .finish()
    }
}
