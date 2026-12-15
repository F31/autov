//! Shared test harness: loopback HTTP/HTTPS servers, injected resolver,
//! fixture loading, temporary directories and an event recorder.

#![allow(dead_code)]

use autov_glink_security::fetch::{FetchEvent, FetchObserver, ImportRequest};
use autov_glink_security::policy::{HostResolver, ResolveFailure};
use autov_glink_security::store::{AssetStore, DownloadPurpose, ImportAuthorization};
use autov_glink_security::url::{LinkUrl, Origin};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

pub fn fixture(relative: &str) -> Vec<u8> {
    fs::read(fixture_dir().join(relative)).expect("fixture file must exist")
}

pub fn tls_ca_der() -> Vec<u8> {
    fixture("tls/ca.der")
}

pub fn tls_server_der() -> Vec<u8> {
    fixture("tls/server.der")
}

pub fn tls_server_key_der() -> Vec<u8> {
    fixture("tls/server.key.der")
}

pub fn origin_of(url: &str) -> Origin {
    LinkUrl::parse(url, 4096)
        .expect("fixture URL must parse")
        .origin()
}

pub fn default_authorization() -> ImportAuthorization {
    ImportAuthorization {
        purpose: DownloadPurpose::ImportForEditing,
        declarant: "glink-fixture".to_string(),
        acquired_at: "2026-12-15T00:00:00Z".to_string(),
        confirmed_access_right: true,
        confirmed_use_right: true,
    }
}

pub fn request(url: &str, authorized_origins: Vec<Origin>) -> ImportRequest {
    ImportRequest {
        url: url.to_string(),
        authorization: default_authorization(),
        authorized_origins,
    }
}

/// Failure invariant for every negative case: no ready asset and no staged
/// partial file may remain.
pub fn assert_store_clean(store: &AssetStore) {
    assert!(
        store.ready_assets().is_empty(),
        "no ready asset may be registered on failure"
    );
    let staging = store
        .staging_entries()
        .expect("staging directory must be readable");
    assert!(
        staging.is_empty(),
        "staging directory must be empty after failure: {staging:?}"
    );
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Temporary directory cleaned up when the test finishes.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new() -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("autov-glink-test-{}-{}", std::process::id(), id));
        fs::create_dir_all(&path).expect("temporary directory must be creatable");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Default)]
pub struct RecordingObserver {
    events: Mutex<Vec<FetchEvent>>,
}

impl RecordingObserver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn events(&self) -> Vec<FetchEvent> {
        self.events.lock().expect("observer lock").clone()
    }

    pub fn log_lines(&self) -> Vec<String> {
        self.events().iter().map(FetchEvent::log_line).collect()
    }

    pub fn all_logs(&self) -> String {
        self.log_lines().join("\n")
    }

    pub fn kinds(&self) -> Vec<&'static str> {
        self.events()
            .iter()
            .map(|event| event.kind.as_str())
            .collect()
    }
}

impl FetchObserver for RecordingObserver {
    fn on_event(&self, event: &FetchEvent) {
        self.events
            .lock()
            .expect("observer lock")
            .push(event.clone());
    }
}

/// Injected resolver. A single response repeats; a sequence returns one entry
/// per call and keeps the last entry once only one remains.
#[derive(Default)]
pub struct FakeResolver {
    responses: Mutex<HashMap<String, VecDeque<Vec<IpAddr>>>>,
    calls: Mutex<Vec<(String, u16)>>,
}

impl FakeResolver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn map(&self, host: &str, ips: &[&str]) {
        self.set(host, vec![ips.to_vec()]);
    }

    pub fn sequence(&self, host: &str, responses: Vec<Vec<&str>>) {
        self.set(host, responses);
    }

    fn set(&self, host: &str, responses: Vec<Vec<&str>>) {
        let parsed: VecDeque<Vec<IpAddr>> = responses
            .into_iter()
            .map(|response| {
                response
                    .into_iter()
                    .map(|ip| ip.parse::<IpAddr>().expect("test IP address must parse"))
                    .collect()
            })
            .collect();
        self.responses
            .lock()
            .expect("resolver lock")
            .insert(host.to_ascii_lowercase(), parsed);
    }

    pub fn calls(&self) -> Vec<(String, u16)> {
        self.calls.lock().expect("resolver lock").clone()
    }

    pub fn call_count(&self, host: &str) -> usize {
        self.calls()
            .iter()
            .filter(|(called, _)| called == host)
            .count()
    }
}

impl HostResolver for FakeResolver {
    fn resolve(&self, host: &str, port: u16) -> Result<Vec<IpAddr>, ResolveFailure> {
        self.calls
            .lock()
            .expect("resolver lock")
            .push((host.to_string(), port));
        let mut responses = self.responses.lock().expect("resolver lock");
        let Some(queue) = responses.get_mut(host) else {
            return Err(ResolveFailure::NoRecords);
        };
        if queue.is_empty() {
            return Err(ResolveFailure::NoRecords);
        }
        let next = if queue.len() > 1 {
            queue.pop_front().unwrap_or_default()
        } else {
            queue.front().cloned().unwrap_or_default()
        };
        if next.is_empty() {
            Err(ResolveFailure::NoRecords)
        } else {
            Ok(next)
        }
    }
}

#[derive(Clone)]
pub enum BodySpec {
    Bytes(Vec<u8>),
    Chunked {
        chunks: Vec<Vec<u8>>,
        delay: Duration,
    },
    CloseDelimited {
        body: Vec<u8>,
        delay: Duration,
    },
    Drip {
        chunk: Vec<u8>,
        count: usize,
        interval: Duration,
    },
    Stall {
        sleep: Duration,
    },
}

#[derive(Clone)]
pub struct Route {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: BodySpec,
}

impl Route {
    pub fn bytes(content_type: &str, body: Vec<u8>) -> Self {
        Self::status_bytes(200, content_type, body)
    }

    pub fn status_bytes(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".to_string(), content_type.to_string())],
            body: BodySpec::Bytes(body),
        }
    }

    pub fn redirect(status: u16, location: &str) -> Self {
        Self {
            status,
            headers: vec![("Location".to_string(), location.to_string())],
            body: BodySpec::Bytes(Vec::new()),
        }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers
            .retain(|(existing, _)| !existing.eq_ignore_ascii_case(name));
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn chunked(content_type: &str, chunks: Vec<Vec<u8>>) -> Self {
        Self {
            status: 200,
            headers: vec![("Content-Type".to_string(), content_type.to_string())],
            body: BodySpec::Chunked {
                chunks,
                delay: Duration::from_millis(0),
            },
        }
    }

    pub fn chunked_slow(content_type: &str, chunks: Vec<Vec<u8>>, delay: Duration) -> Self {
        Self {
            status: 200,
            headers: vec![("Content-Type".to_string(), content_type.to_string())],
            body: BodySpec::Chunked { chunks, delay },
        }
    }

    pub fn close_delimited(content_type: &str, body: Vec<u8>) -> Self {
        Self {
            status: 200,
            headers: vec![("Content-Type".to_string(), content_type.to_string())],
            body: BodySpec::CloseDelimited {
                body,
                delay: Duration::from_millis(0),
            },
        }
    }

    pub fn drip(content_type: &str, chunk: Vec<u8>, count: usize, interval: Duration) -> Self {
        Self {
            status: 200,
            headers: vec![("Content-Type".to_string(), content_type.to_string())],
            body: BodySpec::Drip {
                chunk,
                count,
                interval,
            },
        }
    }

    pub fn stall(content_type: &str, declared_length: usize, sleep: Duration) -> Self {
        Self {
            status: 200,
            headers: vec![
                ("Content-Type".to_string(), content_type.to_string()),
                ("Content-Length".to_string(), declared_length.to_string()),
            ],
            body: BodySpec::Stall { sleep },
        }
    }
}

#[derive(Debug, Clone)]
pub struct CapturedRequest {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
}

impl CapturedRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _)| header.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn has_header(&self, name: &str) -> bool {
        self.header(name).is_some()
    }
}

struct ServerState {
    routes: HashMap<String, Route>,
    requests: Mutex<Vec<CapturedRequest>>,
    shutdown: Arc<AtomicBool>,
}

pub struct TestServer {
    addr: SocketAddr,
    state: Arc<ServerState>,
    shutdown: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
}

impl TestServer {
    pub fn start(routes: Vec<(&str, Route)>) -> Self {
        Self::start_inner(routes, None)
    }

    pub fn start_tls(routes: Vec<(&str, Route)>, cert_der: &[u8], key_der: &[u8]) -> Self {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("safe protocol versions")
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(cert_der.to_vec())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der.to_vec())),
            )
            .expect("test TLS server config");
        Self::start_inner(routes, Some(Arc::new(config)))
    }

    fn start_inner(routes: Vec<(&str, Route)>, tls: Option<Arc<ServerConfig>>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback listener");
        let addr = listener.local_addr().expect("listener local address");
        listener
            .set_nonblocking(true)
            .expect("nonblocking listener");
        let routes: HashMap<String, Route> = routes
            .into_iter()
            .map(|(path, route)| (path.to_string(), route))
            .collect();
        let shutdown = Arc::new(AtomicBool::new(false));
        let state = Arc::new(ServerState {
            routes,
            requests: Mutex::new(Vec::new()),
            shutdown: Arc::clone(&shutdown),
        });
        let accept_state = Arc::clone(&state);
        let accept_thread = thread::spawn(move || loop {
            if accept_state.shutdown.load(Ordering::SeqCst) {
                break;
            }
            match listener.accept() {
                Ok((stream, _peer)) => {
                    let state = Arc::clone(&accept_state);
                    let tls = tls.clone();
                    thread::spawn(move || {
                        let _ = handle_connection(stream, state, tls);
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        });
        Self {
            addr,
            state,
            shutdown,
            accept_thread: Some(accept_thread),
        }
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn http_url(&self, host: &str, path: &str) -> String {
        format!("http://{}:{}{}", host, self.port(), path)
    }

    pub fn https_url(&self, host: &str, path: &str) -> String {
        format!("https://{}:{}{}", host, self.port(), path)
    }

    pub fn captured(&self) -> Vec<CapturedRequest> {
        self.state
            .requests
            .lock()
            .expect("request log lock")
            .clone()
    }

    pub fn request_count(&self) -> usize {
        self.state.requests.lock().expect("request log lock").len()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
    }
}

fn handle_connection(
    stream: TcpStream,
    state: Arc<ServerState>,
    tls: Option<Arc<ServerConfig>>,
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(100)))?;
    stream.set_write_timeout(Some(Duration::from_millis(500)))?;
    match tls {
        Some(config) => {
            let connection = ServerConnection::new(config).map_err(io::Error::other)?;
            let mut tls_stream = StreamOwned::new(connection, stream);
            serve(&mut tls_stream, &state)
        }
        None => {
            let mut plain_stream = stream;
            serve(&mut plain_stream, &state)
        }
    }
}

fn serve<S: Read + Write>(stream: &mut S, state: &ServerState) -> io::Result<()> {
    let Some(request) = read_request(stream, &state.shutdown)? else {
        return Ok(());
    };
    let path_only = request.target.split('?').next().unwrap_or("").to_string();
    state
        .requests
        .lock()
        .expect("request log lock")
        .push(request);
    let route = state
        .routes
        .get(&path_only)
        .cloned()
        .unwrap_or_else(|| Route::status_bytes(404, "text/plain", b"not found".to_vec()));
    write_response(stream, &route, &state.shutdown)
}

fn read_request<S: Read + Write>(
    stream: &mut S,
    shutdown: &AtomicBool,
) -> io::Result<Option<CapturedRequest>> {
    let started = Instant::now();
    let mut buffer: Vec<u8> = Vec::new();
    let mut temporary = [0u8; 1024];
    loop {
        if shutdown.load(Ordering::SeqCst) {
            return Ok(None);
        }
        if let Some(position) = find_bytes(&buffer, b"\r\n\r\n") {
            let head = &buffer[..position];
            let text = String::from_utf8_lossy(head).into_owned();
            let mut lines = text.split("\r\n");
            let Some(request_line) = lines.next() else {
                return Ok(None);
            };
            let mut parts = request_line.split_whitespace();
            let method = parts.next().unwrap_or("").to_string();
            let target = parts.next().unwrap_or("").to_string();
            let mut headers = Vec::new();
            for line in lines {
                if let Some((name, value)) = line.split_once(':') {
                    headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
                }
            }
            return Ok(Some(CapturedRequest {
                method,
                target,
                headers,
            }));
        }
        match stream.read(&mut temporary) {
            Ok(0) => return Ok(None),
            Ok(count) => {
                buffer.extend_from_slice(&temporary[..count]);
                if buffer.len() > 64 * 1024 {
                    return Ok(None);
                }
            }
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                if started.elapsed() > Duration::from_secs(10) {
                    return Ok(None);
                }
            }
            Err(_) => return Ok(None),
        }
    }
}

fn write_response<S: Write>(
    stream: &mut S,
    route: &Route,
    shutdown: &AtomicBool,
) -> io::Result<()> {
    let mut head = String::new();
    head.push_str(&format!(
        "HTTP/1.1 {} {}\r\n",
        route.status,
        reason(route.status)
    ));
    let has_header = |name: &str| {
        route
            .headers
            .iter()
            .any(|(existing, _)| existing.eq_ignore_ascii_case(name))
    };
    if !has_header("Connection") {
        head.push_str("Connection: close\r\n");
    }
    match &route.body {
        BodySpec::Bytes(body) => {
            if !has_header("Content-Length") && !has_header("Transfer-Encoding") {
                head.push_str(&format!("Content-Length: {}\r\n", body.len()));
            }
        }
        BodySpec::Chunked { .. } => {
            if !has_header("Transfer-Encoding") {
                head.push_str("Transfer-Encoding: chunked\r\n");
            }
        }
        BodySpec::CloseDelimited { .. } => {}
        BodySpec::Drip { chunk, count, .. } => {
            if !has_header("Content-Length") {
                head.push_str(&format!("Content-Length: {}\r\n", chunk.len() * count));
            }
        }
        BodySpec::Stall { .. } => {
            if !has_header("Content-Length") {
                head.push_str("Content-Length: 1000\r\n");
            }
        }
    }
    for (name, value) in &route.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.flush()?;

    match &route.body {
        BodySpec::Bytes(body) => {
            stream.write_all(body)?;
            stream.flush()?;
        }
        BodySpec::Chunked { chunks, delay } => {
            for chunk in chunks {
                if shutdown.load(Ordering::SeqCst) {
                    return Ok(());
                }
                stream.write_all(format!("{:x}\r\n", chunk.len()).as_bytes())?;
                stream.write_all(chunk)?;
                stream.write_all(b"\r\n")?;
                stream.flush()?;
                sleep_interruptible(*delay, shutdown);
            }
            stream.write_all(b"0\r\n\r\n")?;
            stream.flush()?;
        }
        BodySpec::CloseDelimited { body, delay } => {
            stream.write_all(body)?;
            stream.flush()?;
            sleep_interruptible(*delay, shutdown);
        }
        BodySpec::Drip {
            chunk,
            count,
            interval,
        } => {
            for _ in 0..*count {
                if shutdown.load(Ordering::SeqCst) {
                    break;
                }
                if stream.write_all(chunk).is_err() {
                    break;
                }
                if stream.flush().is_err() {
                    break;
                }
                sleep_interruptible(*interval, shutdown);
            }
        }
        BodySpec::Stall { sleep } => {
            sleep_interruptible(*sleep, shutdown);
        }
    }
    Ok(())
}

fn sleep_interruptible(duration: Duration, shutdown: &AtomicBool) {
    let started = Instant::now();
    while started.elapsed() < duration {
        if shutdown.load(Ordering::SeqCst) {
            return;
        }
        let remaining = duration.saturating_sub(started.elapsed());
        thread::sleep(remaining.min(Duration::from_millis(10)));
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        403 => "Forbidden",
        404 => "Not Found",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
