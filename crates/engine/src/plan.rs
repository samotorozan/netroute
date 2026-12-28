//! Pure decisions: what the system should look like for given settings and adapters.

use netroute_core::adapters::Resolved;
use netroute_core::settings::{Settings, Target};
use netroute_core::valve::is_valve_game;

/// Everything that requires a new sing-box config (and a restart) when it changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigKey {
    pub home: Vec<String>,
    pub mobile: Option<String>,
}

/// Native route target for Valve relay networks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValveRoute {
    pub if_index: u32,
    pub gateway: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Desired {
    pub config: ConfigKey,
    pub valve_route: Option<ValveRoute>,
}

pub fn desired(settings: &Settings, r: &Resolved) -> Desired {
    let config = ConfigKey {
        home: r.home.iter().map(|a| a.alias.clone()).collect(),
        mobile: r.mobile.as_ref().map(|a| a.alias.clone()),
    };
    let valve_on_mobile = settings.enabled
        && settings
            .apps
            .iter()
            .any(|a| a.target == Target::Mobile && is_valve_game(&a.exe));
    let valve_route = match (&r.mobile, valve_on_mobile) {
        (Some(m), true) => m.gateway.clone().map(|gateway| ValveRoute {
            if_index: m.if_index,
            gateway,
        }),
        _ => None,
    };
    Desired {
        config,
        valve_route,
    }
}

/// Executables whose effective network changed between two settings snapshots.
/// Their open connections must be closed so they reconnect on the new network.
pub fn moved_apps(old: &Settings, new: &Settings) -> Vec<String> {
    let mobile = |s: &Settings| -> Vec<String> {
        if !s.enabled {
            return Vec::new();
        }
        s.mobile_exes()
            .iter()
            .map(|e| e.to_ascii_lowercase())
            .collect()
    };
    let (a, b) = (mobile(old), mobile(new));
    let mut out: Vec<String> = a
        .iter()
        .filter(|e| !b.contains(e))
        .chain(b.iter().filter(|e| !a.contains(e)))
        .cloned()
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use netroute_core::adapters::{Adapter, AdapterKind};

    fn a(alias: &str, kind: AdapterKind, idx: u32, gw: &str) -> Adapter {
        Adapter {
            guid: alias.into(),
            alias: alias.into(),
            description: String::new(),
            kind,
            if_index: idx,
            up: true,
            ipv4: None,
            gateway: Some(gw.into()),
        }
    }

    fn with_phone() -> Resolved {
        Resolved {
            home: vec![a("Ethernet", AdapterKind::Ethernet, 7, "192.168.1.1")],
            mobile: Some(a("Ethernet 4", AdapterKind::Tether, 23, "172.20.10.1")),
        }
    }

    #[test]
    fn valve_route_when_cs2_on_mobile_and_phone_present() {
        let d = desired(&Settings::default(), &with_phone());
        assert_eq!(
            d.valve_route,
            Some(ValveRoute {
                if_index: 23,
                gateway: "172.20.10.1".into()
            })
        );
        assert_eq!(d.config.mobile.as_deref(), Some("Ethernet 4"));
    }

    #[test]
    fn no_valve_route_without_phone_disabled_or_cs2_home() {
        let s = Settings::default();
        let no_phone = Resolved {
            mobile: None,
            ..with_phone()
        };
        assert_eq!(desired(&s, &no_phone).valve_route, None);

        let off = Settings {
            enabled: false,
            ..Settings::default()
        };
        assert_eq!(desired(&off, &with_phone()).valve_route, None);

        let mut home = Settings::default();
        home.set_target("cs2.exe", Target::Home);
        assert_eq!(desired(&home, &with_phone()).valve_route, None);
    }

    #[test]
    fn config_key_ignores_settings() {
        let mut s = Settings::default();
        let before = desired(&s, &with_phone()).config;
        s.set_target("Discord.exe", Target::Home);
        assert_eq!(desired(&s, &with_phone()).config, before);
    }

    #[test]
    fn moved_apps_lists_changes_both_ways() {
        let old = Settings::default();
        let mut new = old.clone();
        new.set_target("Discord.exe", Target::Home);
        new.set_target("VALORANT-Win64-Shipping.exe", Target::Mobile);
        assert_eq!(
            moved_apps(&old, &new),
            ["discord.exe", "valorant-win64-shipping.exe"]
        );
        assert!(moved_apps(&old, &old).is_empty());
    }

    #[test]
    fn disabling_moves_every_mobile_app() {
        let old = Settings::default();
        let off = Settings {
            enabled: false,
            ..old.clone()
        };
        assert_eq!(moved_apps(&old, &off).len(), 3);
    }
}
