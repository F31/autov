use crate::error::{CoreError, CoreResult};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LocalPathSettings {
    pub cache_dir: Option<String>,
    pub model_dir: Option<String>,
    pub diagnostics_dir: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ModelConnectionSettings {
    pub enabled: bool,
    pub endpoint: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PrivacySettings {
    pub telemetry_enabled: bool,
    pub remote_providers_enabled: bool,
    pub background_analysis_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct DiagnosticSettings {
    pub include_local_paths: bool,
    pub include_environment: bool,
}

impl Default for DiagnosticSettings {
    fn default() -> Self {
        Self {
            include_local_paths: false,
            include_environment: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct WorkspaceSettings {
    pub paths: LocalPathSettings,
    pub model_connection: ModelConnectionSettings,
    pub capability_pack_dirs: Vec<String>,
    pub privacy: PrivacySettings,
    pub diagnostics: DiagnosticSettings,
    #[serde(default)]
    pub preferences: Vec<UserPreference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UserPreference {
    pub preference_id: String,
    pub actor_id: String,
    pub key: String,
    pub value: String,
    pub enabled: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

impl UserPreference {
    pub fn validate(&self) -> CoreResult<()> {
        for (label, value) in [
            ("preference_id", self.preference_id.as_str()),
            ("actor_id", self.actor_id.as_str()),
            ("key", self.key.as_str()),
        ] {
            if value.trim().is_empty() || value.len() > 128 {
                return Err(CoreError::validation(format!(
                    "user preference {label} must be a non-empty bounded string"
                )));
            }
        }
        if self.value.trim().is_empty() || self.value.len() > 4096 {
            return Err(CoreError::validation(
                "user preference value must be a non-empty bounded string",
            ));
        }
        if self.created_at_ms <= 0
            || self.updated_at_ms <= 0
            || self.updated_at_ms < self.created_at_ms
        {
            return Err(CoreError::validation(
                "user preference timestamps must be positive and ordered",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveUserPreferenceRequest {
    pub preference_id: String,
    pub actor_id: String,
    pub key: String,
    pub value: String,
    #[serde(default = "default_preference_enabled")]
    pub enabled: bool,
}

fn default_preference_enabled() -> bool {
    true
}

impl SaveUserPreferenceRequest {
    pub fn validate(&self) -> CoreResult<()> {
        for (label, value) in [
            ("preference_id", self.preference_id.as_str()),
            ("actor_id", self.actor_id.as_str()),
            ("key", self.key.as_str()),
        ] {
            if value.trim().is_empty() || value.len() > 128 {
                return Err(CoreError::validation(format!(
                    "user preference {label} must be a non-empty bounded string"
                )));
            }
        }
        if self.value.trim().is_empty() || self.value.len() > 4096 {
            return Err(CoreError::validation(
                "user preference value must be a non-empty bounded string",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ListUserPreferencesRequest {
    pub actor_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteUserPreferenceRequest {
    pub preference_id: String,
}

impl WorkspaceSettings {
    pub fn validate(&self) -> CoreResult<()> {
        for path in [
            self.paths.cache_dir.as_deref(),
            self.paths.model_dir.as_deref(),
            self.paths.diagnostics_dir.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            validate_optional_path(path)?;
        }
        for path in &self.capability_pack_dirs {
            validate_optional_path(path)?;
        }
        if let Some(endpoint) = &self.model_connection.endpoint {
            if endpoint.trim().is_empty() || endpoint.len() > 2048 || endpoint.contains('\0') {
                return Err(CoreError::validation(
                    "model connection endpoint must be a bounded non-empty string",
                ));
            }
        }
        if self.model_connection.enabled
            && self
                .model_connection
                .endpoint
                .as_deref()
                .map_or(true, |value| value.trim().is_empty())
        {
            return Err(CoreError::validation(
                "enabled model connection requires an endpoint",
            ));
        }
        if !self.privacy.remote_providers_enabled {
            if let Some(endpoint) = &self.model_connection.endpoint {
                if !is_loopback_endpoint(endpoint) {
                    return Err(CoreError::validation(
                        "remote model endpoints require remote_providers_enabled",
                    ));
                }
            }
        }
        let mut preference_ids = std::collections::BTreeSet::new();
        let mut actor_keys = std::collections::BTreeSet::new();
        for preference in &self.preferences {
            preference.validate()?;
            if !preference_ids.insert(preference.preference_id.as_str()) {
                return Err(CoreError::validation(
                    "workspace settings preferences contain duplicate preference ids",
                ));
            }
            if !actor_keys.insert((preference.actor_id.as_str(), preference.key.as_str())) {
                return Err(CoreError::validation(
                    "workspace settings preferences contain a duplicate actor/key pair",
                ));
            }
        }
        Ok(())
    }

    pub fn effective_model_connection_enabled(&self) -> bool {
        if !self.model_connection.enabled {
            return false;
        }
        let Some(endpoint) = self.model_connection.endpoint.as_deref() else {
            return false;
        };
        !endpoint.trim().is_empty()
            && (is_loopback_endpoint(endpoint) || self.privacy.remote_providers_enabled)
    }

    pub fn effective_background_analysis_enabled(&self) -> bool {
        self.privacy.background_analysis_enabled && self.effective_model_connection_enabled()
    }
}

fn validate_optional_path(path: &str) -> CoreResult<()> {
    if path.trim().is_empty() || path.len() > 4096 || path.contains('\0') || path.contains('\n') {
        return Err(CoreError::validation(
            "local path setting must be a bounded non-empty path",
        ));
    }
    Ok(())
}

pub fn is_loopback_endpoint(endpoint: &str) -> bool {
    let value = endpoint.trim().to_ascii_lowercase();
    let Some(rest) = value.strip_prefix("http://") else {
        return false;
    };
    let authority = rest
        .split(|character| matches!(character, '/' | '?' | '#'))
        .next()
        .unwrap_or_default();
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        let Some(end) = bracketed.find(']') else {
            return false;
        };
        &bracketed[..end]
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    if host == "localhost" {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(address)) => address == std::net::Ipv4Addr::LOCALHOST,
        Ok(std::net::IpAddr::V6(address)) => address == std::net::Ipv6Addr::LOCALHOST,
        Err(_) => false,
    }
}

pub fn redact_diagnostic_text(text: &str, sensitive_values: &[&str]) -> String {
    let mut redacted: String = text.to_owned();
    for secret in sensitive_values {
        if secret.len() >= 3 {
            redacted = redacted.replace(secret, "<redacted>");
        }
    }
    redacted
        .split_inclusive(char::is_whitespace)
        .map(|part| {
            let (token, suffix) =
                part.split_at(part.find(char::is_whitespace).unwrap_or(part.len()));
            if looks_like_local_path(token) {
                format!("<redacted-path>{suffix}")
            } else {
                part.to_owned()
            }
        })
        .collect()
}

pub const DIAGNOSTIC_BUNDLE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticBundle {
    pub schema_version: u32,
    pub generated_at_ms: i64,
    pub redacted_by_default: bool,
    pub telemetry_enabled: bool,
    pub remote_providers_enabled: bool,
    pub background_analysis_enabled: bool,
    pub model_connection_configured: bool,
    pub capability_pack_dir_count: usize,
    pub entries: Vec<String>,
}

impl DiagnosticBundle {
    pub fn new(
        settings: WorkspaceSettings,
        generated_at_ms: i64,
        entries: &[String],
        sensitive_values: &[&str],
    ) -> CoreResult<Self> {
        if generated_at_ms <= 0 {
            return Err(CoreError::validation(
                "diagnostic bundle generation time must be positive",
            ));
        }
        settings.validate()?;
        let entries = entries
            .iter()
            .map(|entry| {
                if settings.diagnostics.include_local_paths {
                    redact_secrets_only(entry, sensitive_values)
                } else {
                    redact_diagnostic_text(entry, sensitive_values)
                }
            })
            .collect();
        Ok(Self {
            schema_version: DIAGNOSTIC_BUNDLE_SCHEMA_VERSION,
            generated_at_ms,
            redacted_by_default: true,
            telemetry_enabled: settings.privacy.telemetry_enabled,
            remote_providers_enabled: settings.privacy.remote_providers_enabled,
            background_analysis_enabled: settings.effective_background_analysis_enabled(),
            model_connection_configured: settings.effective_model_connection_enabled(),
            capability_pack_dir_count: settings.capability_pack_dirs.len(),
            entries,
        })
    }
}

fn redact_secrets_only(text: &str, sensitive_values: &[&str]) -> String {
    let mut redacted = text.to_owned();
    for secret in sensitive_values {
        if secret.len() >= 3 {
            redacted = redacted.replace(secret, "<redacted>");
        }
    }
    redacted
}

fn looks_like_local_path(token: &str) -> bool {
    let token = token.trim_matches(|c: char| {
        matches!(
            c,
            '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | ':'
        )
    });
    if token.starts_with('/') || token.starts_with("\\\\") {
        return token.len() > 1;
    }
    let bytes = token.as_bytes();
    bytes.len() >= 4
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}
