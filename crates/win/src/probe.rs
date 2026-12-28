//! Measurements: ICMP ping from a given adapter, running process names.

use std::collections::HashSet;
use std::net::Ipv4Addr;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::NetworkManagement::IpHelper::{
    ICMP_ECHO_REPLY, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho2Ex,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

const IP_SUCCESS: u32 = 0;

/// An ICMP handle, reusable for many pings.
pub struct Pinger(HANDLE);

// SAFETY: ICMP handles may be used from any thread.
unsafe impl Send for Pinger {}

impl Pinger {
    pub fn new() -> Option<Self> {
        // SAFETY: no arguments; the handle is owned by the returned value.
        unsafe { IcmpCreateFile() }.ok().map(Self)
    }

    /// Round-trip time in ms, sending from `source` (which picks the adapter under
    /// Windows' strong host model). None on timeout or error.
    pub fn ping(&self, source: Ipv4Addr, dest: Ipv4Addr, timeout_ms: u32) -> Option<u32> {
        let payload = *b"netroute-ping-32-bytes-payload!!";
        // Reply needs room for the header, payload and 8 bytes for an ICMP error.
        let mut reply = vec![0u8; size_of::<ICMP_ECHO_REPLY>() + payload.len() + 8 + 16];
        // SAFETY: buffers are valid for the sizes given; synchronous call (no event/APC).
        let n = unsafe {
            IcmpSendEcho2Ex(
                self.0,
                None,
                None,
                None,
                u32::from(source).to_be(),
                u32::from(dest).to_be(),
                payload.as_ptr().cast(),
                payload.len() as u16,
                None,
                reply.as_mut_ptr().cast(),
                reply.len() as u32,
                timeout_ms,
            )
        };
        if n == 0 {
            return None;
        }
        // SAFETY: on success the buffer starts with an ICMP_ECHO_REPLY; read unaligned.
        let r: ICMP_ECHO_REPLY = unsafe { std::ptr::read_unaligned(reply.as_ptr().cast()) };
        (r.Status == IP_SUCCESS).then_some(r.RoundTripTime)
    }
}

impl Drop for Pinger {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        let _ = unsafe { IcmpCloseHandle(self.0) };
    }
}

/// (process id, lowercase file name) of all running processes.
fn processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    // SAFETY: snapshot handle is closed below; PROCESSENTRY32W has dwSize set as required.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase();
            out.push((e.th32ProcessID, name));
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// Lowercase file names of all running processes, e.g. `discord.exe`.
pub fn running_exes() -> HashSet<String> {
    processes().into_iter().map(|(_, name)| name).collect()
}

/// True when a process other than this one has the lowercase file name `exe`.
pub fn another_is_running(exe: &str) -> bool {
    let me = std::process::id();
    processes()
        .iter()
        .any(|(pid, name)| *pid != me && name == exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_own_process() {
        let me = std::env::current_exe().expect("exe");
        let name = me
            .file_name()
            .expect("name")
            .to_string_lossy()
            .to_lowercase();
        assert!(running_exes().contains(&name));
        assert!(!another_is_running(&name));
        assert!(another_is_running("svchost.exe"));
    }

    #[test]
    fn loopback_ping_answers() {
        let p = Pinger::new().expect("icmp handle");
        let lo = Ipv4Addr::LOCALHOST;
        assert!(p.ping(lo, lo, 1000).is_some());
    }
}
