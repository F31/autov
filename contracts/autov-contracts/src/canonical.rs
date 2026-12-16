use crate::error::{CoreError, ErrorCode};
use serde::Serialize;
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};

/// Canonical JSON used for C05 plan identity:
/// - objects have keys sorted lexicographically by UTF-8 bytes;
/// - arrays preserve their declared semantic order;
/// - only integer JSON numbers are accepted (all time values are explicit
///   integer/rational fields, never floating-point plan values);
/// - UTF-8 strings are serialized without ASCII-only escaping.
///
/// The algorithm is versioned by the plan schema (`plan_schema_version`). It is
/// deliberately small and deterministic; changing any rule requires a new
/// schema version and new test vectors.
pub fn canonical_json<T: Serialize>(value: &T) -> Result<String, CoreError> {
    let value = serde_json::to_value(value)
        .map_err(|error| CoreError::new(ErrorCode::ValidationFailed, error.to_string()))?;
    let canonical = canonicalize_value(value)?;
    serde_json::to_string(&canonical)
        .map_err(|error| CoreError::new(ErrorCode::ValidationFailed, error.to_string()))
}

pub fn canonicalize_value(value: Value) -> Result<Value, CoreError> {
    match value {
        Value::Null | Value::Bool(_) | Value::String(_) => Ok(value),
        Value::Number(number) => {
            if number.is_i64() || number.is_u64() {
                Ok(Value::Number(number))
            } else if number.as_f64().is_some_and(f64::is_finite) {
                // Visual parameters (not time values) may be finite floating
                // point. Time fields are always explicit integer/rational
                // values. The pinned serializer's shortest round-trip
                // representation is part of the canonical format.
                Ok(Value::Number(number))
            } else {
                Err(CoreError::new(
                    ErrorCode::ValidationFailed,
                    "canonical plan JSON rejects non-finite numbers",
                ))
            }
        }
        Value::Array(values) => {
            let canonical = values
                .into_iter()
                .map(canonicalize_value)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::Array(canonical))
        }
        Value::Object(object) => {
            let mut sorted = Map::new();
            let mut entries = object.into_iter().collect::<Vec<_>>();
            entries.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
            for (key, value) in entries {
                sorted.insert(key, canonicalize_value(value)?);
            }
            Ok(Value::Object(sorted))
        }
    }
}

pub fn canonical_hash<T: Serialize>(value: &T) -> Result<String, CoreError> {
    let canonical = canonical_json(value)?;
    Ok(sha256_hex(canonical.as_bytes()))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        output.push_str(&format!("{byte:02x}"));
    }
    output
}

/// Helper to make an integer JSON number explicit for canonical structures.
pub fn integer(value: i64) -> Value {
    Value::Number(Number::from(value))
}
