//! User settings, persisted as JSON by the service.

use serde::{Deserialize, Serialize};

/// Which network an app goes out on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Home,
    Mobile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRule {
    /// Process file name as Windows reports it, e.g. `cs2.exe`.
    pub exe: String,
    /// Display name; falls back to `exe`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub target: Target,
}

/// Optional manual adapter choice, by GUID. Empty means auto-detect.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterOverrides {
    /// Home adapters in priority order (first is primary, the rest are fallbacks).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub home: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobile: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub apps: Vec<AppRule>,
    #[serde(default)]
    pub adapters: AdapterOverrides,
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    /// Starts with what v0 routed to the phone.
    fn default() -> Self {
        let mobile = |exe: &str, name: &str| AppRule {
            exe: exe.into(),
            name: Some(name.into()),
            target: Target::Mobile,
        };
        Self {
            enabled: true,
            apps: vec![
                mobile("cs2.exe", "Counter-Strike 2"),
                mobile("Discord.exe", "Discord"),
                mobile("DiscordSystemHelper.exe", "Discord Helper"),
            ],
            adapters: AdapterOverrides::default(),
        }
    }
}

impl Settings {
    /// Executables that should leave over mobile data, in list order, without duplicates.
    pub fn mobile_exes(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for a in self.apps.iter().filter(|a| a.target == Target::Mobile) {
            if !out.iter().any(|e| e.eq_ignore_ascii_case(&a.exe)) {
                out.push(&a.exe);
            }
        }
        out
    }

    /// Adds the app or changes its target. Matching is case-insensitive, like Windows file names.
    pub fn set_target(&mut self, exe: &str, target: Target) {
        match self
            .apps
            .iter_mut()
            .find(|a| a.exe.eq_ignore_ascii_case(exe))
        {
            Some(a) => a.target = target,
            None => self.apps.push(AppRule {
                exe: exe.into(),
                name: None,
                target,
            }),
        }
    }

    /// Returns true if an app was removed.
    pub fn remove(&mut self, exe: &str) -> bool {
        let before = self.apps.len();
        self.apps.retain(|a| !a.exe.eq_ignore_ascii_case(exe));
        self.apps.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_route_cs2_and_discord_to_mobile() {
        let s = Settings::default();
        assert!(s.enabled);
        assert_eq!(
            s.mobile_exes(),
            ["cs2.exe", "Discord.exe", "DiscordSystemHelper.exe"]
        );
    }

    #[test]
    fn set_target_updates_existing_case_insensitively() {
        let mut s = Settings::default();
        s.set_target("discord.EXE", Target::Home);
        assert_eq!(s.apps.len(), 3);
        assert_eq!(s.mobile_exes(), ["cs2.exe", "DiscordSystemHelper.exe"]);
    }

    #[test]
    fn set_target_adds_new_app() {
        let mut s = Settings::default();
        s.set_target("VALORANT-Win64-Shipping.exe", Target::Mobile);
        assert!(s.mobile_exes().contains(&"VALORANT-Win64-Shipping.exe"));
    }

    #[test]
    fn remove_app() {
        let mut s = Settings::default();
        assert!(s.remove("CS2.exe"));
        assert!(!s.remove("cs2.exe"));
    }

    #[test]
    fn mobile_exes_skips_duplicates() {
        let mut s = Settings::default();
        s.apps.push(AppRule {
            exe: "CS2.EXE".into(),
            name: None,
            target: Target::Mobile,
        });
        assert_eq!(s.mobile_exes().len(), 3);
    }

    #[test]
    fn json_round_trip_and_minimal_file() {
        let s = Settings::default();
        let text = serde_json::to_string(&s).expect("serialize");
        assert_eq!(serde_json::from_str::<Settings>(&text).expect("parse"), s);

        let minimal: Settings =
            serde_json::from_str(r#"{"apps":[{"exe":"a.exe","target":"home"}]}"#).expect("parse");
        assert!(minimal.enabled);
        assert_eq!(minimal.apps[0].target, Target::Home);
    }
}
