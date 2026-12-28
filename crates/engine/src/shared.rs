//! State shared between the engine loop, the metrics thread and IPC handlers.

use crate::stats::PingStats;
use netroute_core::adapters::{Adapter, AdapterKind, Resolved};
use netroute_core::settings::{Settings, Target};
use netroute_core::usage::UsageBook;
use netroute_core::valve::is_valve_game;
use netroute_ipc::{AppState, Mode, NetworkState, Problem, State, Usage};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Traffic {
    pub connections: u32,
    pub down_bps: u64,
    pub up_bps: u64,
}

#[derive(Debug, Default)]
pub struct NetMetrics {
    pub ping: PingStats,
    pub down_bps: u64,
    pub up_bps: u64,
}

#[derive(Debug)]
pub struct Shared {
    pub mode: Mode,
    pub autostart: bool,
    pub problem: Option<Problem>,
    pub settings: Settings,
    pub resolved: Resolved,
    pub home: NetMetrics,
    pub mobile: NetMetrics,
    /// Per lowercase exe, from sing-box connections.
    pub apps: HashMap<String, Traffic>,
    /// Lowercase exe names of running processes.
    pub running: HashSet<String>,
    pub usage: UsageBook,
}

impl Shared {
    pub fn new(mode: Mode, settings: Settings) -> Self {
        Self {
            mode,
            autostart: false,
            problem: None,
            settings,
            resolved: Resolved {
                home: vec![],
                mobile: None,
            },
            home: NetMetrics::default(),
            mobile: NetMetrics::default(),
            apps: HashMap::new(),
            running: HashSet::new(),
            usage: UsageBook::default(),
        }
    }
}

fn kind_name(k: AdapterKind) -> &'static str {
    match k {
        AdapterKind::Ethernet => "ethernet",
        AdapterKind::Wifi => "wifi",
        AdapterKind::Tether => "tether",
        AdapterKind::Other => "other",
    }
}

fn network(id: Target, adapters: &[&Adapter], m: &NetMetrics, fallback_kind: &str) -> NetworkState {
    let s = m.ping.summary();
    NetworkState {
        id,
        adapters: adapters.iter().map(|a| a.alias.clone()).collect(),
        description: adapters
            .first()
            .map(|a| a.description.clone())
            .unwrap_or_default(),
        kind: adapters
            .first()
            .map_or(fallback_kind, |a| kind_name(a.kind))
            .to_owned(),
        up: !adapters.is_empty(),
        ping_ms: s.last_ms,
        jitter_ms: s.jitter_ms,
        loss_pct: s.loss_pct,
        down_bps: m.down_bps,
        up_bps: m.up_bps,
        ping_history: s.history,
    }
}

/// Builds what the UI sees.
pub fn build_state(sh: &Shared) -> State {
    let home: Vec<&Adapter> = sh.resolved.home.iter().collect();
    let mobile: Vec<&Adapter> = sh.resolved.mobile.iter().collect();
    let apps = sh
        .settings
        .apps
        .iter()
        .map(|a| {
            let key = a.exe.to_lowercase();
            let t = sh.apps.get(&key).copied().unwrap_or_default();
            AppState {
                exe: a.exe.clone(),
                name: a
                    .name
                    .clone()
                    .unwrap_or_else(|| a.exe.trim_end_matches(".exe").to_owned()),
                target: a.target,
                running: sh.running.contains(&key),
                connections: t.connections,
                down_bps: t.down_bps,
                up_bps: t.up_bps,
                valve_bypass: a.target == Target::Mobile && is_valve_game(&a.exe),
            }
        })
        .collect();
    State {
        mode: sh.mode,
        enabled: sh.settings.enabled,
        autostart: sh.autostart,
        problem: sh.problem.clone(),
        networks: vec![
            network(Target::Home, &home, &sh.home, "ethernet"),
            network(Target::Mobile, &mobile, &sh.mobile, "tether"),
        ],
        apps,
        mobile_usage: Usage {
            today_bytes: sh.usage.today_bytes,
            month_bytes: sh.usage.month_bytes,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(alias: &str, kind: AdapterKind) -> Adapter {
        Adapter {
            guid: alias.into(),
            alias: alias.into(),
            description: format!("{alias} driver"),
            kind,
            if_index: 1,
            up: true,
            ipv4: Some("10.0.0.2".into()),
            gateway: Some("10.0.0.1".into()),
        }
    }

    #[test]
    fn state_reflects_adapters_apps_and_metrics() {
        let mut sh = Shared::new(Mode::Host, Settings::default());
        sh.resolved = Resolved {
            home: vec![
                adapter("Ethernet", AdapterKind::Ethernet),
                adapter("Wi-Fi", AdapterKind::Wifi),
            ],
            mobile: None,
        };
        sh.home.ping.push(Some(30));
        sh.running.insert("discord.exe".into());
        sh.apps.insert(
            "discord.exe".into(),
            Traffic {
                connections: 4,
                down_bps: 8000,
                up_bps: 100,
            },
        );

        let s = build_state(&sh);
        let (h, m) = (&s.networks[0], &s.networks[1]);
        assert_eq!(
            (h.adapters.len(), h.kind.as_str(), h.ping_ms),
            (2, "ethernet", Some(30))
        );
        assert_eq!((m.up, m.kind.as_str()), (false, "tether"));

        let cs2 = s.apps.iter().find(|a| a.exe == "cs2.exe").expect("cs2");
        assert!(cs2.valve_bypass && !cs2.running);
        let d = s
            .apps
            .iter()
            .find(|a| a.exe == "Discord.exe")
            .expect("discord");
        assert_eq!((d.running, d.connections, d.down_bps), (true, 4, 8000));
    }

    #[test]
    fn name_falls_back_to_exe_without_extension() {
        let mut settings = Settings::default();
        settings.set_target("Spotify.exe", Target::Home);
        let s = build_state(&Shared::new(Mode::Service, settings));
        assert!(s.apps.iter().any(|a| a.name == "Spotify"));
        assert_eq!(s.mode, Mode::Service);
    }
}
