//! Process-tree ownership primitive for Worker supervision.
//!
//! On Windows this wraps a Job Object with kill-on-close and explicit
//! termination. It is a lifecycle/resource boundary, not a filesystem or
//! network sandbox. Other platforms expose a no-op job object; callers still
//! terminate the root child directly.

use autov_contracts::error::{CoreError, CoreResult, ErrorCode};

#[cfg(windows)]
mod platform {
    use super::*;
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
    pub struct ProcessJob {
        handle: OwnedHandle,
    }

    fn last_error(operation: &str) -> CoreError {
        // SAFETY: GetLastError reads the calling thread's last-error value and
        // has no preconditions. It is called immediately after a failed Win32
        // operation.
        let code = unsafe { GetLastError() };
        CoreError::new(
            ErrorCode::WorkerFailed,
            format!("{operation} failed with Win32 error {code}"),
        )
    }

    impl ProcessJob {
        pub fn new() -> CoreResult<Self> {
            // SAFETY: Both pointers may be null for the default security
            // attributes and an unnamed job object. The returned handle is
            // checked before ownership is taken.
            let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if raw.is_null() {
                return Err(last_error("CreateJobObjectW"));
            }
            // SAFETY: `raw` is a non-null handle just returned by
            // CreateJobObjectW and is not owned elsewhere.
            let handle = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };
            let job = Self { handle };
            let mut information = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            information.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: The job handle is live, the information pointer is valid
            // for this call, and its size matches the supplied length.
            let ok = unsafe {
                SetInformationJobObject(
                    job.handle.as_raw_handle() as HANDLE,
                    JobObjectExtendedLimitInformation,
                    (&information as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                return Err(last_error("SetInformationJobObject"));
            }
            Ok(job)
        }

        pub fn assign(&self, child: &Child) -> CoreResult<()> {
            // SAFETY: Both handles are live for the duration of the call.
            let ok = unsafe {
                AssignProcessToJobObject(
                    self.handle.as_raw_handle() as HANDLE,
                    child.as_raw_handle() as HANDLE,
                )
            };
            if ok == 0 {
                return Err(last_error("AssignProcessToJobObject"));
            }
            Ok(())
        }

        pub fn terminate(&self, exit_code: u32) -> CoreResult<()> {
            // SAFETY: The job handle is live; this call takes no pointers.
            let ok =
                unsafe { TerminateJobObject(self.handle.as_raw_handle() as HANDLE, exit_code) };
            if ok == 0 {
                return Err(last_error("TerminateJobObject"));
            }
            Ok(())
        }
    }

    pub fn wait_for_process_exit(pid: u32, timeout: Duration) -> CoreResult<bool> {
        // SAFETY: OpenProcess has no pointer preconditions; a null result is
        // checked below and the returned handle is owned here.
        let raw = unsafe { OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if raw.is_null() {
            // SAFETY: Reads the calling thread's last-error value immediately
            // after the failed OpenProcess call.
            let code = unsafe { GetLastError() };
            if code == ERROR_INVALID_PARAMETER {
                return Ok(true);
            }
            return Err(CoreError::new(
                ErrorCode::WorkerFailed,
                format!("OpenProcess failed with Win32 error {code}"),
            ));
        }
        // SAFETY: `raw` is a non-null handle just returned by OpenProcess and
        // is not owned elsewhere.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };
        let timeout_ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: `handle` is a live owned handle opened with SYNCHRONIZE; the
        // call takes no pointers.
        let result = unsafe { WaitForSingleObject(handle.as_raw_handle() as HANDLE, timeout_ms) };
        match result {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => {
                // SAFETY: Immediate last-error read after a failed wait.
                let code = unsafe { GetLastError() };
                Err(CoreError::new(
                    ErrorCode::WorkerFailed,
                    format!("WaitForSingleObject failed with Win32 error {code}"),
                ))
            }
        }
    }

    pub fn process_is_running(pid: u32) -> CoreResult<bool> {
        wait_for_process_exit(pid, Duration::ZERO).map(|exited| !exited)
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    use std::process::Child;

    #[derive(Debug, Default)]
    pub struct ProcessJob;

    impl ProcessJob {
        pub fn new() -> CoreResult<Self> {
            Ok(Self)
        }

        pub fn assign(&self, _child: &Child) -> CoreResult<()> {
            Ok(())
        }

        pub fn terminate(&self, _exit_code: u32) -> CoreResult<()> {
            Err(CoreError::new(
                ErrorCode::UnsupportedOperation,
                "process-tree termination is only implemented on Windows",
            ))
        }
    }

    pub fn wait_for_process_exit(_pid: u32, _timeout: std::time::Duration) -> CoreResult<bool> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "process liveness queries are only implemented on Windows",
        ))
    }

    pub fn process_is_running(_pid: u32) -> CoreResult<bool> {
        Err(CoreError::new(
            ErrorCode::UnsupportedOperation,
            "process liveness queries are only implemented on Windows",
        ))
    }
}

pub use platform::{process_is_running, wait_for_process_exit, ProcessJob};
