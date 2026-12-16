//! Conversion helpers shared by the SQLite repositories.
//!
//! Persisted rows are decoded into contract types and structurally validated
//! by the repositories before they are returned. Conversion failures are
//! surfaced as database errors; they are never coerced into "missing" rows.

use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::str::FromStr;

pub(super) fn encode_json<T: Serialize + ?Sized>(
    value: &T,
    field: &'static str,
) -> CoreResult<String> {
    serde_json::to_string(value).map_err(|error| internal_encode_error(field, &error))
}

pub(super) fn encode_token<T: Serialize>(value: &T, field: &'static str) -> CoreResult<String> {
    let encoded =
        serde_json::to_value(value).map_err(|error| internal_encode_error(field, &error))?;
    match encoded {
        serde_json::Value::String(token) => Ok(token),
        _ => Err(CoreError::new(
            ErrorCode::Internal,
            format!("{field} must serialize as a JSON string token"),
        )
        .with_stage("storage.sqlite")),
    }
}

fn internal_encode_error(field: &'static str, error: &serde_json::Error) -> CoreError {
    CoreError::new(
        ErrorCode::Internal,
        format!("failed to encode {field} snapshot for storage"),
    )
    .with_details(serde_json::json!({ "error": error.to_string() }))
    .with_stage("storage.sqlite")
}

pub(super) fn to_sql_unsigned(value: u64, field: &'static str) -> CoreResult<i64> {
    i64::try_from(value).map_err(|_| {
        CoreError::validation(format!(
            "{field} value {value} exceeds the SQLite INTEGER range"
        ))
        .with_stage("storage.sqlite")
    })
}

pub(super) fn parse_u64(value: i64, column: usize) -> rusqlite::Result<u64> {
    u64::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(column, value))
}

pub(super) fn parse_u32(value: i64, column: usize) -> rusqlite::Result<u32> {
    u32::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(column, value))
}

pub(super) fn row_error(
    column: usize,
    error: impl std::error::Error + Send + Sync + 'static,
) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, Box::new(error))
}

pub(super) fn parse_stored_id<T: FromStr<Err = CoreError>>(
    value: String,
    column: usize,
) -> rusqlite::Result<T> {
    value.parse::<T>().map_err(|error| row_error(column, error))
}

pub(super) fn parse_optional_stored_id<T: FromStr<Err = CoreError>>(
    value: Option<String>,
    column: usize,
) -> rusqlite::Result<Option<T>> {
    match value {
        Some(value) => parse_stored_id(value, column).map(Some),
        None => Ok(None),
    }
}

pub(super) fn parse_stored_hash(value: String, column: usize) -> rusqlite::Result<ContentHash> {
    ContentHash::new(value).map_err(|error| row_error(column, error))
}

pub(super) fn parse_optional_stored_hash(
    value: Option<String>,
    column: usize,
) -> rusqlite::Result<Option<ContentHash>> {
    match value {
        Some(value) => parse_stored_hash(value, column).map(Some),
        None => Ok(None),
    }
}

pub(super) fn parse_stored_json<T: DeserializeOwned>(
    text: String,
    column: usize,
) -> rusqlite::Result<T> {
    serde_json::from_str(&text).map_err(|error| row_error(column, error))
}

pub(super) fn parse_stored_token<T: DeserializeOwned>(
    token: String,
    column: usize,
) -> rusqlite::Result<T> {
    serde_json::from_value(serde_json::Value::String(token))
        .map_err(|error| row_error(column, error))
}

pub(super) fn corrupt(message: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::Database, message).with_stage("storage.sqlite")
}
