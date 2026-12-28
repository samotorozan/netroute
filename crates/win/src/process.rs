//! Child process lifetime and small system helpers.

use crate::WinError;
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::IsUserAnAdmin;

/// A job object that kills every process in it when the job handle closes,
/// including when this process dies abruptly. Keeps sing-box (and its TUN)
/// from outliving NetRoute.
pub struct KillOnCloseJob(HANDLE);

// SAFETY: a job handle can be used from any thread.
unsafe impl Send for KillOnCloseJob {}

impl KillOnCloseJob {
    pub fn new() -> Result<Self, WinError> {
        // SAFETY: plain Win32 calls; the handle is owned by the returned value.
        unsafe {
            let job = CreateJobObjectW(None, None).map_err(|e| WinError::Api {
                call: "CreateJobObjectW",
                code: e.code().0 as u32,
            })?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .map_err(|e| {
                let _ = CloseHandle(job);
                WinError::Api {
                    call: "SetInformationJobObject",
                    code: e.code().0 as u32,
                }
            })?;
            Ok(Self(job))
        }
    }

    pub fn assign(&self, child: &Child) -> Result<(), WinError> {
        // SAFETY: the child's handle is valid while `child` lives.
        unsafe { AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle())) }.map_err(|e| {
            WinError::Api {
                call: "AssignProcessToJobObject",
                code: e.code().0 as u32,
            }
        })
    }
}

impl Drop for KillOnCloseJob {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// True when running elevated (needed for TUN and routes).
pub fn is_admin() -> bool {
    // SAFETY: no arguments, no side effects.
    unsafe { IsUserAnAdmin() }.as_bool()
}

/// Local date and time: (`YYYY-MM-DD`, `HH:MM:SS`).
pub fn local_now() -> (String, String) {
    // SAFETY: no arguments; returns a SYSTEMTIME by value.
    let t = unsafe { GetLocalTime() };
    (
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay),
        format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond),
    )
}
