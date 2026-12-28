//! Windows facts and actions for NetRoute (IP Helper API).
//!
//! Reading adapters and counters needs no privileges; changing routes and
//! interface metrics needs an elevated process (the service).

#![cfg(windows)]

pub mod adapters;
pub mod desktop;
pub mod probe;
pub mod process;
pub mod routes;
pub mod security;

#[derive(Debug, thiserror::Error)]
pub enum WinError {
    #[error("{call} failed with Windows error {code}")]
    Api { call: &'static str, code: u32 },
    #[error("cancelled")]
    Cancelled,
    #[error("invalid IPv4 prefix `{0}`")]
    BadPrefix(String),
    #[error("{}: {source}", path.display())]
    Io {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    #[error("{} is a link; delete it and try again", .0.display())]
    Link(std::path::PathBuf),
}

pub(crate) fn check(call: &'static str, code: u32) -> Result<(), WinError> {
    if code == 0 {
        Ok(())
    } else {
        Err(WinError::Api { call, code })
    }
}
