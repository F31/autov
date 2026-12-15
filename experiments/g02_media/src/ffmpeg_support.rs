//! Process and temporary-directory helpers shared by G02 FFmpeg probes.
//! This module is experiment-only infrastructure.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

pub fn os(value: impl AsRef<OsStr>) -> OsString {
    value.as_ref().to_os_string()
}

pub fn ffmpeg_program() -> OsString {
    env::var_os("AUTOV_FFMPEG").unwrap_or_else(|| OsString::from("ffmpeg"))
}

pub fn ffprobe_program() -> OsString {
    if let Some(explicit) = env::var_os("AUTOV_FFPROBE") {
        return explicit;
    }

    let ffmpeg = ffmpeg_program();
    let path = Path::new(&ffmpeg);
    if !path.is_file() {
        return OsString::from("ffprobe");
    }

    let is_exe = path
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    let probe_name = if is_exe { "ffprobe.exe" } else { "ffprobe" };
    path.with_file_name(probe_name).into_os_string()
}

pub fn run(program: &OsStr, args: &[OsString]) -> Result<Output, Box<dyn std::error::Error>> {
    let output = Command::new(program).args(args).output()?;
    if !output.status.success() {
        return Err(format!(
            "command failed ({program:?}): {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(output)
}

pub fn decode_video_rgb(
    ffmpeg: &OsStr,
    input: &Path,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let args = vec![
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-i"),
        os(input),
        os("-an"),
        os("-fps_mode"),
        os("passthrough"),
        os("-f"),
        os("rawvideo"),
        os("-pix_fmt"),
        os("rgb24"),
        os("pipe:1"),
    ];
    Ok(run(ffmpeg, &args)?.stdout)
}

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(label: &str) -> io::Result<Self> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "autov-g02-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
