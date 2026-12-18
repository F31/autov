use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, schemars::JsonSchema)]
        #[schemars(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> CoreResult<Self> {
                let value = value.into();
                validate_identifier(&value)?;
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }

            pub fn into_string(self) -> String {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl FromStr for $name {
            type Err = CoreError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::new(value)
            }
        }

        impl TryFrom<String> for $name {
            type Error = CoreError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl Serialize for $name {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                let value = String::deserialize(deserializer)?;
                Self::new(value).map_err(serde::de::Error::custom)
            }
        }
    };
}

pub(crate) fn validate_identifier(value: &str) -> CoreResult<()> {
    if value.is_empty() || value.len() > 128 {
        return Err(CoreError::validation(
            "identifiers must be 1..=128 bytes and non-empty",
        ));
    }
    let mut bytes = value.bytes();
    let first = bytes.next().unwrap_or_default();
    if !first.is_ascii_alphanumeric() {
        return Err(CoreError::validation(
            "identifiers must start with an ASCII letter or digit",
        ));
    }
    if !bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')) {
        return Err(CoreError::validation(
            "identifiers may contain only ASCII letters, digits, '_', '-' and '.'",
        ));
    }
    Ok(())
}

id_type!(WorkspaceId);
id_type!(ProjectId);
id_type!(RevisionId);
id_type!(NamedVersionId);
id_type!(DraftId);
id_type!(ScriptSegmentId);
id_type!(ProposalId);
id_type!(AssetId);
id_type!(ArtifactId);
id_type!(PlanId);
id_type!(JobId);
id_type!(NodeId);
id_type!(GrantId);
id_type!(SceneId);
id_type!(LayerId);
id_type!(TrackId);
id_type!(TrackItemId);
id_type!(AnimationId);
id_type!(ComponentInstanceId);
id_type!(PackId);
id_type!(CueId);
id_type!(ImportSessionId);
id_type!(LeaseId);
id_type!(KnowledgeEntryId);
id_type!(AcceptanceId);
id_type!(ReviewId);
id_type!(ExportId);

impl WorkspaceId {
    /// Stable identifier for the local default workspace.
    pub fn default_workspace() -> CoreResult<Self> {
        Self::new("default")
    }
}
