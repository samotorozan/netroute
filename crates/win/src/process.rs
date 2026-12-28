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
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::IsUserAnAdmin;
use windows::core::HSTRING;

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

/// Start type of an installed Windows service (2 = automatic), readable without elevation.
/// None when it is not installed or is marked for deletion.
pub fn service_start_type(name: &str) -> Option<u32> {
    let key = HSTRING::from(format!("SYSTEM\\CurrentControlSet\\Services\\{name}"));
    let read = |value: &str| {
        let mut data = 0u32;
        let mut len = size_of::<u32>() as u32;
        // SAFETY: `data` and `len` are valid for the DWORD requested.
        let rc = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                &key,
                &HSTRING::from(value),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut data).cast()),
                Some(&mut len),
            )
        };
        (rc.0 == 0).then_some(data)
    };
    if read("DeleteFlag").is_some_and(|f| f != 0) {
        return None;
    }
    read("Start")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_service_start_types() {
        assert_eq!(service_start_type("EventLog"), Some(2));
        assert_eq!(service_start_type("NetRouteNoSuchService"), None);
    }
}
