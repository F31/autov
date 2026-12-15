//! Strict http(s) URL parsing, origin identity and redacted display.
//!
//! The parser intentionally rejects rather than normalizes ambiguous input:
//! userinfo, backslashes, non-ASCII bytes, single-label hosts and numeric TLDs
//! are all invalid. Query strings are retained only for the request target and
//! the secret fingerprint; they never appear in `RedactedUrl`.

use crate::error::ErrorCode;
use crate::sha256;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scheme {
    Http,
    Https,
}

impl Scheme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            Self::Http => 80,
            Self::Https => 443,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Host {
    Domain(String),
    Ipv4(Ipv4Addr),
    Ipv6(Ipv6Addr),
}

impl Host {
    /// Host text used in the HTTP `Host` header and origin formatting.
    pub fn authority_text(&self) -> String {
        match self {
            Self::Domain(domain) => domain.clone(),
            Self::Ipv4(address) => address.to_string(),
            Self::Ipv6(address) => format!("[{address}]"),
        }
    }

    /// Host text passed to the resolver and TLS server-name validation.
    pub fn resolver_name(&self) -> String {
        match self {
            Self::Domain(domain) => domain.clone(),
            Self::Ipv4(address) => address.to_string(),
            Self::Ipv6(address) => address.to_string(),
        }
    }

    pub fn ip_literal(&self) -> Option<IpAddr> {
        match self {
            Self::Domain(_) => None,
            Self::Ipv4(address) => Some(IpAddr::V4(*address)),
            Self::Ipv6(address) => Some(IpAddr::V6(*address)),
        }
    }

    pub fn domain(&self) -> Option<&str> {
        match self {
            Self::Domain(domain) => Some(domain),
            _ => None,
        }
    }
}

/// Canonical origin identity: lower-case scheme and host plus effective port.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Origin {
    scheme: Scheme,
    host: Host,
    port: u16,
}

impl Origin {
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    pub fn host(&self) -> &Host {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.port == self.scheme.default_port() {
            write!(
                formatter,
                "{}://{}",
                self.scheme.as_str(),
                self.host.authority_text()
            )
        } else {
            write!(
                formatter,
                "{}://{}:{}",
                self.scheme.as_str(),
                self.host.authority_text(),
                self.port
            )
        }
    }
}

/// URL that is safe for logs and error messages. It never stores the query.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct RedactedUrl {
    scheme: Scheme,
    authority: String,
    path: String,
    has_query: bool,
}

impl RedactedUrl {
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn has_query(&self) -> bool {
        self.has_query
    }
}

impl fmt::Display for RedactedUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}://{}{}",
            self.scheme.as_str(),
            self.authority,
            self.path
        )?;
        if self.has_query {
            write!(formatter, "?<redacted>")?;
        }
        Ok(())
    }
}

impl fmt::Debug for RedactedUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlError {
    Empty,
    TooLong,
    InvalidCharacter,
    NonAscii,
    Backslash,
    MissingScheme,
    UnsupportedScheme,
    UserInfo,
    MissingHost,
    InvalidHost,
    InvalidPort,
    InvalidPath,
}

impl UrlError {
    pub fn code(self) -> ErrorCode {
        match self {
            Self::Empty | Self::InvalidCharacter | Self::MissingScheme | Self::InvalidPath => {
                ErrorCode::InvalidUrl
            }
            Self::TooLong => ErrorCode::UrlTooLong,
            Self::NonAscii => ErrorCode::NonAsciiUrl,
            Self::Backslash => ErrorCode::BackslashInUrl,
            Self::UnsupportedScheme => ErrorCode::UnsupportedScheme,
            Self::UserInfo => ErrorCode::UserInfoNotAllowed,
            Self::MissingHost | Self::InvalidHost => ErrorCode::InvalidHost,
            Self::InvalidPort => ErrorCode::InvalidPort,
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Empty => "URL is empty",
            Self::TooLong => "URL exceeds the configured byte limit",
            Self::InvalidCharacter => {
                "URL contains a control character, space or delimiter that is not allowed"
            }
            Self::NonAscii => {
                "URL contains non-ASCII bytes; IDN host names are not accepted by this fixture"
            }
            Self::Backslash => "URL contains a backslash",
            Self::MissingScheme => "URL has no scheme",
            Self::UnsupportedScheme => "only http and https URLs are accepted",
            Self::UserInfo => "URL userinfo is not allowed",
            Self::MissingHost => "URL has no host",
            Self::InvalidHost => "URL host is not a valid DNS name or IP literal",
            Self::InvalidPort => "URL port is missing, malformed or out of range",
            Self::InvalidPath => "URL path is malformed",
        }
    }
}

/// A parsed direct link. The query string is kept here because it is part of
/// the request target and the secret fingerprint; it is never exposed via
/// `Debug` or `Display`.
#[derive(Clone)]
pub struct LinkUrl {
    scheme: Scheme,
    host: Host,
    port: u16,
    path: String,
    query: Option<String>,
}

impl LinkUrl {
    pub fn parse(input: &str, max_bytes: usize) -> Result<Self, UrlError> {
        validate_url_characters(input)?;
        if input.is_empty() {
            return Err(UrlError::Empty);
        }
        if input.len() > max_bytes {
            return Err(UrlError::TooLong);
        }
        let scheme_end = input.find("://").ok_or(UrlError::MissingScheme)?;
        let scheme = match input[..scheme_end].to_ascii_lowercase().as_str() {
            "http" => Scheme::Http,
            "https" => Scheme::Https,
            _ => return Err(UrlError::UnsupportedScheme),
        };
        let rest = &input[scheme_end + 3..];
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        let remainder = &rest[authority_end..];
        if authority.is_empty() {
            return Err(UrlError::MissingHost);
        }
        if authority.contains('@') {
            return Err(UrlError::UserInfo);
        }
        let (host, port) = parse_authority(authority, scheme)?;
        let without_fragment = remainder.split('#').next().unwrap_or("");
        let (path_part, query) = match without_fragment.find('?') {
            Some(index) => (
                &without_fragment[..index],
                Some(without_fragment[index + 1..].to_string()),
            ),
            None => (without_fragment, None),
        };
        let path = if path_part.is_empty() {
            "/".to_string()
        } else {
            if !path_part.starts_with('/') {
                return Err(UrlError::InvalidPath);
            }
            path_part.to_string()
        };
        Ok(Self {
            scheme,
            host,
            port,
            path,
            query,
        })
    }

    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    pub fn host(&self) -> &Host {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn origin(&self) -> Origin {
        Origin {
            scheme: self.scheme,
            host: self.host.clone(),
            port: self.port,
        }
    }

    /// Host header value with the port omitted when it is the scheme default.
    pub fn authority_header(&self) -> String {
        let host = self.host.authority_text();
        if self.port == self.scheme.default_port() {
            host
        } else {
            format!("{host}:{}", self.port)
        }
    }

    /// Request target: path plus the query string when present.
    pub fn request_target(&self) -> String {
        match &self.query {
            Some(query) => format!("{}?{}", self.path, query),
            None => self.path.clone(),
        }
    }

    /// Display-safe form with the query removed.
    pub fn redacted(&self) -> RedactedUrl {
        RedactedUrl {
            scheme: self.scheme,
            authority: self.authority_header(),
            path: self.path.clone(),
            has_query: self.query.is_some(),
        }
    }

    /// Full canonical URL including the query. Used only to compute the secret
    /// fingerprint; never format this into logs or errors.
    fn canonical_with_query(&self) -> String {
        match &self.query {
            Some(query) => {
                format!(
                    "{}://{}{}?{}",
                    self.scheme.as_str(),
                    self.authority_header(),
                    self.path,
                    query
                )
            }
            None => format!(
                "{}://{}{}",
                self.scheme.as_str(),
                self.authority_header(),
                self.path
            ),
        }
    }

    /// Stable fingerprint for a controlled secret reference in authorization
    /// and plan contracts. It does not reveal the query string.
    pub fn secret_fingerprint(&self) -> String {
        sha256::hex(&sha256::digest(self.canonical_with_query().as_bytes()))
    }

    /// Resolve an HTTP `Location` value against this URL. The redirect target
    /// is parsed with the same strict limits; relative targets inherit scheme,
    /// host and port but never implicitly inherit the current query string.
    pub fn resolve_redirect(&self, location: &str, max_bytes: usize) -> Result<Self, UrlError> {
        validate_url_characters(location)?;
        if location.len() > max_bytes {
            return Err(UrlError::TooLong);
        }
        if let Some(colon) = location.find(':') {
            let prefix = &location[..colon];
            let looks_like_scheme = !prefix.is_empty()
                && prefix.as_bytes()[0].is_ascii_alphabetic()
                && prefix
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
                && !prefix.contains('/')
                && !prefix.contains('?')
                && !prefix.contains('#');
            if looks_like_scheme {
                if prefix.eq_ignore_ascii_case("http") || prefix.eq_ignore_ascii_case("https") {
                    return Self::parse(location, max_bytes);
                }
                return Err(UrlError::UnsupportedScheme);
            }
        }
        if let Some(rest) = location.strip_prefix("//") {
            return Self::parse(&format!("{}://{}", self.scheme.as_str(), rest), max_bytes);
        }

        let without_fragment = location.split('#').next().unwrap_or("");
        if without_fragment.is_empty() {
            return Ok(Self {
                scheme: self.scheme,
                host: self.host.clone(),
                port: self.port,
                path: self.path.clone(),
                query: self.query.clone(),
            });
        }

        let (new_path, new_query) = if let Some(query) = without_fragment.strip_prefix('?') {
            (self.path.clone(), Some(query.to_string()))
        } else {
            let (location_path, location_query) = match without_fragment.find('?') {
                Some(index) => (
                    &without_fragment[..index],
                    Some(without_fragment[index + 1..].to_string()),
                ),
                None => (without_fragment, None),
            };
            let path = if location_path.is_empty() {
                self.path.clone()
            } else if location_path.starts_with('/') {
                remove_dot_segments(location_path)
            } else {
                let base = match self.path.rfind('/') {
                    Some(index) => &self.path[..=index],
                    None => "/",
                };
                remove_dot_segments(&format!("{base}{location_path}"))
            };
            (path, location_query)
        };

        let candidate_len = self.scheme.as_str().len()
            + 3
            + self.authority_header().len()
            + new_path.len()
            + new_query.as_ref().map(|query| query.len() + 1).unwrap_or(0);
        if candidate_len > max_bytes {
            return Err(UrlError::TooLong);
        }
        Ok(Self {
            scheme: self.scheme,
            host: self.host.clone(),
            port: self.port,
            path: new_path,
            query: new_query,
        })
    }
}

impl fmt::Debug for LinkUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.redacted())
    }
}

impl fmt::Display for LinkUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.redacted())
    }
}

fn validate_url_characters(input: &str) -> Result<(), UrlError> {
    for byte in input.bytes() {
        if byte == b'\\' {
            return Err(UrlError::Backslash);
        }
        if byte > 0x7e {
            return Err(UrlError::NonAscii);
        }
        if !(0x21..=0x7e).contains(&byte) {
            return Err(UrlError::InvalidCharacter);
        }
    }
    Ok(())
}

fn parse_authority(authority: &str, scheme: Scheme) -> Result<(Host, u16), UrlError> {
    if let Some(rest) = authority.strip_prefix('[') {
        let close = rest.find(']').ok_or(UrlError::InvalidHost)?;
        let ipv6_text = &rest[..close];
        let address: Ipv6Addr = ipv6_text.parse().map_err(|_| UrlError::InvalidHost)?;
        let after = &rest[close + 1..];
        let port = if after.is_empty() {
            scheme.default_port()
        } else {
            let port_text = after.strip_prefix(':').ok_or(UrlError::InvalidHost)?;
            parse_port(port_text)?
        };
        return Ok((Host::Ipv6(address), port));
    }

    if authority.bytes().filter(|byte| *byte == b':').count() > 1 {
        return Err(UrlError::InvalidHost);
    }
    let (host_text, port) = if let Some(index) = authority.rfind(':') {
        let port_text = &authority[index + 1..];
        if port_text.is_empty() {
            return Err(UrlError::InvalidPort);
        }
        (&authority[..index], parse_port(port_text)?)
    } else {
        (authority, scheme.default_port())
    };
    Ok((parse_host(host_text)?, port))
}

fn parse_port(port_text: &str) -> Result<u16, UrlError> {
    if port_text.is_empty() || !port_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(UrlError::InvalidPort);
    }
    if port_text.len() > 1 && port_text.starts_with('0') {
        return Err(UrlError::InvalidPort);
    }
    let port: u16 = port_text.parse().map_err(|_| UrlError::InvalidPort)?;
    if port == 0 {
        return Err(UrlError::InvalidPort);
    }
    Ok(port)
}

fn parse_host(host_text: &str) -> Result<Host, UrlError> {
    if let Ok(address) = host_text.parse::<Ipv4Addr>() {
        return Ok(Host::Ipv4(address));
    }
    if host_text.is_empty() || host_text.len() > 253 {
        return Err(UrlError::InvalidHost);
    }
    if host_text.starts_with('.') || host_text.ends_with('.') || host_text.contains("..") {
        return Err(UrlError::InvalidHost);
    }
    if !host_text.contains('.') {
        // Single-label names (localhost, metadata, intranet) are never valid
        // public direct-link destinations.
        return Err(UrlError::InvalidHost);
    }
    let labels: Vec<&str> = host_text.split('.').collect();
    for label in &labels {
        if label.is_empty() || label.len() > 63 {
            return Err(UrlError::InvalidHost);
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(UrlError::InvalidHost);
        }
        if !label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(UrlError::InvalidHost);
        }
    }
    if let Some(last) = labels.last() {
        if last.bytes().all(|byte| byte.is_ascii_digit()) {
            // Reject non-canonical IPv4 shorthand such as "127.1" or "2130706433".
            return Err(UrlError::InvalidHost);
        }
    }
    Ok(Host::Domain(host_text.to_ascii_lowercase()))
}

fn remove_dot_segments(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    let mut result = String::new();
    if absolute {
        result.push('/');
    }
    result.push_str(&segments.join("/"));
    if path.ends_with('/') && !result.ends_with('/') {
        result.push('/');
    }
    if result.is_empty() {
        result.push('/');
    }
    result
}
