//! Files NetRoute keeps in its data directory (`%ProgramData%\NetRoute` by default).

use crate::settings::Settings;
use crate::singbox::render_rule_set;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn settings_path(&self) -> PathBuf {
        self.dir.join("settings.json")
    }
    /// Mobile app rule-set; sing-box reloads it while running.
    pub fn rule_set_path(&self) -> PathBuf {
        self.dir.join("mobile-apps.json")
    }
    /// Files only administrators may read: they hold the API secret or browsing details.
    pub fn private_dir(&self) -> PathBuf {
        self.dir.join("private")
    }
    pub fn config_path(&self) -> PathBuf {
        self.private_dir().join("sing-box.json")
    }
    pub fn log_path(&self) -> PathBuf {
        self.private_dir().join("sing-box.log")
    }
    /// Cached Valve relay networks, one CIDR per line.
    pub fn valve_path(&self) -> PathBuf {
        self.dir.join("valve-nets.txt")
    }
    pub fn usage_path(&self) -> PathBuf {
        self.dir.join("usage.json")
    }
    /// Why the engine could not start; the app shows it, because the engine has no window.
    pub fn last_error_path(&self) -> PathBuf {
        self.dir.join("last-error.txt")
    }
    fn secret_path(&self) -> PathBuf {
        self.private_dir().join("api-secret")
    }

    /// Settings from disk, or the defaults when there is no file yet.
    pub fn load_settings(&self) -> io::Result<Settings> {
        match std::fs::read_to_string(self.settings_path()) {
            Ok(text) => serde_json::from_str(&text).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e),
        }
    }

    /// Saves settings and rewrites the rule-set so a running sing-box picks the change up.
    pub fn save_settings(&self, s: &Settings) -> io::Result<()> {
        let text = serde_json::to_string_pretty(s).map_err(io::Error::other)?;
        write_atomic(&self.settings_path(), text.as_bytes())?;
        self.write_rule_set(s)
    }

    pub fn write_rule_set(&self, s: &Settings) -> io::Result<()> {
        let exes = if s.enabled {
            s.mobile_exes()
        } else {
            Vec::new()
        };
        write_atomic(
            &self.rule_set_path(),
            render_rule_set(&exes).to_string().as_bytes(),
        )
    }

    pub fn load_valve_nets(&self) -> io::Result<Vec<String>> {
        Ok(std::fs::read_to_string(self.valve_path())?
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect())
    }

    pub fn save_valve_nets(&self, nets: &[String]) -> io::Result<()> {
        write_atomic(&self.valve_path(), (nets.join("\n") + "\n").as_bytes())
    }

    /// How long ago the Valve list was downloaded; None when there is no list.
    pub fn valve_age(&self) -> Option<Duration> {
        let modified = std::fs::metadata(self.valve_path()).ok()?.modified().ok()?;
        Some(modified.elapsed().unwrap_or_default())
    }

    /// The Clash API secret of the running engine.
    pub fn read_api_secret(&self) -> io::Result<String> {
        Ok(std::fs::read_to_string(self.secret_path())?
            .trim()
            .to_owned())
    }

    /// Clash API secret, created on first use.
    pub fn api_secret(&self) -> io::Result<String> {
        match self.read_api_secret() {
            Ok(s) if s.len() >= 16 => return Ok(s),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let secret = random_hex();
        write_atomic(&self.secret_path(), secret.as_bytes())?;
        Ok(secret)
    }
}

/// Writes to a temp file next to `path`, then renames over it, so readers never see half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// 128 random bits as hex. RandomState is seeded from the OS RNG.
fn random_hex() -> String {
    (0..2)
        .map(|_| format!("{:016x}", RandomState::new().build_hasher().finish()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Target;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("netroute-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_settings_give_defaults() {
        let t = TempDir::new("defaults");
        assert_eq!(
            Store::new(&t.0).load_settings().expect("load"),
            Settings::default()
        );
    }

    #[test]
    fn save_writes_settings_and_rule_set() {
        let t = TempDir::new("save");
        let st = Store::new(&t.0);
        let mut s = Settings::default();
        s.set_target("cs2.exe", Target::Home);
        st.save_settings(&s).expect("save");

        assert_eq!(st.load_settings().expect("load"), s);
        let rules = std::fs::read_to_string(st.rule_set_path()).expect("rules");
        assert!(
            rules.contains("Discord.exe") && !rules.contains("cs2.exe"),
            "{rules}"
        );
    }

    #[test]
    fn disabled_settings_empty_the_rule_set() {
        let t = TempDir::new("disabled");
        let st = Store::new(&t.0);
        let s = Settings {
            enabled: false,
            ..Settings::default()
        };
        st.save_settings(&s).expect("save");
        let rules = std::fs::read_to_string(st.rule_set_path()).expect("rules");
        assert_eq!(rules, r#"{"rules":[],"version":3}"#);
    }

    #[test]
    fn secret_is_stable_and_long() {
        let t = TempDir::new("secret");
        let st = Store::new(&t.0);
        let a = st.api_secret().expect("secret");
        assert_eq!(a.len(), 32);
        assert_eq!(st.read_api_secret().expect("read"), a);
        assert_eq!(st.api_secret().expect("secret"), a);
    }

    #[test]
    fn valve_nets_round_trip() {
        let t = TempDir::new("valve");
        let st = Store::new(&t.0);
        assert_eq!(st.valve_age(), None);
        let nets = vec!["1.2.3.0/24".to_string(), "4.5.6.0/24".to_string()];
        st.save_valve_nets(&nets).expect("save");
        assert_eq!(st.load_valve_nets().expect("load"), nets);
        assert!(st.valve_age().expect("age") < Duration::from_secs(60));
    }
}
