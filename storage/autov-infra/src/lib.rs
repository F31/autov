//! Infrastructure implementations. Business rules stay in `autov-core`.
//!
//! This crate implements the storage ports declared by `autov-contracts`
//! without duplicating component state ownership:
//!
//! * [`SqliteUnitOfWork`] owns one SQLite connection, applies versioned schema
//!   migrations on open, and runs one real `BEGIN IMMEDIATE` transaction per
//!   use case. Repositories borrow that transaction and cannot commit or open
//!   another connection.
//! * [`FileBlobStore`] is the content-addressed managed Blob store on the local
//!   filesystem. Writes go through staging, SHA-256 hashing, an atomic publish
//!   and an explicit startup recovery pass; it never invents Artifact or GC
//!   policy.

pub mod backup;
pub mod blob;
mod error;
pub mod offline_migration;
mod schema;
pub mod sqlite;

pub use backup::{
    backup_workspace, restore_workspace, WorkspaceBackupReport, WorkspaceRestoreReport,
};
pub use blob::{
    BlobBackupReport, BlobRecoveryReport, BlobRestoreReport, BlobState, FileBlobStore,
    JOURNAL_DIR_NAME, QUARANTINE_DIR_NAME, STAGING_DIR_NAME,
};
pub use offline_migration::{migrate_v15_offline, OfflineMigrationReport};
pub use schema::SCHEMA_VERSION;
pub use sqlite::{SqliteRepositories, SqliteUnitOfWork};
