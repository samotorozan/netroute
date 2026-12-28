//! Named pipe server: one thread per connected client.

use crate::{Envelope, Handler, Reply};
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, HLOCAL, INVALID_HANDLE_VALUE, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::core::{HSTRING, w};

/// SYSTEM and Administrators: full access. Interactive users (the person at the PC): read/write.
const PIPE_SDDL: windows::core::PCWSTR = w!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)");

pub struct Server {
    name: String,
    stop: Arc<AtomicBool>,
}

struct SecurityDescriptor(PSECURITY_DESCRIPTOR);

impl SecurityDescriptor {
    fn new() -> std::io::Result<Self> {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: valid SDDL string; Windows allocates `sd`, freed in Drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PIPE_SDDL,
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
        }
        .map_err(std::io::Error::other)?;
        Ok(Self(sd))
    }
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

impl Server {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Accepts clients until [`Server::stop`] is called. Fails if another server owns the pipe.
    pub fn serve(&self, handler: Arc<dyn Handler>) -> std::io::Result<()> {
        let sd = SecurityDescriptor::new()?;
        let mut first = true;
        while !self.stop.load(Ordering::SeqCst) {
            let sa = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd.0.0,
                bInheritHandle: false.into(),
            };
            let mut flags = FILE_FLAGS_AND_ATTRIBUTES(PIPE_ACCESS_DUPLEX.0);
            if first {
                // Refuse to start if someone else already created this pipe name.
                flags |= FILE_FLAG_FIRST_PIPE_INSTANCE;
            }
            // SAFETY: arguments are valid; the handle is owned by the File created below.
            let h = unsafe {
                CreateNamedPipeW(
                    &HSTRING::from(self.name.as_str()),
                    flags,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    PIPE_UNLIMITED_INSTANCES,
                    64 * 1024,
                    64 * 1024,
                    0,
                    Some(&sa),
                )
            };
            if h == INVALID_HANDLE_VALUE {
                return Err(std::io::Error::last_os_error());
            }
            first = false;
            // SAFETY: `h` is a valid pipe handle in blocking mode.
            let connected = unsafe { ConnectNamedPipe(h, None) };
            let ok = connected.is_ok()
                || std::io::Error::last_os_error().raw_os_error()
                    == Some(ERROR_PIPE_CONNECTED.0 as i32);
            if !ok || self.stop.load(Ordering::SeqCst) {
                // SAFETY: we own `h`.
                let _ = unsafe { CloseHandle(h) };
                continue;
            }
            // SAFETY: `h` is a valid, owned handle; File takes ownership and closes it.
            let file = unsafe { File::from_raw_handle(h.0) };
            let handler = handler.clone();
            std::thread::spawn(move || serve_client(file, handler.as_ref()));
        }
        Ok(())
    }

    /// Makes [`Server::serve`] return (it wakes the pending accept with a dummy connection).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = File::options().read(true).write(true).open(&self.name);
    }

    pub fn stopper(&self) -> impl Fn() + Send + Sync + 'static {
        let stop = self.stop.clone();
        let name = self.name.clone();
        move || {
            stop.store(true, Ordering::SeqCst);
            let _ = File::options().read(true).write(true).open(&name);
        }
    }
}

fn serve_client(file: File, handler: &dyn Handler) {
    let Ok(mut writer) = file.try_clone() else {
        return;
    };
    let reader = BufReader::new(file);
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Envelope>(&line) {
            Ok(env) => match handler.handle(env.request) {
                Ok(v) => Reply {
                    id: env.id,
                    result: Some(v),
                    error: None,
                },
                Err(e) => Reply {
                    id: env.id,
                    result: None,
                    error: Some(e),
                },
            },
            Err(e) => Reply {
                id: 0,
                result: None,
                error: Some(format!("bad request: {e}")),
            },
        };
        let Ok(mut text) = serde_json::to_string(&reply) else {
            break;
        };
        text.push('\n');
        if writer.write_all(text.as_bytes()).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Request;
    use crate::client::{Client, ClientError};
    use serde_json::{Value, json};
    use std::sync::Mutex;

    struct Fake(Mutex<Vec<Request>>);
    impl Handler for Fake {
        fn handle(&self, r: Request) -> Result<Value, String> {
            self.0.lock().map_err(|e| e.to_string())?.push(r.clone());
            match r {
                Request::Stop => Err("not allowed in test".into()),
                _ => Ok(json!({ "ok": true })),
            }
        }
    }

    fn pipe_name(tag: &str) -> String {
        format!(r"\\.\pipe\netroute-test-{tag}-{}", std::process::id())
    }

    #[test]
    fn round_trip_and_errors() {
        let name = pipe_name("rt");
        let server = Arc::new(Server::new(&name));
        let fake = Arc::new(Fake(Mutex::new(vec![])));
        let (s, f) = (server.clone(), fake.clone());
        let t = std::thread::spawn(move || s.serve(f));

        let mut c = loop {
            match Client::connect_to(&name) {
                Ok(c) => break c,
                Err(ClientError::NotRunning) => {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                Err(e) => panic!("{e}"),
            }
        };
        assert_eq!(
            c.call(Request::SetEnabled { enabled: false })
                .expect("call"),
            json!({ "ok": true })
        );
        assert!(matches!(c.call(Request::Stop), Err(ClientError::Remote(_))));

        // A second client works at the same time.
        let mut c2 = Client::connect_to(&name).expect("second client");
        assert!(c2.call(Request::GetState).is_ok());

        assert_eq!(fake.0.lock().expect("lock").len(), 3);
        server.stop();
        t.join().expect("join").expect("serve ok");
    }

    #[test]
    fn second_server_on_same_name_is_refused() {
        let name = pipe_name("dup");
        let a = Arc::new(Server::new(&name));
        let a2 = a.clone();
        let fake: Arc<dyn Handler> = Arc::new(Fake(Mutex::new(vec![])));
        let f2 = fake.clone();
        let t = std::thread::spawn(move || a2.serve(f2));
        while Client::connect_to(&name).is_err() {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(Server::new(&name).serve(fake).is_err());
        a.stop();
        t.join().expect("join").expect("serve ok");
    }

    #[test]
    fn no_server_means_not_running() {
        assert!(matches!(
            Client::connect_to(&pipe_name("none")),
            Err(ClientError::NotRunning)
        ));
    }
}
