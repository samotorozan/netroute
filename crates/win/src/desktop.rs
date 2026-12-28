//! User-session helpers for the app: windowed programs and elevated launch.

use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, HANDLE, HWND, LPARAM, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId,
    IsWindowVisible, SW_HIDE,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WindowedApp {
    /// File name, e.g. `Discord.exe`.
    pub exe: String,
    /// Product description from the file's version info, or the file name without `.exe`.
    pub name: String,
    pub path: String,
}

/// Programs that have a visible top-level window, one entry per executable, sorted by name.
pub fn windowed_apps() -> Vec<WindowedApp> {
    let mut pids: Vec<u32> = Vec::new();
    unsafe extern "system" fn collect(hwnd: HWND, lp: LPARAM) -> BOOL {
        // SAFETY: lp is the &mut Vec<u32> passed below, alive for the EnumWindows call.
        let pids = unsafe { &mut *(lp.0 as *mut Vec<u32>) };
        // SAFETY: hwnd comes from EnumWindows.
        unsafe {
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            if IsWindowVisible(hwnd).as_bool() && !owned && GetWindowTextLengthW(hwnd) > 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                pids.push(pid);
            }
        }
        true.into()
    }
    // SAFETY: the callback only touches `pids` through the LPARAM.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut pids as isize)) };

    let me = std::process::id();
    let mut by_exe: BTreeMap<String, WindowedApp> = BTreeMap::new();
    for pid in pids.into_iter().filter(|&p| p != me) {
        let Some(path) = process_path(pid) else {
            continue;
        };
        let Some(exe) = Path::new(&path)
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
        else {
            continue;
        };
        let key = exe.to_lowercase();
        if matches!(
            key.as_str(),
            "explorer.exe" | "applicationframehost.exe" | "textinputhost.exe"
        ) {
            continue;
        }
        by_exe.entry(key).or_insert_with(|| WindowedApp {
            name: file_description(&path)
                .unwrap_or_else(|| exe.trim_end_matches(".exe").to_owned()),
            exe,
            path,
        });
    }
    let mut out: Vec<WindowedApp> = by_exe.into_values().collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

fn process_path(pid: u32) -> Option<String> {
    // SAFETY: handle closed below; buffer length passed in/out.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(h);
        r.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// `FileDescription` from the version resource (e.g. "Discord").
pub fn file_description(path: &str) -> Option<String> {
    let wpath = HSTRING::from(path);
    // SAFETY: buffers are sized by GetFileVersionInfoSizeW; VerQueryValueW returns
    // pointers into `data`, which outlives their use.
    unsafe {
        let size = GetFileVersionInfoSizeW(&wpath, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&wpath, None, size, data.as_mut_ptr().cast()).ok()?;

        // First language/codepage pair.
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(
            data.as_ptr().cast(),
            w!("\\VarFileInfo\\Translation"),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            || len < 4
        {
            return None;
        }
        let pair = std::slice::from_raw_parts(ptr.cast::<u16>(), 2);
        let key = HSTRING::from(format!(
            "\\StringFileInfo\\{:04x}{:04x}\\FileDescription",
            pair[0], pair[1]
        ));
        if !VerQueryValueW(data.as_ptr().cast(), &key, &mut ptr, &mut len).as_bool() || len == 0 {
            return None;
        }
        let text = std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize);
        let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        let s = String::from_utf16_lossy(&text[..end]).trim().to_owned();
        (!s.is_empty()).then_some(s)
    }
}

/// A process started with administrator rights.
pub struct Elevated(HANDLE);

impl Elevated {
    /// Waits up to `timeout` for the process to end. None while it is still running.
    pub fn exit_code(&self, timeout: Duration) -> Option<u32> {
        let mut code = 0;
        // SAFETY: we own the handle; `code` is valid for the call.
        unsafe {
            if WaitForSingleObject(self.0, timeout.as_millis() as u32) != WAIT_OBJECT_0 {
                return None;
            }
            GetExitCodeProcess(self.0, &mut code).ok()?;
        }
        Some(code)
    }
}

impl Drop for Elevated {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Starts `exe args` elevated (UAC prompt) with a hidden window. Returns once launched,
/// or [`crate::WinError::Cancelled`] when the user refuses.
pub fn run_elevated_hidden(exe: &Path, args: &str) -> Result<Elevated, crate::WinError> {
    let file = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(args);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: all strings outlive the call; the process handle is owned by the result.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| {
        if e.code() == ERROR_CANCELLED.to_hresult() {
            crate::WinError::Cancelled
        } else {
            crate::WinError::Api {
                call: "ShellExecuteExW",
                code: e.code().0 as u32,
            }
        }
    })?;
    Ok(Elevated(info.hProcess))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_description_of_a_system_file() {
        let notepad = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())
            + "\\System32\\notepad.exe";
        if Path::new(&notepad).exists() {
            assert!(file_description(&notepad).is_some());
        }
    }

    #[test]
    fn windowed_apps_does_not_crash_and_has_no_duplicates() {
        let apps = windowed_apps();
        let mut exes: Vec<String> = apps.iter().map(|a| a.exe.to_lowercase()).collect();
        exes.dedup();
        assert_eq!(exes.len(), apps.len());
    }
}
