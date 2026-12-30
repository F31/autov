//! SQLite Unit of Work and typed repository implementations.
//!
//! [`SqliteUnitOfWork`] owns the only connection. Every use case runs through
//! [`UnitOfWork::transaction`], which starts `BEGIN IMMEDIATE`, hands
//! [`SqliteRepositories`] to the operation and commits only when the operation
//! returns `Ok(())`. A returned error, a dropped transaction or a panic rolls
//! back every repository write together; repository methods have no commit or
//! connection escape hatch.

mod codec;
mod repositories;

pub use crate::schema::SCHEMA_VERSION;
pub use repositories::SqliteRepositories;

use crate::error::sqlite_error;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::{Repositories, UnitOfWork};
use rusqlite::{params, Connection, TransactionBehavior};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(10);

/// A single-writer SQLite unit of work for the Base storage ports.
#[derive(Debug)]
pub struct SqliteUnitOfWork {
    connection: Connection,
}

impl SqliteUnitOfWork {
    /// Opens a file-backed workspace database.
    ///
    /// The parent directory is created when missing. A fresh database receives
    /// the single active baseline schema. A database whose recorded schema
    /// version is older or newer than [`SCHEMA_VERSION`] is rejected with
    /// `UnsupportedSchemaVersion`; older databases require offline migration.
    pub fn open(path: impl AsRef<Path>) -> CoreResult<Self> {
        let path = path.as_ref();
        if path.as_os_str().is_empty() {
            return Err(
                CoreError::invalid_input("sqlite database path must not be empty")
                    .with_stage("storage.sqlite"),
            );
        }
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|error| {
                    CoreError::new(
                        ErrorCode::Io,
                        format!(
                            "failed to create sqlite database directory {}: {error}",
                            parent.display()
                        ),
                    )
                    .with_stage("storage.sqlite")
                })?;
            }
        }
        let connection =
            Connection::open(path).map_err(|error| sqlite_error("open sqlite database", error))?;
        Self::from_connection(connection)
    }

    /// Opens an ephemeral in-memory database with the same schema.
    ///
    /// Intended for application use-case tests that need a real SQLite engine
    /// without workspace files; it provides no durability.
    pub fn open_in_memory() -> CoreResult<Self> {
        let connection = Connection::open_in_memory()
            .map_err(|error| sqlite_error("open sqlite database", error))?;
        Self::from_connection(connection)
    }

    /// Reads the schema version recorded in the database.
    pub fn schema_version(&self) -> CoreResult<u32> {
        let version: i64 = self
            .connection
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .map_err(|error| sqlite_error("read schema version", error))?;
        u32::try_from(version).map_err(|_| {
            CoreError::new(
                ErrorCode::Database,
                format!("stored schema version {version} is out of range"),
            )
            .with_stage("storage.sqlite")
        })
    }

    /// Writes a consistent SQLite snapshot to a new file. The connection must
    /// not be inside an active transaction; `VACUUM INTO` produces the backup
    /// without mutating the live database.
    pub fn snapshot_to(&self, path: impl AsRef<Path>) -> CoreResult<()> {
        let path = path.as_ref();
        if path.as_os_str().is_empty() {
            return Err(
                CoreError::invalid_input("sqlite snapshot path must not be empty")
                    .with_stage("storage.sqlite"),
            );
        }
        if path.exists() {
            return Err(CoreError::new(
                ErrorCode::AlreadyExists,
                format!(
                    "sqlite snapshot destination already exists: {}",
                    path.display()
                ),
            )
            .with_stage("storage.sqlite"));
        }
        if !self.connection.is_autocommit() {
            return Err(CoreError::new(
                ErrorCode::ValidationFailed,
                "sqlite snapshot requires no active transaction",
            )
            .with_stage("storage.sqlite"));
        }
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|error| {
                    CoreError::new(
                        ErrorCode::Io,
                        format!(
                            "failed to create sqlite snapshot directory {}: {error}",
                            parent.display()
                        ),
                    )
                    .with_stage("storage.sqlite")
                })?;
            }
        }
        self.connection
            .execute(
                "VACUUM INTO ?1",
                params![path.to_string_lossy().to_string()],
            )
            .map_err(|error| sqlite_error("write sqlite snapshot", error))?;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|error| {
                CoreError::new(
                    ErrorCode::Io,
                    format!("failed to open sqlite snapshot {}: {error}", path.display()),
                )
                .with_stage("storage.sqlite")
            })?;
        file.sync_all().map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!(
                    "failed to flush sqlite snapshot {}: {error}",
                    path.display()
                ),
            )
            .with_stage("storage.sqlite")
        })?;
        Ok(())
    }

    fn from_connection(connection: Connection) -> CoreResult<Self> {
        configure_connection(&connection)?;
        let mut unit_of_work = Self { connection };
        migrate(&mut unit_of_work.connection)?;
        Ok(unit_of_work)
    }
}

impl UnitOfWork for SqliteUnitOfWork {
    fn transaction(
        &mut self,
        operation: &mut dyn FnMut(&mut dyn Repositories) -> CoreResult<()>,
    ) -> CoreResult<()> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| sqlite_error("begin transaction", error))?;
        let outcome = {
            let mut repositories = SqliteRepositories::new(&transaction);
            operation(&mut repositories)
        };
        match outcome {
            Ok(()) => transaction
                .commit()
                .map_err(|error| sqlite_error("commit transaction", error)),
            Err(error) => match transaction.rollback() {
                Ok(()) => Err(error),
                Err(rollback_error) => Err(CoreError::new(
                    ErrorCode::Database,
                    format!(
                        "transaction failed and rollback also failed: operation error: {error}; rollback error: {rollback_error}"
                    ),
                )
                .with_stage("storage.sqlite")),
            },
        }
    }
}

fn configure_connection(connection: &Connection) -> CoreResult<()> {
    connection
        .busy_timeout(SQLITE_BUSY_TIMEOUT)
        .map_err(|error| sqlite_error("configure sqlite busy timeout", error))?;
    connection
        .execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;",
        )
        .map_err(|error| sqlite_error("configure sqlite pragmas", error))?;
    Ok(())
}

fn migrate(connection: &mut Connection) -> CoreResult<()> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| sqlite_error("begin schema migration", error))?;
    transaction
        .execute_batch(crate::schema::SCHEMA_MIGRATIONS_DDL)
        .map_err(|error| sqlite_error("create schema migrations table", error))?;

    let applied_versions = read_applied_versions(&transaction)?;
    let current_version = applied_versions.last().copied().unwrap_or(0);
    let supported_version = i64::from(SCHEMA_VERSION);
    if current_version > supported_version {
        return Err(CoreError::new(
            ErrorCode::UnsupportedSchemaVersion,
            format!(
                "database schema version {current_version} is newer than supported version {supported_version}"
            ),
        )
        .with_stage("storage.sqlite"));
    }
    let mut migrated_from = current_version;
    if migrated_from == 21 && supported_version >= 22 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V21_TO_V22_SQL)
            .map_err(|error| sqlite_error("apply v21 to v22 segment cache migration", error))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![22_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 22;
    }
    if migrated_from == 22 && supported_version >= 23 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V22_TO_V23_SQL)
            .map_err(|error| sqlite_error("apply v22 to v23 pack document migration", error))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![23_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 23;
    }
    if migrated_from == 23 && supported_version >= 24 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V23_TO_V24_SQL)
            .map_err(|error| sqlite_error("apply v23 to v24 revision pin migration", error))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![24_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 24;
    }
    if migrated_from == 24 && supported_version >= 25 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V24_TO_V25_SQL)
            .map_err(|error| sqlite_error("apply v24 to v25 pack lifecycle migration", error))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![25_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 25;
    }
    if migrated_from == 25 && supported_version >= 26 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V25_TO_V26_SQL)
            .map_err(|error| sqlite_error("apply v25 to v26 host skill migration", error))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![26_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 26;
    }
    if migrated_from == 26 && supported_version >= 27 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V26_TO_V27_SQL)
            .map_err(|error| sqlite_error("apply v26 to v27 settings migration", error))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![27_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 27;
    }
    if migrated_from == 27 && supported_version >= 28 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V27_TO_V28_SQL)
            .map_err(|error| sqlite_error("apply v27 to v28 analysis artifact migration", error))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![28_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 28;
    }
    if migrated_from == 28 && supported_version >= 29 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V28_TO_V29_SQL)
            .map_err(|error| sqlite_error("apply v28 to v29 chunk checkpoint migration", error))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![29_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 29;
    }
    if migrated_from == 29 && supported_version >= 30 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V29_TO_V30_SQL)
            .map_err(|error| sqlite_error("apply v29 to v30 delivery profile migration", error))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![30_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 30;
    }
    if migrated_from == 30 && supported_version >= 31 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V30_TO_V31_SQL)
            .map_err(|error| sqlite_error("apply v30 to v31 agent run migration", error))?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![31_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 31;
    }
    if migrated_from == 31 && supported_version >= 32 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V31_TO_V32_SQL)
            .map_err(|error| {
                sqlite_error("apply v31 to v32 knowledge trust tier migration", error)
            })?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![32_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 32;
    }
    if migrated_from == 32 && supported_version >= 33 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V32_TO_V33_SQL)
            .map_err(|error| {
                sqlite_error("apply v32 to v33 recipe pack document migration", error)
            })?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![33_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 33;
    }
    if migrated_from == 33 && supported_version >= 34 {
        transaction
            .execute_batch(crate::schema::MIGRATION_V33_TO_V34_SQL)
            .map_err(|error| {
                sqlite_error(
                    "apply v33 to v34 proposal recipe provenance migration",
                    error,
                )
            })?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                params![34_i64, unix_time_ms()],
            )
            .map_err(|error| sqlite_error("record schema migration", error))?;
        migrated_from = 34;
    }
    if migrated_from != 0 && migrated_from != supported_version {
        return Err(CoreError::new(
            ErrorCode::UnsupportedSchemaVersion,
            format!(
                "database schema version {current_version} requires offline migration to the active version {supported_version}"
            ),
        )
        .with_stage("storage.sqlite"));
    }

    if current_version == 0 {
        for migration in crate::schema::MIGRATIONS {
            let version = i64::from(migration.version);
            transaction
                .execute_batch(migration.sql)
                .map_err(|error| sqlite_error("apply baseline schema", error))?;
            transaction
                .execute(
                    "INSERT INTO schema_migrations (version, applied_at_ms) VALUES (?1, ?2)",
                    params![version, unix_time_ms()],
                )
                .map_err(|error| sqlite_error("record schema migration", error))?;
        }
    }

    let recorded_version: i64 = transaction
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(|error| sqlite_error("verify schema version", error))?;
    if recorded_version != supported_version {
        return Err(CoreError::new(
            ErrorCode::Database,
            format!(
                "schema migrations ended at version {recorded_version}, expected {supported_version}"
            ),
        )
        .with_stage("storage.sqlite"));
    }

    transaction
        .commit()
        .map_err(|error| sqlite_error("commit schema migration", error))?;
    Ok(())
}

fn read_applied_versions(transaction: &rusqlite::Transaction<'_>) -> CoreResult<Vec<i64>> {
    let mut statement = transaction
        .prepare("SELECT version FROM schema_migrations ORDER BY version")
        .map_err(|error| sqlite_error("read schema migrations", error))?;
    let rows = statement
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(|error| sqlite_error("read schema migrations", error))?;
    let mut versions = Vec::new();
    for row in rows {
        versions.push(row.map_err(|error| sqlite_error("read schema migration", error))?);
    }
    Ok(versions)
}

fn unix_time_ms() -> i64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    i64::try_from(millis).unwrap_or(i64::MAX)
}
