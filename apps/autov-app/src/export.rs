//! External delivery export. Managed blobs remain the content authority; the
//! target path is a user-controlled copy outside the `.autov` managed area.

use autov_contracts::canonical::sha256_hex;
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ids::{ArtifactId, ExportId, JobId};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf, MAIN_SEPARATOR};
use std::sync::atomic::{AtomicU64, Ordering};

const EXPORT_STAGE: &str = "delivery.export";
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static RECEIPT_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedExportTarget {
    pub path: PathBuf,
    pub existed: bool,
}

pub fn resolve_target(
    workspace_root: &Path,
    target: &str,
    overwrite: bool,
) -> CoreResult<ResolvedExportTarget> {
    if target.trim().is_empty() {
        return Err(CoreError::validation(
            "export target path must not be empty",
        ));
    }
    let target = Path::new(target);
    if !target.is_absolute() {
        return Err(CoreError::validation("export target path must be absolute"));
    }
    let file_name = target
        .file_name()
        .ok_or_else(|| CoreError::validation("export target must name a file"))?;
    let parent = target
        .parent()
        .ok_or_else(|| CoreError::validation("export target must have a parent directory"))?;
    let parent = parent
        .canonicalize()
        .map_err(|error| io_error("resolve export target directory", parent, error))?;
    if !parent.is_dir() {
        return Err(CoreError::validation(
            "export target parent must be an existing directory",
        ));
    }
    let resolved = parent.join(file_name);
    let managed = workspace_root
        .join(".autov")
        .canonicalize()
        .map_err(|error| io_error("resolve managed workspace directory", workspace_root, error))?;
    if resolved.starts_with(&managed) {
        return Err(CoreError::validation(
            "external export target must be outside the managed .autov area",
        ));
    }
    let existed = match fs::symlink_metadata(&resolved) {
        Ok(metadata) => {
            if !metadata.file_type().is_file() {
                return Err(CoreError::validation(
                    "export target must be a regular file",
                ));
            }
            if !overwrite {
                return Err(CoreError::authorization_required(
                    "overwriting an existing export target requires explicit trusted confirmation",
                ));
            }
            true
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(io_error("inspect export target", &resolved, error)),
    };
    Ok(ResolvedExportTarget {
        path: resolved,
        existed,
    })
}

pub fn write_verified_blob(
    blob_path: &Path,
    target: &ResolvedExportTarget,
    expected_hash: &ContentHash,
    expected_len: u64,
    overwrite: bool,
) -> CoreResult<()> {
    let parent = target
        .path
        .parent()
        .ok_or_else(|| CoreError::validation("export target must have a parent directory"))?;
    let (temp_path, mut temp) = create_temp_file(parent)?;
    let result = (|| -> CoreResult<()> {
        let mut source = File::open(blob_path)
            .map_err(|error| io_error("open source blob for export", blob_path, error))?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0_u8; 64 * 1024];
        let mut total = 0_u64;
        loop {
            let read = source
                .read(&mut buffer)
                .map_err(|error| io_error("read source blob for export", blob_path, error))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            temp.write_all(&buffer[..read])
                .map_err(|error| io_error("write export temporary file", &temp_path, error))?;
            total = total
                .checked_add(u64::try_from(read).unwrap_or(u64::MAX))
                .ok_or_else(|| CoreError::new(ErrorCode::Io, "export byte count overflow"))?;
        }
        if total != expected_len {
            return Err(CoreError::new(
                ErrorCode::BlobCorrupt,
                format!("source blob length {total} does not match artifact length {expected_len}"),
            ));
        }
        let mut digest = String::with_capacity(64);
        for byte in hasher.finalize() {
            digest.push_str(&format!("{byte:02x}"));
        }
        let actual_hash = ContentHash::new(digest)?;
        if actual_hash != *expected_hash {
            return Err(CoreError::new(
                ErrorCode::BlobCorrupt,
                "source blob bytes do not match the accepted artifact hash",
            ));
        }
        temp.sync_all()
            .map_err(|error| io_error("sync export temporary file", &temp_path, error))?;
        Ok(())
    })();
    if let Err(error) = result {
        drop(temp);
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }
    drop(temp);
    if let Err(error) = atomic_replace(&temp_path, &target.path, overwrite) {
        let _ = fs::remove_file(&temp_path);
        return Err(io_error("replace export target", &target.path, error));
    }
    Ok(())
}

pub fn redact_path_with_home(path: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home {
        if let Ok(relative) = path.strip_prefix(home) {
            if relative.as_os_str().is_empty() {
                return "~".to_owned();
            }
            return format!("~{MAIN_SEPARATOR}{}", relative.display());
        }
    }
    path.display().to_string()
}

pub fn redact_path(path: &Path) -> String {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    redact_path_with_home(path, home.as_deref())
}

pub fn new_export_id(
    job_id: &JobId,
    artifact_id: &ArtifactId,
    target: &Path,
    now_ms: i64,
) -> CoreResult<ExportId> {
    let sequence = RECEIPT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let raw = format!(
        "{job_id}|{artifact_id}|{}|{now_ms}|{}|{sequence}",
        target.display(),
        std::process::id()
    );
    let digest = sha256_hex(raw.as_bytes());
    ExportId::new(format!("export-{}", &digest[..24]))
}

fn create_temp_file(parent: &Path) -> CoreResult<(PathBuf, File)> {
    for _ in 0..64 {
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(
            ".autov-export-{}-{sequence}.tmp",
            std::process::id()
        ));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(io_error("create export temporary file", &path, error));
            }
        }
    }
    Err(
        CoreError::new(ErrorCode::Io, "could not allocate an export temporary file")
            .with_stage(EXPORT_STAGE),
    )
}

fn io_error(action: &str, path: &Path, error: io::Error) -> CoreError {
    CoreError::new(
        ErrorCode::Io,
        format!("{action} {}: {error}", path.display()),
    )
    .with_stage(EXPORT_STAGE)
}

#[cfg(windows)]
fn atomic_replace(source: &Path, target: &Path, overwrite: bool) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let source: Vec<u16> = source
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let target: Vec<u16> = target
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut flags = MOVEFILE_WRITE_THROUGH;
    if overwrite {
        flags |= MOVEFILE_REPLACE_EXISTING;
    }
    // SAFETY: both pointers reference live, NUL-terminated UTF-16 buffers for
    // the duration of this call. MoveFileExW does not retain the pointers.
    let result = unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), flags) };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn atomic_replace(source: &Path, target: &Path, overwrite: bool) -> io::Result<()> {
    if overwrite {
        fs::rename(source, target)
    } else {
        // A hard link publishes without replacing an existing target; only the
        // temporary name is removed afterward.
        fs::hard_link(source, target)?;
        fs::remove_file(source)
    }
}
