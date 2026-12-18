use crate::content::{AssetRef, ContentHash};
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{
    ComponentInstanceId, DraftId, ProjectId, RevisionId, SceneId, ScriptSegmentId, WorkspaceId,
};
use crate::project::validate_idempotency_key;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DRAFT_SCHEMA_VERSION: u32 = 1;
pub const MAX_DRAFT_PAYLOAD_BYTES: usize = 1_048_576;
pub const MAX_DRAFT_ASSET_REFS: usize = 256;
pub const MAX_DRAFT_PAYLOAD_DEPTH: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftKind {
    Brief,
    Script,
    Parameters,
    Storyboard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DraftTarget {
    ProjectRoot,
    ScriptSegment { segment_id: ScriptSegmentId },
    Scene { scene_id: SceneId },
    Instance { instance_id: ComponentInstanceId },
}

impl DraftTarget {
    /// Stable key used to enforce one active draft per actor/kind/target.
    pub fn key(&self) -> String {
        match self {
            Self::ProjectRoot => "project_root".to_owned(),
            Self::ScriptSegment { segment_id } => format!("script_segment:{}", segment_id.as_str()),
            Self::Scene { scene_id } => format!("scene:{}", scene_id.as_str()),
            Self::Instance { instance_id } => format!("instance:{}", instance_id.as_str()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditingDraft {
    pub draft_id: DraftId,
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub kind: DraftKind,
    pub target: DraftTarget,
    pub base_revision_id: RevisionId,
    pub draft_seq: u64,
    pub schema_version: u32,
    pub payload: Value,
    #[serde(default)]
    pub asset_refs: Vec<AssetRef>,
    pub updated_at_ms: i64,
}

impl EditingDraft {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("draft actor must not be empty"));
        }
        if self.draft_seq == 0 {
            return Err(CoreError::validation("draft sequence must be positive"));
        }
        if self.schema_version != DRAFT_SCHEMA_VERSION {
            return Err(CoreError::new(
                ErrorCode::UnsupportedSchemaVersion,
                format!(
                    "draft schema version {} is not supported; expected {DRAFT_SCHEMA_VERSION}",
                    self.schema_version
                ),
            ));
        }
        if self.asset_refs.len() > MAX_DRAFT_ASSET_REFS {
            return Err(CoreError::validation(format!(
                "a draft may reference at most {MAX_DRAFT_ASSET_REFS} assets"
            )));
        }
        validate_draft_payload(&self.payload)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveDraftRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub kind: DraftKind,
    pub target: DraftTarget,
    pub base_revision_id: RevisionId,
    pub expected_seq: u64,
    pub payload: Value,
    #[serde(default)]
    pub asset_refs: Vec<AssetRef>,
    pub request_key: String,
}

impl SaveDraftRequest {
    pub fn validate(&self) -> CoreResult<()> {
        if self.actor_id.trim().is_empty() {
            return Err(CoreError::validation("draft actor must not be empty"));
        }
        validate_idempotency_key(&self.request_key)?;
        if self.asset_refs.len() > MAX_DRAFT_ASSET_REFS {
            return Err(CoreError::validation(format!(
                "a draft may reference at most {MAX_DRAFT_ASSET_REFS} assets"
            )));
        }
        validate_draft_payload(&self.payload)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DraftSaveReceipt {
    pub draft_id: DraftId,
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub kind: DraftKind,
    pub target: DraftTarget,
    pub base_revision_id: RevisionId,
    pub draft_seq: u64,
    pub schema_version: u32,
    pub saved_at_ms: i64,
    pub stale: bool,
    pub content_digest: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredDraftRequest {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub request_key: String,
    pub request_digest: ContentHash,
    pub draft_id: DraftId,
    pub draft_seq: u64,
    pub schema_version: u32,
    pub saved_at_ms: i64,
    pub stale: bool,
    pub content_digest: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectDraftSummary {
    pub workspace_id: WorkspaceId,
    pub project_id: ProjectId,
    pub actor_id: String,
    pub draft_count: u64,
    pub latest_draft_id: DraftId,
    pub latest_kind: DraftKind,
    pub latest_target: DraftTarget,
    pub latest_base_revision_id: RevisionId,
    pub latest_updated_at_ms: i64,
}

/// Validates the bounded, non-executable draft payload contract.
///
/// Drafts may contain empty fields, partial values or values that are not yet
/// domain-valid, but they must remain a bounded JSON object without executable
/// payloads, raw credentials or arbitrary local paths. Content media must be
/// represented through `asset_refs`, not inline paths or embedded code.
pub fn validate_draft_payload(payload: &Value) -> CoreResult<()> {
    let Value::Object(_) = payload else {
        return Err(CoreError::validation("draft payload must be a JSON object"));
    };
    let encoded = serde_json::to_vec(payload).map_err(|error| {
        CoreError::validation(format!("draft payload is not serializable: {error}"))
    })?;
    if encoded.len() > MAX_DRAFT_PAYLOAD_BYTES {
        return Err(CoreError::validation(format!(
            "draft payload exceeds {MAX_DRAFT_PAYLOAD_BYTES} bytes"
        )));
    }
    validate_payload_value(payload, 0)?;
    Ok(())
}

fn validate_payload_value(value: &Value, depth: usize) -> CoreResult<()> {
    if depth > MAX_DRAFT_PAYLOAD_DEPTH {
        return Err(CoreError::validation("draft payload nesting is too deep"));
    }
    match value {
        Value::Object(object) => {
            for (key, child) in object {
                if forbidden_key(key).is_some() {
                    return Err(CoreError::validation(format!(
                        "draft payload contains a forbidden field: {key}"
                    )));
                }
                validate_payload_value(child, depth + 1)?;
            }
            Ok(())
        }
        Value::Array(values) => {
            for value in values {
                validate_payload_value(value, depth + 1)?;
            }
            Ok(())
        }
        Value::String(text) => validate_payload_text(text),
        Value::Null | Value::Bool(_) | Value::Number(_) => Ok(()),
    }
}

fn forbidden_key(key: &str) -> Option<&'static str> {
    let normalized = key
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect::<String>();
    if normalized == "code"
        || normalized == "sourcecode"
        || normalized == "executable"
        || normalized == "command"
        || normalized == "commands"
        || normalized == "shell"
        || normalized == "powershell"
        || normalized == "cmd"
        || normalized == "cmdline"
        || normalized == "scriptsrc"
        || normalized == "scripturl"
        || normalized == "eval"
    {
        return Some("executable_code");
    }
    if normalized == "token"
        || normalized.contains("password")
        || normalized.contains("passwd")
        || normalized.ends_with("secret")
        || normalized.ends_with("token")
        || normalized.ends_with("apikey")
        || normalized.contains("authorization")
        || normalized.contains("credential")
        || normalized.contains("privatekey")
        || normalized.contains("sessioncookie")
    {
        return Some("raw_credential");
    }
    for marker in ["密码", "口令", "令牌", "密钥", "私钥", "凭证", "可执行代码"] {
        if key.contains(marker) {
            return Some("forbidden_draft_field");
        }
    }
    None
}

fn validate_payload_text(text: &str) -> CoreResult<()> {
    if text
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(CoreError::validation(
            "draft payload text contains an unsupported control character",
        ));
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("<script")
        || lower.contains("javascript:")
        || lower.contains("vbscript:")
        || lower.contains("data:text/html")
        || lower.contains("#!/")
        || lower.contains("powershell -")
        || lower.contains("invoke-expression")
        || lower.contains("os.system(")
        || lower.contains("subprocess.")
        || lower.contains("eval(")
    {
        return Err(CoreError::validation(
            "draft payload text must not contain executable code",
        ));
    }
    if lower.contains("-----begin ") && lower.contains("private key-----") {
        return Err(CoreError::validation(
            "draft payload text must not contain a private key",
        ));
    }
    if let Some(rest) = lower.strip_prefix("bearer ") {
        if rest.len() >= 16 && !rest.chars().any(char::is_whitespace) {
            return Err(CoreError::validation(
                "draft payload text must not contain a raw bearer credential",
            ));
        }
    }
    if looks_like_credential_token(text) {
        return Err(CoreError::validation(
            "draft payload text must not contain a raw credential",
        ));
    }
    for token in text.split_whitespace() {
        let token = token.trim_matches(|character: char| {
            matches!(
                character,
                '"' | '\''
                    | '“'
                    | '”'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '<'
                    | '>'
                    | ','
                    | ';'
                    | '，'
                    | '。'
                    | '；'
            )
        });
        if token.is_empty() {
            continue;
        }
        let lower_token = token.to_ascii_lowercase();
        if lower_token.starts_with("file://")
            || token.starts_with('/')
            || token.starts_with('\\')
            || token.starts_with("~/")
            || token.starts_with("~\\")
            || token.starts_with("./")
            || token.starts_with(".\\")
            || token.starts_with("../")
            || token.starts_with("..\\")
            || token.contains("../")
            || token.contains("..\\")
        {
            return Err(CoreError::validation(
                "draft payload must not contain arbitrary local paths",
            ));
        }
        if has_windows_drive_path(token) {
            return Err(CoreError::validation(
                "draft payload must not contain arbitrary local paths",
            ));
        }
    }
    Ok(())
}

fn looks_like_credential_token(text: &str) -> bool {
    if text.starts_with("sk-") || text.starts_with("ghp_") || text.starts_with("github_pat_") {
        return true;
    }
    if text.starts_with("eyJ") && text.matches('.').count() >= 2 {
        return true;
    }
    if let Some(rest) = text.strip_prefix("AKIA") {
        if rest.len() >= 16
            && rest
                .chars()
                .all(|character| character.is_ascii_uppercase() || character.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

fn has_windows_drive_path(token: &str) -> bool {
    let bytes = token.as_bytes();
    bytes.windows(3).enumerate().any(|(index, window)| {
        window[0].is_ascii_alphabetic()
            && window[1] == b':'
            && matches!(window[2], b'/' | b'\\')
            && (index == 0 || !bytes[index - 1].is_ascii_alphanumeric())
    })
}
