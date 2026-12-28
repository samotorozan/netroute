//! Access control for the data directory, and where programs may be installed.
//!
//! The engine runs as administrator or LocalSystem and trusts the files it reads,
//! so other users must not be able to change them.

use crate::WinError;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_FILE_OBJECT,
    SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{BOOL, HSTRING};

/// SYSTEM and Administrators: full control. Users: read.
const PUBLIC_DIR: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;BU)";
/// SYSTEM and Administrators only.
const PRIVATE_DIR: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";
/// No entries of its own: only what the folder passes down.
const INHERIT_ONLY: &str = "O:BAD:";

const REPARSE_POINT: u32 = 0x400;

fn api(call: &'static str) -> impl Fn(windows::core::Error) -> WinError {
    move |e| WinError::Api {
        call,
        code: e.code().0 as u32,
    }
}

struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn parse(sddl: &str) -> Result<Self, WinError> {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the string outlives the call; Windows allocates `sd`, freed in Drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(sddl),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
        }
        .map_err(api("ConvertStringSecurityDescriptor"))?;
        Ok(Self(sd))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

fn apply(path: &Path, sddl: &str) -> Result<(), WinError> {
    let sd = Descriptor::parse(sddl)?;
    let mut owner = PSID::default();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let (mut present, mut defaulted) = (BOOL(0), BOOL(0));
    let protection = if sddl.contains("D:P") {
        PROTECTED_DACL_SECURITY_INFORMATION
    } else {
        UNPROTECTED_DACL_SECURITY_INFORMATION
    };
    // SAFETY: `owner` and `dacl` point into `sd`, which outlives every use here.
    let rc = unsafe {
        GetSecurityDescriptorOwner(sd.0, &mut owner, &mut defaulted)
            .map_err(api("GetSecurityDescriptorOwner"))?;
        GetSecurityDescriptorDacl(sd.0, &mut present, &mut dacl, &mut defaulted)
            .map_err(api("GetSecurityDescriptorDacl"))?;
        SetNamedSecurityInfoW(
            &HSTRING::from(path.as_os_str()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | protection,
            Some(owner),
            None,
            Some(dacl),
            None,
        )
    };
    crate::check("SetNamedSecurityInfoW", rc.0)
}

fn is_link(path: &Path) -> std::io::Result<bool> {
    Ok(std::fs::symlink_metadata(path)?.file_attributes() & REPARSE_POINT != 0)
}

fn protect(dir: &Path, sddl: &str) -> Result<(), WinError> {
    let io = |source| WinError::Io {
        path: dir.to_owned(),
        source,
    };
    std::fs::create_dir_all(dir).map_err(io)?;
    // Someone else may have created the folder first, as a link to another place.
    if is_link(dir).map_err(io)? {
        return Err(WinError::Link(dir.to_owned()));
    }
    apply(dir, sddl)?;
    // Files that were already there may have an owner or entries of their own.
    for entry in std::fs::read_dir(dir).map_err(io)? {
        let path = entry.map_err(io)?.path();
        if is_link(&path).map_err(io)? {
            return Err(WinError::Link(path));
        }
        apply(&path, INHERIT_ONLY)?;
    }
    Ok(())
}

/// Creates the data directory and its private subdirectory if needed, and makes both
/// writable only by administrators. Everyone may read `dir`, nobody else `private`.
/// Needs elevation.
pub fn protect_data_dir(dir: &Path, private: &Path) -> Result<(), WinError> {
    protect(dir, PUBLIC_DIR)?;
    protect(private, PRIVATE_DIR)
}

/// The real Program Files folder (not taken from an environment variable).
fn program_files() -> Result<PathBuf, WinError> {
    // SAFETY: the returned string is copied, then freed as documented.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None)
            .map_err(api("SHGetKnownFolderPath"))?;
        let text = p.to_string();
        CoTaskMemFree(Some(p.0.cast()));
        text.map(PathBuf::from)
            .map_err(|_| WinError::BadPrefix("Program Files".into()))
    }
}

/// True when only administrators can replace `exe`, because it is under Program Files.
pub fn in_program_files(exe: &Path) -> bool {
    let (Ok(exe), Ok(root)) = (
        exe.canonicalize(),
        program_files().and_then(|p| {
            p.canonicalize()
                .map_err(|source| WinError::Io { path: p, source })
        }),
    ) else {
        return false;
    };
    exe.starts_with(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
    };
    use windows::core::PWSTR;

    fn sddl(path: &Path) -> String {
        let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let mut text = PWSTR::null();
        // SAFETY: out pointers are valid; the leak of two small buffers is fine in a test.
        unsafe {
            let rc = GetNamedSecurityInfoW(
                &HSTRING::from(path.as_os_str()),
                SE_FILE_OBJECT,
                what,
                None,
                None,
                None,
                None,
                &mut sd,
            );
            assert_eq!(rc.0, 0);
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                sd,
                SDDL_REVISION_1,
                what,
                &mut text,
                None,
            )
            .expect("to string");
            text.to_string().expect("utf-16")
        }
    }

    #[test]
    fn data_dir_is_read_only_for_users_and_private_is_closed() {
        if !crate::process::is_admin() {
            eprintln!("needs administrator rights; skipping");
            return;
        }
        let dir = std::env::temp_dir().join(format!("netroute-acl-{}", std::process::id()));
        let private = dir.join("private");
        std::fs::create_dir_all(&private).expect("create");
        // Planted by another user before the first start, writable by everyone.
        let planted = dir.join("settings.json");
        let secret = private.join("api-secret");
        for f in [&planted, &secret] {
            std::fs::write(f, "{}").expect("write");
            apply(f, "O:BAD:P(A;;FA;;;WD)").expect("open up");
            assert!(sddl(f).contains(";;;WD"));
        }

        protect_data_dir(&dir, &private).expect("protect");

        for p in [&dir, &private, &planted, &secret] {
            let s = sddl(p);
            assert!(s.starts_with("O:BA"), "{s}");
            assert!(!s.contains(";;;WD"), "{s}");
        }
        assert!(sddl(&dir).contains(";0x1200a9;;;BU)"), "{}", sddl(&dir));
        assert!(sddl(&planted).contains(";0x1200a9;;;BU)"));
        for p in [&private, &secret] {
            assert!(!sddl(p).contains(";;;BU"), "{}", sddl(p));
        }
        // A file written later gets the folder's rules.
        let later = private.join("sing-box.json");
        std::fs::write(&later, "{}").expect("write");
        assert!(!sddl(&later).contains(";;;BU"));
        std::fs::remove_dir_all(&dir).expect("clean up");
    }

    #[test]
    fn only_program_files_is_trusted() {
        assert!(!in_program_files(&std::env::current_exe().expect("exe")));
        assert!(!in_program_files(Path::new(r"C:\does\not\exist.exe")));
        let root = program_files().expect("folder");
        assert!(in_program_files(&root));
        assert!(!in_program_files(&root.join("..").join("Windows")));
    }
}
