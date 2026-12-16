//! Structured errors for GLink-derived direct-link source fetching.
//!
//! Errors never carry the raw request URL or redirect `Location`; callers get a
//! redacted target plus a code, stage, retryability and suggested action.

use crate::source_fetch::url::RedactedUrl;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    InvalidUrl,
    UrlTooLong,
    NonAsciiUrl,
    BackslashInUrl,
    UserInfoNotAllowed,
    UnsupportedScheme,
    InvalidHost,
    InvalidPort,
    AuthorizationNotConfirmed,
    DestinationNotAuthorized,
    ResolveFailed,
    NoResolvedAddresses,
    AddressNotAllowed,
    TlsTrustNotConfigured,
    TlsHostnameInvalid,
    TlsHandshakeFailed,
    RedirectLimitExceeded,
    UnauthorizedRedirectOrigin,
    RedirectWithoutLocation,
    HttpStatus,
    HeaderLimitExceeded,
    MalformedResponse,
    UnsupportedContentType,
    UnsupportedSource,
    ContentTypeMismatch,
    ContentEncodingUnsupported,
    SizeLimitExceeded,
    Timeout,
    Cancelled,
    ConnectFailed,
    TransportFailed,
    StagingFailed,
    CommitFailed,
    Internal,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidUrl => "invalid_url",
            Self::UrlTooLong => "url_too_long",
            Self::NonAsciiUrl => "non_ascii_url",
            Self::BackslashInUrl => "backslash_in_url",
            Self::UserInfoNotAllowed => "userinfo_not_allowed",
            Self::UnsupportedScheme => "unsupported_scheme",
            Self::InvalidHost => "invalid_host",
            Self::InvalidPort => "invalid_port",
            Self::AuthorizationNotConfirmed => "authorization_not_confirmed",
            Self::DestinationNotAuthorized => "destination_not_authorized",
            Self::ResolveFailed => "resolve_failed",
            Self::NoResolvedAddresses => "no_resolved_addresses",
            Self::AddressNotAllowed => "address_not_allowed",
            Self::TlsTrustNotConfigured => "tls_trust_not_configured",
            Self::TlsHostnameInvalid => "tls_hostname_invalid",
            Self::TlsHandshakeFailed => "tls_handshake_failed",
            Self::RedirectLimitExceeded => "redirect_limit_exceeded",
            Self::UnauthorizedRedirectOrigin => "unauthorized_redirect_origin",
            Self::RedirectWithoutLocation => "redirect_without_location",
            Self::HttpStatus => "http_status",
            Self::HeaderLimitExceeded => "header_limit_exceeded",
            Self::MalformedResponse => "malformed_response",
            Self::UnsupportedContentType => "unsupported_content_type",
            Self::UnsupportedSource => "unsupported_source",
            Self::ContentTypeMismatch => "content_type_mismatch",
            Self::ContentEncodingUnsupported => "content_encoding_unsupported",
            Self::SizeLimitExceeded => "size_limit_exceeded",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::ConnectFailed => "connect_failed",
            Self::TransportFailed => "transport_failed",
            Self::StagingFailed => "staging_failed",
            Self::CommitFailed => "commit_failed",
            Self::Internal => "internal_error",
        }
    }

    pub fn default_retryable(self) -> bool {
        matches!(
            self,
            Self::ResolveFailed
                | Self::ConnectFailed
                | Self::TransportFailed
                | Self::Timeout
                | Self::HttpStatus
        )
    }

    pub fn suggestion(self) -> &'static str {
        match self {
            Self::InvalidUrl
            | Self::UrlTooLong
            | Self::NonAsciiUrl
            | Self::BackslashInUrl
            | Self::InvalidHost
            | Self::InvalidPort => "Provide a plain ASCII http(s) URL that directly points at a file.",
            Self::UserInfoNotAllowed => "Remove credentials from the URL; signed URLs must not embed userinfo.",
            Self::UnsupportedScheme => "Use an http:// or https:// direct file link.",
            Self::AuthorizationNotConfirmed => {
                "Confirm the access/use rights and download purpose before fetching."
            }
            Self::DestinationNotAuthorized => {
                "Grant network authorization for this destination or use a previously approved origin."
            }
            Self::ResolveFailed | Self::NoResolvedAddresses => {
                "Check the host name; a link with no resolvable public address cannot be fetched."
            }
            Self::AddressNotAllowed => {
                "Use a public destination; loopback, private, link-local, metadata and reserved addresses are blocked."
            }
            Self::TlsTrustNotConfigured => {
                "Configure an explicit trust store before requesting https links."
            }
            Self::TlsHostnameInvalid | Self::TlsHandshakeFailed => {
                "The TLS peer could not be verified for the requested host name; do not retry with weaker checks."
            }
            Self::RedirectLimitExceeded => "Reduce the redirect chain or use the final direct file URL.",
            Self::UnauthorizedRedirectOrigin => {
                "Approve the redirect destination explicitly; credentials are not forwarded across origins."
            }
            Self::RedirectWithoutLocation => "The server sent a redirect without Location; treat the link as unsupported.",
            Self::HttpStatus => "Check whether the URL still points at the file and retry only transient failures.",
            Self::HeaderLimitExceeded | Self::MalformedResponse => {
                "The server response is not a bounded, well-formed HTTP response."
            }
            Self::UnsupportedContentType | Self::UnsupportedSource | Self::ContentTypeMismatch => {
                "Use a direct link to one of the allowed media types; HTML pages, HLS playlists and archives are not accepted."
            }
            Self::ContentEncodingUnsupported => {
                "The server sent a compressed response; compressed bodies are rejected in this slice."
            }
            Self::SizeLimitExceeded => "Use a smaller file; the byte limit is enforced on streamed bytes.",
            Self::Timeout => "The server did not deliver in time; retrying is allowed only within the same authorization.",
            Self::Cancelled => "The download was cancelled; start a new import if it is still wanted.",
            Self::ConnectFailed | Self::TransportFailed => {
                "The destination could not be reached or the connection failed mid-transfer."
            }
            Self::StagingFailed | Self::CommitFailed | Self::Internal => {
                "The local staging or commit step failed; no ready asset was registered."
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Validate,
    Resolve,
    Connect,
    Request,
    ResponseHeaders,
    ResponseBody,
    ContentValidation,
    Staging,
    Commit,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Validate => "validate",
            Self::Resolve => "resolve",
            Self::Connect => "connect",
            Self::Request => "request",
            Self::ResponseHeaders => "response_headers",
            Self::ResponseBody => "response_body",
            Self::ContentValidation => "content_validation",
            Self::Staging => "stage",
            Self::Commit => "commit",
        }
    }
}

/// A failure that carries no raw URL, query string, header value or
/// response body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkError {
    code: ErrorCode,
    stage: Stage,
    target: Option<RedactedUrl>,
    retryable: bool,
    message: String,
}

impl LinkError {
    pub fn new(
        code: ErrorCode,
        stage: Stage,
        target: Option<RedactedUrl>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            stage,
            target,
            retryable: code.default_retryable(),
            message: message.into(),
        }
    }

    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    pub fn with_target(mut self, target: RedactedUrl) -> Self {
        if self.target.is_none() {
            self.target = Some(target);
        }
        self
    }

    pub fn code(&self) -> ErrorCode {
        self.code
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    pub fn target(&self) -> Option<&RedactedUrl> {
        self.target.as_ref()
    }

    pub fn retryable(&self) -> bool {
        self.retryable
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn suggestion(&self) -> &'static str {
        self.code.suggestion()
    }
}

impl fmt::Display for LinkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "code={} stage={} retryable={} target={} message={}",
            self.code.as_str(),
            self.stage.as_str(),
            self.retryable,
            self.target
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_else(|| "<none>".to_string()),
            self.message
        )
    }
}

impl std::error::Error for LinkError {}
