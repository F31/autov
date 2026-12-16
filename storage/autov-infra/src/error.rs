use autov_contracts::error::{CoreError, ErrorCode};

/// Maps a SQLite failure to the structured host error.
///
/// Constraint failures are not all corrupt storage: a duplicate primary key is
/// an expected aggregate conflict, while other constraint failures point at
/// invalid data that reached the repository. Everything else is reported as a
/// database failure without hiding the driver message.
pub(crate) fn sqlite_error(operation: &'static str, error: rusqlite::Error) -> CoreError {
    let code = match &error {
        rusqlite::Error::SqliteFailure(sqlite_error, _)
            if sqlite_error.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            match sqlite_error.extended_code.get() {
                rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
                | rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE => ErrorCode::AlreadyExists,
                rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY
                | rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
                | rusqlite::ffi::SQLITE_CONSTRAINT_NOTNULL => ErrorCode::ValidationFailed,
                _ => ErrorCode::Database,
            }
        }
        _ => ErrorCode::Database,
    };
    CoreError::new(code, format!("{operation}: {error}")).with_stage("storage.sqlite")
}
