//! Minimal Windows Job Object wrapper for the G06 process-tree slice.
//!
//! A job created with `kill_on_close` is the experiment analogue of the Core
//! Host's worker lifecycle boundary: closing the only job handle terminates
//! every process still assigned to the job, including grandchildren. This
//! module is Windows-only and uses `windows-sys` directly; it is not a sandbox.

use std::fmt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::process::Child;
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_INVALID_PARAMETER, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::SYNCHRONIZE;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
};

#[derive(Debug)]
pub enum ProcessError {
    Windows { operation: &'static str, code: u32 },
    InvalidInput(&'static str),
}

impl ProcessError {
    fn last(operation: &'static str) -> Self {
        // SAFETY: GetLastError reads the calling thread's last-error value and
        // has no preconditions. Callers invoke it immediately after a failed
        // Win32 operation.
        let code = unsafe { GetLastError() };
        Self::Windows { operation, code }
    }
}

impl fmt::Display for ProcessError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Windows { operation, code } => {
                write!(formatter, "{operation} failed with Win32 error {code}")
            }
            Self::InvalidInput(field) => write!(formatter, "invalid input: {field}"),
        }
    }
}

impl std::error::Error for ProcessError {}

/// Owns a Windows Job Object handle. Closing the handle terminates all
/// processes in the job when the job was created with `kill_on_close`.
#[derive(Debug)]
pub struct JobObject {
    handle: OwnedHandle,
}

impl JobObject {
    pub fn new(kill_on_close: bool) -> Result<Self, ProcessError> {
        // SAFETY: Both pointers may be null for the default security
        // attributes and an unnamed job object. The returned handle is
        // checked for null before ownership is taken.
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if raw.is_null() {
            return Err(ProcessError::last("CreateJobObjectW"));
        }
        // SAFETY: `raw` is a non-null handle just returned by
        // CreateJobObjectW and is not owned elsewhere. OwnedHandle takes
        // ownership and closes it on drop.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };
        let job = Self { handle };
        if kill_on_close {
            job.set_kill_on_close()?;
        }
        Ok(job)
    }

    fn set_kill_on_close(&self) -> Result<(), ProcessError> {
        let mut information = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        information.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `self.handle` is a live owned job handle; `information` is a
        // valid, initialized structure whose pointer is valid for this call,
        // and the supplied length matches its size.
        let ok = unsafe {
            SetInformationJobObject(
                self.handle.as_raw_handle() as HANDLE,
                JobObjectExtendedLimitInformation,
                (&information as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            return Err(ProcessError::last("SetInformationJobObject"));
        }
        Ok(())
    }

    /// Assigns an already-running process to this job. Children created later
    /// by that process inherit the job membership.
    pub fn assign_process(&self, process: &Child) -> Result<(), ProcessError> {
        // SAFETY: `self.handle` is a live job handle and `process` is a live
        // Child whose raw handle remains valid for the duration of the call.
        let ok = unsafe {
            AssignProcessToJobObject(
                self.handle.as_raw_handle() as HANDLE,
                process.as_raw_handle() as HANDLE,
            )
        };
        if ok == 0 {
            return Err(ProcessError::last("AssignProcessToJobObject"));
        }
        Ok(())
    }

    /// Terminates every process currently in the job with `exit_code`.
    pub fn terminate(&self, exit_code: u32) -> Result<(), ProcessError> {
        // SAFETY: `self.handle` is a live owned job handle; the call takes no
        // pointers.
        let ok = unsafe { TerminateJobObject(self.handle.as_raw_handle() as HANDLE, exit_code) };
        if ok == 0 {
            return Err(ProcessError::last("TerminateJobObject"));
        }
        Ok(())
    }
}

/// Waits up to `timeout` for a process to exit. Returns `true` when the
/// process is gone (including when it never existed), `false` on timeout.
pub fn wait_for_process_exit(pid: u32, timeout: Duration) -> Result<bool, ProcessError> {
    // SAFETY: OpenProcess has no pointer preconditions. A null result is
    // checked below; the returned handle is owned by this function.
    let raw = unsafe { OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        // SAFETY: Reads the thread-local last-error value immediately after
        // the failed OpenProcess call.
        let code = unsafe { GetLastError() };
        if code == ERROR_INVALID_PARAMETER {
            return Ok(true);
        }
        return Err(ProcessError::Windows {
            operation: "OpenProcess",
            code,
        });
    }
    // SAFETY: `raw` is a non-null handle just returned by OpenProcess, is not
    // owned elsewhere, and OwnedHandle takes ownership of it.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };
    let timeout_ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: `handle` is a valid owned handle opened with SYNCHRONIZE; the
    // call takes no pointers.
    let result = unsafe { WaitForSingleObject(handle.as_raw_handle() as HANDLE, timeout_ms) };
    match result {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_TIMEOUT => Ok(false),
        _ => Err(ProcessError::last("WaitForSingleObject")),
    }
}

pub fn process_is_running(pid: u32) -> Result<bool, ProcessError> {
    wait_for_process_exit(pid, Duration::ZERO).map(|exited| !exited)
}
