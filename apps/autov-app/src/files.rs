use autov_contracts::capability::{FileSource, FontResource};
use autov_contracts::content::ContentHash;
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;

pub fn sha256_file(path: &str) -> CoreResult<(ContentHash, u64)> {
    let mut file = File::open(path).map_err(|error| {
        CoreError::new(
            ErrorCode::Io,
            format!("could not open file {path}: {error}"),
        )
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    let mut byte_len = 0_u64;
    loop {
        let read = file.read(&mut buffer).map_err(|error| {
            CoreError::new(
                ErrorCode::Io,
                format!("could not read file {path}: {error}"),
            )
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        byte_len = byte_len.saturating_add(read as u64);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    Ok((ContentHash::new(hex)?, byte_len))
}

pub fn file_source(path: &str) -> CoreResult<FileSource> {
    let (content_hash, byte_len) = sha256_file(path)?;
    Ok(FileSource {
        path: path.to_owned(),
        content_hash,
        byte_len,
    })
}

pub fn font_resource(family: &str, path: &str) -> CoreResult<FontResource> {
    if family.trim().is_empty() {
        return Err(CoreError::validation("font family must not be empty"));
    }
    let (sha256, _) = sha256_file(path)?;
    Ok(FontResource {
        family: family.to_owned(),
        path: path.to_owned(),
        sha256,
    })
}
