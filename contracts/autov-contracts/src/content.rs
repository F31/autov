use crate::canonical::sha256_hex;
use crate::capability::SourceFetchPurpose;
use crate::error::{CoreError, CoreResult, ErrorCode};
use crate::ids::{
    ArtifactId, AssetId, ImportSessionId, JobId, KnowledgeEntryId, PlanId, ProjectId, RevisionId,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const DATASET_SNAPSHOT_SCHEMA_VERSION: u32 = 1;
/// Maximum bytes accepted when a compiler resolves one immutable dataset snapshot.
pub const MAX_DATASET_SNAPSHOT_BYTES: u64 = 64 * 1024 * 1024;
/// Bound for one dataset cell rendered into a component template.
pub const MAX_DATASET_CELL_TEXT_BYTES: usize = 64 * 1024;
/// Bound for a dataset stable key used in derived layer ids.
pub const MAX_DATASET_KEY_BYTES: usize = 512;

/// Immutable SHA-256 content hash rendered as 64 lowercase hex characters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, schemars::JsonSchema)]
pub struct ContentHash(String);

impl<'de> Deserialize<'de> for ContentHash {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        ContentHash::new(value).map_err(serde::de::Error::custom)
    }
}

impl ContentHash {
    pub fn new(value: impl Into<String>) -> CoreResult<Self> {
        let value = value.into();
        if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(CoreError::validation(
                "content hashes must be 64 hexadecimal characters",
            ));
        }
        Ok(Self(value.to_ascii_lowercase()))
    }

    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self(sha256_hex(bytes))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Managed blob metadata exposed by the content-addressed store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StoredBlob {
    pub content_hash: ContentHash,
    pub byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AssetRef {
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ArtifactRef {
    pub artifact_id: ArtifactId,
    pub content_hash: ContentHash,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RightsStatus {
    #[default]
    Unknown,
    Declared,
    Verified,
    Rejected,
}

impl RightsStatus {
    pub const fn is_granted(self) -> bool {
        matches!(self, Self::Declared | Self::Verified)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RightsUse {
    Access,
    Use,
    Commercial,
    Distribution,
    Attribution,
}

/// Rights stay conservative until a user or trusted source supplies evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RightsRecord {
    pub status: RightsStatus,
    pub attribution: Option<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub access_right: RightsStatus,
    #[serde(default)]
    pub use_right: RightsStatus,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub acquired_at_ms: Option<i64>,
    #[serde(default)]
    pub declarant: Option<String>,
    #[serde(default)]
    pub commercial_right: RightsStatus,
    #[serde(default)]
    pub distribution_right: RightsStatus,
    #[serde(default)]
    pub attribution_right: RightsStatus,
}

impl Default for RightsRecord {
    fn default() -> Self {
        Self {
            status: RightsStatus::Unknown,
            attribution: None,
            note: None,
            access_right: RightsStatus::Unknown,
            use_right: RightsStatus::Unknown,
            source_url: None,
            acquired_at_ms: None,
            declarant: None,
            commercial_right: RightsStatus::Unknown,
            distribution_right: RightsStatus::Unknown,
            attribution_right: RightsStatus::Unknown,
        }
    }
}

impl RightsRecord {
    pub fn right_status(&self, rights_use: RightsUse) -> RightsStatus {
        match rights_use {
            RightsUse::Access => self.access_right,
            RightsUse::Use => self.use_right,
            RightsUse::Commercial => self.commercial_right,
            RightsUse::Distribution => self.distribution_right,
            RightsUse::Attribution => self.attribution_right,
        }
    }

    pub fn attribution_notice(&self) -> Option<&str> {
        self.attribution
            .as_deref()
            .filter(|notice| !notice.trim().is_empty())
    }

    /// Conservative per-use permission check. Unknown values never grant a
    /// right; attribution additionally requires a usable notice.
    pub fn permits(&self, rights_use: RightsUse) -> bool {
        if !self.right_status(rights_use).is_granted() {
            return false;
        }
        match rights_use {
            RightsUse::Access
            | RightsUse::Use
            | RightsUse::Commercial
            | RightsUse::Distribution => true,
            RightsUse::Attribution => self.attribution_notice().is_some(),
        }
    }

    pub fn check_use(&self, rights_use: RightsUse) -> CoreResult<()> {
        if self.permits(rights_use) {
            Ok(())
        } else {
            Err(CoreError::authorization_required(format!(
                "rights record does not grant {}",
                rights_use_label(rights_use)
            )))
        }
    }

    pub fn check_uses(&self, rights_uses: &[RightsUse]) -> CoreResult<()> {
        for rights_use in rights_uses {
            self.check_use(*rights_use)?;
        }
        Ok(())
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    #[default]
    SourceAsset,
    MediaAsset,
    DatasetAsset,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Asset {
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
    pub original_name: Option<String>,
    pub rights: RightsRecord,
    pub created_at_ms: i64,
    #[serde(default)]
    pub kind: AssetKind,
}

/// Result of one successful direct-link source import. Failed imports retain
/// their attempt error on the Job and never create this report or a ready
/// asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ImportReport {
    pub import_id: ImportSessionId,
    pub job_id: JobId,
    pub plan_id: PlanId,
    pub purpose: SourceFetchPurpose,
    pub requested_url: String,
    pub final_url: String,
    pub redirect_count: u32,
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
    pub rights: RightsRecord,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub created_at_ms: i64,
    #[serde(default)]
    pub source_kind: ImportSourceKind,
    #[serde(default)]
    pub source_name: String,
    #[serde(default)]
    pub format_report: Option<ImportFormatReport>,
    #[serde(default)]
    pub dataset_report: Option<DatasetReport>,
}

impl ImportReport {
    pub fn validate(&self) -> CoreResult<()> {
        ensure_non_empty_media_type(&self.media_type)?;
        if self.created_at_ms <= 0 {
            return Err(CoreError::validation(
                "import report created_at_ms must be positive",
            ));
        }
        match self.source_kind {
            ImportSourceKind::DirectUrl => {
                if self.requested_url.trim().is_empty() || self.final_url.trim().is_empty() {
                    return Err(CoreError::validation(
                        "direct-link import report requires requested and final URLs",
                    ));
                }
            }
            ImportSourceKind::LocalFile => {
                if self.source_name.trim().is_empty()
                    || self.source_name.contains('/')
                    || self.source_name.contains('\\')
                {
                    return Err(CoreError::validation(
                        "local import report requires a file-name-only source name",
                    ));
                }
            }
        }
        if let Some(format) = &self.format_report {
            ensure_non_empty_media_type(&format.media_type)?;
            if format.detected_format.trim().is_empty() {
                return Err(CoreError::validation(
                    "import format report requires a detected format",
                ));
            }
            if let Some(document) = &format.document_content_report {
                document.validate()?;
            }
        }
        if let Some(dataset) = &self.dataset_report {
            dataset.validate()?;
        }
        Ok(())
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ImportSourceKind {
    #[default]
    DirectUrl,
    LocalFile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ImportFormatReport {
    pub detected_format: String,
    pub media_type: String,
    pub supported: bool,
    pub proxy_generated: bool,
    pub thumbnail_generated: bool,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub document_content_report: Option<crate::document_content::DocumentContentReport>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DatasetValueKind {
    String,
    Number,
    Boolean,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DatasetColumnSpec {
    pub name: String,
    pub kind: DatasetValueKind,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default = "default_true")]
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DatasetImportSpec {
    pub source: String,
    pub key: String,
    #[serde(default)]
    pub expected_rows: Option<u64>,
    pub columns: Vec<DatasetColumnSpec>,
}

impl DatasetImportSpec {
    pub fn validate(&self) -> CoreResult<()> {
        if self.source.trim().is_empty() {
            return Err(CoreError::validation(
                "dataset import source label must not be empty",
            ));
        }
        if self.key.trim().is_empty() {
            return Err(CoreError::validation(
                "dataset import key field must not be empty",
            ));
        }
        validate_dataset_columns(&self.columns, &self.key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DatasetDiagnosticCode {
    InvalidFormat,
    MissingColumn,
    ExtraColumn,
    RowMismatch,
    MissingValue,
    InvalidType,
    NonFiniteNumber,
    UnitMismatch,
    MissingKey,
    DuplicateKey,
    RowCountMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DatasetDiagnostic {
    pub code: DatasetDiagnosticCode,
    #[serde(default)]
    pub row: Option<u64>,
    #[serde(default)]
    pub column: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DatasetReport {
    pub source: String,
    pub source_hash: ContentHash,
    pub key: String,
    pub row_count: u64,
    pub columns: Vec<DatasetColumnSpec>,
    #[serde(default)]
    pub diagnostics: Vec<DatasetDiagnostic>,
}

impl DatasetReport {
    pub fn validate(&self) -> CoreResult<()> {
        if self.source.trim().is_empty() {
            return Err(CoreError::validation(
                "dataset report source must not be empty",
            ));
        }
        validate_dataset_columns(&self.columns, &self.key)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DatasetSnapshot {
    pub schema_version: u32,
    pub report: DatasetReport,
    pub rows: Vec<serde_json::Value>,
}

impl DatasetSnapshot {
    /// Validates an immutable snapshot against its own declared schema. Import
    /// already rejects diagnostics; this check protects compilation from
    /// tampered or hand-written snapshots and keeps missing/duplicate keys,
    /// non-finite numbers and overlong text structured and fail-closed.
    pub fn validate(&self) -> CoreResult<()> {
        if self.schema_version != DATASET_SNAPSHOT_SCHEMA_VERSION {
            return Err(CoreError::new(
                ErrorCode::UnsupportedSchemaVersion,
                format!(
                    "dataset snapshot schema version {} is not supported; expected {}",
                    self.schema_version, DATASET_SNAPSHOT_SCHEMA_VERSION
                ),
            )
            .with_stage("content.dataset")
            .with_details(serde_json::json!({
                "reason": "unsupported_dataset_snapshot_schema",
            })));
        }
        self.report.validate()?;
        if !self.report.diagnostics.is_empty() {
            return Err(dataset_error(
                "dataset snapshot report still contains import diagnostics",
                "dataset_report_has_diagnostics",
                None,
                None,
            ));
        }
        let row_count = u64::try_from(self.rows.len()).unwrap_or(u64::MAX);
        if row_count != self.report.row_count {
            return Err(dataset_error(
                "dataset snapshot row count does not match its report",
                "dataset_row_count_mismatch",
                None,
                None,
            ));
        }
        let columns = self
            .report
            .columns
            .iter()
            .map(|column| (column.name.as_str(), column))
            .collect::<std::collections::BTreeMap<_, _>>();
        let mut keys = BTreeSet::new();
        for (index, row) in self.rows.iter().enumerate() {
            let row_number = u64::try_from(index + 1).unwrap_or(u64::MAX);
            let object = row.as_object().ok_or_else(|| {
                dataset_error(
                    "dataset snapshot rows must be JSON objects",
                    "dataset_row_not_object",
                    Some(row_number),
                    None,
                )
            })?;
            for name in object.keys() {
                if !columns.contains_key(name.as_str()) {
                    return Err(dataset_error(
                        format!("dataset row contains undeclared column {name:?}"),
                        "dataset_extra_column",
                        Some(row_number),
                        Some(name),
                    ));
                }
            }
            for column in &self.report.columns {
                let value = object.get(column.name.as_str());
                let Some(value) = value else {
                    if column.required || column.name == self.report.key {
                        return Err(dataset_error(
                            format!("dataset row is missing required column {:?}", column.name),
                            "dataset_missing_value",
                            Some(row_number),
                            Some(&column.name),
                        ));
                    }
                    continue;
                };
                if value.is_null() {
                    if column.required || column.name == self.report.key {
                        return Err(dataset_error(
                            format!("dataset row has a null required column {:?}", column.name),
                            "dataset_missing_value",
                            Some(row_number),
                            Some(&column.name),
                        ));
                    }
                    continue;
                }
                match value {
                    serde_json::Value::String(text) => {
                        if column.kind != DatasetValueKind::String {
                            return Err(dataset_type_error(row_number, &column.name));
                        }
                        if text.len() > MAX_DATASET_CELL_TEXT_BYTES {
                            return Err(dataset_error(
                                format!(
                                    "dataset column {:?} text exceeds {} bytes",
                                    column.name, MAX_DATASET_CELL_TEXT_BYTES
                                ),
                                "dataset_text_too_long",
                                Some(row_number),
                                Some(&column.name),
                            ));
                        }
                        if column.name == self.report.key {
                            if text.is_empty() {
                                return Err(dataset_error(
                                    "dataset stable key must not be empty",
                                    "dataset_missing_key",
                                    Some(row_number),
                                    Some(&column.name),
                                ));
                            }
                            if text.len() > MAX_DATASET_KEY_BYTES {
                                return Err(dataset_error(
                                    format!(
                                        "dataset stable key exceeds {} bytes",
                                        MAX_DATASET_KEY_BYTES
                                    ),
                                    "dataset_key_too_long",
                                    Some(row_number),
                                    Some(&column.name),
                                ));
                            }
                            if !keys.insert(text.clone()) {
                                return Err(dataset_error(
                                    format!("dataset stable key {text:?} is duplicated"),
                                    "dataset_duplicate_key",
                                    Some(row_number),
                                    Some(&column.name),
                                ));
                            }
                        }
                    }
                    serde_json::Value::Number(number) => {
                        if column.kind != DatasetValueKind::Number {
                            return Err(dataset_type_error(row_number, &column.name));
                        }
                        if number.as_f64().is_none_or(|value| !value.is_finite()) {
                            return Err(dataset_error(
                                format!(
                                    "dataset column {:?} contains a non-finite number",
                                    column.name
                                ),
                                "dataset_non_finite_number",
                                Some(row_number),
                                Some(&column.name),
                            ));
                        }
                    }
                    serde_json::Value::Bool(_) => {
                        if column.kind != DatasetValueKind::Boolean {
                            return Err(dataset_type_error(row_number, &column.name));
                        }
                    }
                    _ => return Err(dataset_type_error(row_number, &column.name)),
                }
            }
        }
        Ok(())
    }
}

fn dataset_type_error(row: u64, column: &str) -> CoreError {
    dataset_error(
        format!("dataset column {column:?} has a value of the wrong type"),
        "dataset_invalid_type",
        Some(row),
        Some(column),
    )
}

fn dataset_error(
    message: impl Into<String>,
    reason: &str,
    row: Option<u64>,
    column: Option<&str>,
) -> CoreError {
    let mut details = serde_json::json!({ "reason": reason });
    if let Some(row) = row {
        details["row"] = serde_json::json!(row);
    }
    if let Some(column) = column {
        details["column"] = serde_json::json!(column);
    }
    CoreError::new(ErrorCode::ValidationFailed, message)
        .with_stage("content.dataset")
        .with_details(details)
}

fn validate_dataset_columns(columns: &[DatasetColumnSpec], key: &str) -> CoreResult<()> {
    if columns.is_empty() {
        return Err(CoreError::validation(
            "dataset schema must contain at least one column",
        ));
    }
    let mut names = std::collections::BTreeSet::new();
    let mut key_kind = None;
    for column in columns {
        if column.name.trim().is_empty() {
            return Err(CoreError::validation(
                "dataset column name must not be empty",
            ));
        }
        if !names.insert(column.name.as_str()) {
            return Err(CoreError::validation(format!(
                "dataset schema contains duplicate column {:?}",
                column.name
            )));
        }
        if let Some(unit) = &column.unit {
            if unit.trim().is_empty() {
                return Err(CoreError::validation(format!(
                    "dataset column {:?} has an empty unit",
                    column.name
                )));
            }
            if column.kind != DatasetValueKind::Number {
                return Err(CoreError::validation(format!(
                    "dataset column {:?} has a unit but is not numeric",
                    column.name
                )));
            }
        }
        if column.name == key {
            key_kind = Some(column.kind);
        }
    }
    match key_kind {
        Some(DatasetValueKind::String) => Ok(()),
        Some(_) => Err(CoreError::validation(
            "dataset stable key column must use string type",
        )),
        None => Err(CoreError::validation(format!(
            "dataset stable key column {key:?} is not declared in the schema"
        ))),
    }
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportSessionState {
    Running,
    Ready,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ImportSession {
    pub import_id: ImportSessionId,
    pub job_id: JobId,
    pub plan_id: PlanId,
    pub source_kind: ImportSourceKind,
    pub source_name: String,
    pub purpose: SourceFetchPurpose,
    pub state: ImportSessionState,
    #[serde(default)]
    pub asset_id: Option<AssetId>,
    #[serde(default)]
    pub content_hash: Option<ContentHash>,
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub byte_len: Option<u64>,
    #[serde(default)]
    pub error: Option<String>,
    pub created_at_ms: i64,
    #[serde(default)]
    pub closed_at_ms: Option<i64>,
}

impl ImportSession {
    pub fn validate(&self) -> CoreResult<()> {
        if self.source_name.trim().is_empty() {
            return Err(CoreError::validation(
                "import session source name must not be empty",
            ));
        }
        if self.created_at_ms <= 0 {
            return Err(CoreError::validation(
                "import session created_at_ms must be positive",
            ));
        }
        match self.state {
            ImportSessionState::Running => {
                if self.closed_at_ms.is_some() {
                    return Err(CoreError::validation(
                        "running import session must not have closed_at_ms",
                    ));
                }
            }
            ImportSessionState::Ready => {
                if self.asset_id.is_none()
                    || self.content_hash.is_none()
                    || self.media_type.is_none()
                    || self.byte_len.is_none()
                    || self.closed_at_ms.is_none()
                {
                    return Err(CoreError::validation(
                        "ready import session must carry asset metadata and close time",
                    ));
                }
            }
            ImportSessionState::Failed | ImportSessionState::Cancelled => {
                if self.closed_at_ms.is_none() {
                    return Err(CoreError::validation(
                        "terminal import session must carry closed_at_ms",
                    ));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    RenderSpec,
    MediaProbe,
    RenderedVideo,
    Thumbnail,
    Proxy,
    /// Single-frame renderer preview PNG. Presentation-only derivative: it is
    /// never a delivery artifact, never a production input and stays outside
    /// retention roots unless explicitly retained.
    PreviewFrame,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Artifact {
    pub artifact_id: ArtifactId,
    pub content_hash: ContentHash,
    pub media_type: String,
    pub byte_len: u64,
    pub kind: ArtifactKind,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Representation {
    pub representation_id: String,
    pub asset_id: AssetId,
    #[serde(default)]
    pub artifact_id: Option<ArtifactId>,
    pub content_hash: ContentHash,
    pub purpose: String,
    pub media_type: String,
    pub created_at_ms: i64,
    pub representation_kind: RepresentationKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RepresentationKind {
    Original,
    Mezzanine,
    Proxy,
    Thumbnail,
    Delivery,
}

impl RepresentationKind {
    /// Only original/mezzanine bytes may be used as formal production inputs.
    /// Proxy, thumbnail and delivery views are convenience or presentation
    /// derivatives and must never masquerade as the original.
    pub const fn production_input_allowed(self) -> bool {
        matches!(self, Self::Original | Self::Mezzanine)
    }
}

impl Representation {
    pub fn validate(&self) -> CoreResult<()> {
        if self.representation_id.trim().is_empty() || self.purpose.trim().is_empty() {
            return Err(CoreError::validation(
                "representation id and purpose must not be empty",
            ));
        }
        ensure_non_empty_media_type(&self.media_type)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AssetUsage {
    pub usage_id: String,
    pub asset_id: AssetId,
    pub content_hash: ContentHash,
    #[serde(default)]
    pub representation_id: Option<String>,
    pub purpose: String,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub revision_id: Option<RevisionId>,
    pub created_at_ms: i64,
}

impl AssetUsage {
    pub fn validate(&self) -> CoreResult<()> {
        if self.usage_id.trim().is_empty() || self.purpose.trim().is_empty() {
            return Err(CoreError::validation(
                "asset usage id and purpose must not be empty",
            ));
        }
        if self.created_at_ms <= 0 {
            return Err(CoreError::validation(
                "asset usage created_at_ms must be positive",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssetRelationKind {
    DerivedFrom,
    ProxyOf,
    ThumbnailOf,
    ReboundFrom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AssetRelation {
    pub relation_id: String,
    pub from_asset_id: AssetId,
    pub from_content_hash: ContentHash,
    pub to_asset_id: AssetId,
    pub to_content_hash: ContentHash,
    pub relation_kind: AssetRelationKind,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub revision_id: Option<RevisionId>,
    pub created_at_ms: i64,
}

impl AssetRelation {
    pub fn validate(&self) -> CoreResult<()> {
        if self.relation_id.trim().is_empty() {
            return Err(CoreError::validation("asset relation id must not be empty"));
        }
        if self.from_asset_id == self.to_asset_id {
            return Err(CoreError::validation(
                "asset relation endpoints must be different assets",
            ));
        }
        if self.created_at_ms <= 0 {
            return Err(CoreError::validation(
                "asset relation created_at_ms must be positive",
            ));
        }
        Ok(())
    }
}

impl ArtifactRef {
    pub fn new(artifact_id: ArtifactId, content_hash: ContentHash) -> Self {
        Self {
            artifact_id,
            content_hash,
        }
    }
}

pub fn ensure_non_empty_media_type(media_type: &str) -> CoreResult<()> {
    if media_type.trim().is_empty() {
        return Err(CoreError::new(
            ErrorCode::ValidationFailed,
            "media_type must not be empty",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeKind {
    DomainFact,
    ToolPlaybook,
    CreativeGuide,
    Experience,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeScope {
    Workspace,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeStatus {
    Candidate,
    Reviewed,
    Stale,
    Revoked,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
pub enum KnowledgeTrustTier {
    T0,
    T1,
    #[default]
    T2,
    T3,
}

impl KnowledgeTrustTier {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::T0 => "T0",
            Self::T1 => "T1",
            Self::T2 => "T2",
            Self::T3 => "T3",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema)]
pub struct KnowledgeApplicability {
    #[serde(default)]
    pub capability_id: Option<String>,
    #[serde(default)]
    pub provider_build: Option<String>,
    #[serde(default)]
    pub device_class: Option<String>,
}

impl KnowledgeApplicability {
    fn validate(&self) -> CoreResult<()> {
        for (label, value) in [
            ("capability_id", self.capability_id.as_deref()),
            ("provider_build", self.provider_build.as_deref()),
            ("device_class", self.device_class.as_deref()),
        ] {
            if value.is_some_and(|value| value.trim().is_empty()) {
                return Err(CoreError::validation(format!(
                    "knowledge applicability {label} must not be empty"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct KnowledgeEntry {
    pub knowledge_id: KnowledgeEntryId,
    pub kind: KnowledgeKind,
    pub scope: KnowledgeScope,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    pub source_ref: String,
    pub source_hash: ContentHash,
    pub locator: String,
    pub version: u32,
    pub status: KnowledgeStatus,
    #[serde(default)]
    pub trust_tier: KnowledgeTrustTier,
    pub applicability: KnowledgeApplicability,
    pub rights_ref: String,
    #[serde(default)]
    pub review_ref: Option<String>,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

impl KnowledgeEntry {
    pub fn validate(&self) -> CoreResult<()> {
        for (label, value) in [
            ("source_ref", self.source_ref.as_str()),
            ("locator", self.locator.as_str()),
            ("rights_ref", self.rights_ref.as_str()),
            ("title", self.title.as_str()),
            ("body", self.body.as_str()),
        ] {
            if value.trim().is_empty() {
                return Err(CoreError::validation(format!(
                    "knowledge entry {label} must not be empty"
                )));
            }
        }
        match (self.scope, &self.project_id) {
            (KnowledgeScope::Workspace, None) => {}
            (KnowledgeScope::Workspace, Some(_)) => {
                return Err(CoreError::validation(
                    "workspace knowledge must not carry a project id",
                ))
            }
            (KnowledgeScope::Project, Some(_)) => {}
            (KnowledgeScope::Project, None) => {
                return Err(CoreError::validation(
                    "project knowledge requires a project id",
                ))
            }
        }
        if self.version == 0 {
            return Err(CoreError::validation(
                "knowledge entry version must be positive",
            ));
        }
        if self.trust_tier == KnowledgeTrustTier::T0 && self.status == KnowledgeStatus::Reviewed {
            return Err(CoreError::validation(
                "T0 model inference cannot be stored as reviewed knowledge",
            ));
        }
        if self.created_at_ms <= 0 || self.updated_at_ms <= 0 {
            return Err(CoreError::validation(
                "knowledge entry timestamps must be positive",
            ));
        }
        if self.updated_at_ms < self.created_at_ms {
            return Err(CoreError::validation(
                "knowledge entry updated_at_ms must not precede created_at_ms",
            ));
        }
        if self
            .review_ref
            .as_deref()
            .is_some_and(|reference| reference.trim().is_empty())
        {
            return Err(CoreError::validation(
                "knowledge entry review_ref must not be empty",
            ));
        }
        self.applicability.validate()?;
        validate_knowledge_terms(&self.tags, "tag")?;
        validate_knowledge_terms(&self.keywords, "keyword")?;
        Ok(())
    }

    pub fn visible_to(&self, project_id: Option<&ProjectId>) -> bool {
        match self.scope {
            KnowledgeScope::Workspace => true,
            KnowledgeScope::Project => self.project_id.as_ref() == project_id,
        }
    }

    /// Derived search text. The persistence layer stores this materialization
    /// and the rebuild use case regenerates it; no Project, Plan, Job or blob
    /// fact depends on it.
    pub fn search_text(&self) -> String {
        let mut text = String::new();
        for value in [
            self.title.as_str(),
            self.body.as_str(),
            self.source_ref.as_str(),
            self.locator.as_str(),
        ] {
            text.push_str(value);
            text.push('\n');
        }
        for tag in &self.tags {
            text.push_str(tag);
            text.push('\n');
        }
        for keyword in &self.keywords {
            text.push_str(keyword);
            text.push('\n');
        }
        text.to_lowercase()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct KnowledgePackEntry {
    pub knowledge_id: KnowledgeEntryId,
    pub kind: KnowledgeKind,
    pub locator: String,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub applicability: KnowledgeApplicability,
    #[serde(default)]
    pub review_ref: Option<String>,
    #[serde(default = "default_knowledge_version")]
    pub version: u32,
    #[serde(default)]
    pub trust_tier: KnowledgeTrustTier,
}

impl KnowledgePackEntry {
    fn validate(&self) -> CoreResult<()> {
        for (label, value) in [
            ("locator", self.locator.as_str()),
            ("title", self.title.as_str()),
            ("body", self.body.as_str()),
        ] {
            if value.trim().is_empty() {
                return Err(CoreError::validation(format!(
                    "knowledge pack entry {label} must not be empty"
                )));
            }
        }
        if self.version == 0 {
            return Err(CoreError::validation(
                "knowledge pack entry version must be positive",
            ));
        }
        if self
            .review_ref
            .as_deref()
            .is_some_and(|reference| reference.trim().is_empty())
        {
            return Err(CoreError::validation(
                "knowledge pack entry review_ref must not be empty",
            ));
        }
        self.applicability.validate()?;
        validate_knowledge_terms(&self.tags, "tag")?;
        validate_knowledge_terms(&self.keywords, "keyword")?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct KnowledgePack {
    pub source_ref: String,
    pub rights_ref: String,
    pub entries: Vec<KnowledgePackEntry>,
}

impl KnowledgePack {
    pub fn validate(&self) -> CoreResult<()> {
        if self.source_ref.trim().is_empty() {
            return Err(CoreError::validation(
                "knowledge pack source_ref must not be empty",
            ));
        }
        if self.rights_ref.trim().is_empty() {
            return Err(CoreError::validation(
                "knowledge pack rights_ref must not be empty",
            ));
        }
        if self.entries.is_empty() {
            return Err(CoreError::validation(
                "knowledge pack must contain at least one entry",
            ));
        }
        let mut ids = std::collections::BTreeSet::new();
        for entry in &self.entries {
            entry.validate()?;
            if !ids.insert(entry.knowledge_id.as_str()) {
                return Err(CoreError::validation(format!(
                    "knowledge pack contains duplicate entry {:?}",
                    entry.knowledge_id
                )));
            }
        }
        Ok(())
    }
}

fn validate_knowledge_terms(terms: &[String], label: &str) -> CoreResult<()> {
    for term in terms {
        if term.trim().is_empty() {
            return Err(CoreError::validation(format!(
                "knowledge {label} must not be empty"
            )));
        }
    }
    Ok(())
}

const fn default_knowledge_version() -> u32 {
    1
}

fn rights_use_label(rights_use: RightsUse) -> &'static str {
    match rights_use {
        RightsUse::Access => "access",
        RightsUse::Use => "use",
        RightsUse::Commercial => "commercial use",
        RightsUse::Distribution => "distribution",
        RightsUse::Attribution => "attribution",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RetentionTarget {
    Asset { asset_id: AssetId },
    Artifact { artifact_id: ArtifactId },
}

impl RetentionTarget {
    pub fn kind_label(&self) -> &'static str {
        match self {
            Self::Asset { .. } => "asset",
            Self::Artifact { .. } => "artifact",
        }
    }

    pub fn target_id(&self) -> &str {
        match self {
            Self::Asset { asset_id } => asset_id.as_str(),
            Self::Artifact { artifact_id } => artifact_id.as_str(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RetentionRootKind {
    UserLock,
    DeliveredArtifact,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ContentRetentionRoot {
    pub target: RetentionTarget,
    pub kind: RetentionRootKind,
    pub reason: String,
    pub created_by: String,
    pub created_at_ms: i64,
}

impl ContentRetentionRoot {
    pub fn validate(&self) -> CoreResult<()> {
        if self.reason.trim().is_empty() {
            return Err(CoreError::validation(
                "retention root reason must not be empty",
            ));
        }
        if self.created_by.trim().is_empty() {
            return Err(CoreError::validation(
                "retention root creator must not be empty",
            ));
        }
        if self.created_at_ms <= 0 {
            return Err(CoreError::validation(
                "retention root created_at_ms must be positive",
            ));
        }
        if matches!(self.kind, RetentionRootKind::DeliveredArtifact)
            && matches!(self.target, RetentionTarget::Asset { .. })
        {
            return Err(CoreError::validation(
                "delivered retention roots must target an artifact",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ContentGcPreview {
    pub generated_at_ms: i64,
    pub preview_hash: ContentHash,
    pub root_hashes: Vec<ContentHash>,
    pub candidate_artifacts: Vec<Artifact>,
    pub candidate_representations: Vec<String>,
    pub candidate_blobs: Vec<StoredBlob>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ContentGcBlobFailure {
    pub content_hash: ContentHash,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ContentGcExecution {
    pub preview_hash: ContentHash,
    pub artifacts_removed: u64,
    pub representations_removed: u64,
    pub blobs_removed: u64,
    pub blobs_already_absent: u64,
    #[serde(default)]
    pub failed_blobs: Vec<ContentGcBlobFailure>,
}
