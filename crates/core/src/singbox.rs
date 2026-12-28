//! Renders sing-box files.
//!
//! Two files:
//! - the main config (TUN, outbounds per adapter, rules), written when adapters
//!   or the Valve list change, followed by a sing-box restart;
//! - the mobile app rule-set, which sing-box reloads by itself while running
//!   (verified on 1.14.6), so moving an app between networks needs no restart.

use crate::adapters::Resolved;
use serde_json::{Value, json};

pub const TAG_HOME: &str = "home";
pub const TAG_MOBILE: &str = "mobile";
pub const RULE_SET_TAG: &str = "mobile-apps";
const DNS_HOME: &str = "dns-home";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RenderError {
    #[error("no home internet adapter is up")]
    NoHomeAdapter,
}

#[derive(Debug, Clone)]
pub struct ConfigParams<'a> {
    pub adapters: &'a Resolved,
    /// Absolute path of the mobile app rule-set file.
    pub rule_set_path: &'a str,
    /// Networks kept out of the TUN (Valve relays).
    pub tun_exclude: &'a [String],
    /// Clash API address, e.g. `127.0.0.1:9090`.
    pub api_listen: &'a str,
    pub api_secret: &'a str,
    pub log_path: Option<&'a str>,
}

/// Main sing-box config.
pub fn render_config(p: &ConfigParams) -> Result<Value, RenderError> {
    let home = &p.adapters.home;
    if home.is_empty() {
        return Err(RenderError::NoHomeAdapter);
    }

    let mut outbounds = Vec::new();
    if home.len() == 1 {
        outbounds.push(direct(TAG_HOME, &home[0].alias));
    } else {
        let tags: Vec<String> = (1..=home.len())
            .map(|i| format!("{TAG_HOME}-{i}"))
            .collect();
        for (tag, a) in tags.iter().zip(home) {
            outbounds.push(direct(tag, &a.alias));
        }
        // Primary first; urltest only leaves it when it fails or is much slower.
        outbounds.push(json!({
            "type": "urltest",
            "tag": TAG_HOME,
            "outbounds": tags,
            "interval": "1m",
            "tolerance": 150
        }));
    }

    let mut rules = vec![
        json!({ "action": "sniff" }),
        json!({ "protocol": "dns", "action": "hijack-dns" }),
    ];
    let mut rule_sets = Vec::new();
    if let Some(m) = &p.adapters.mobile {
        outbounds.push(direct(TAG_MOBILE, &m.alias));
        rule_sets.push(json!({
            "type": "local",
            "tag": RULE_SET_TAG,
            "format": "source",
            "path": p.rule_set_path
        }));
        rules.push(json!({ "rule_set": RULE_SET_TAG, "action": "route", "outbound": TAG_MOBILE }));
    }

    let mut tun = json!({
        "type": "tun",
        "tag": "tun-in",
        "interface_name": "netroute",
        "address": ["172.19.0.1/30"],
        "mtu": 1500,
        "auto_route": true,
        "strict_route": true
    });
    if !p.tun_exclude.is_empty() {
        tun["route_exclude_address"] = json!(p.tun_exclude);
    }

    let mut route = json!({
        "rules": rules,
        "final": TAG_HOME,
        "default_domain_resolver": DNS_HOME,
        "auto_detect_interface": true,
        "find_process": true
    });
    if !rule_sets.is_empty() {
        route["rule_set"] = json!(rule_sets);
    }

    let mut log = json!({ "level": "warn", "timestamp": true });
    if let Some(path) = p.log_path {
        log["output"] = json!(path);
    }

    Ok(json!({
        "log": log,
        "dns": {
            "servers": [{ "type": "udp", "tag": DNS_HOME, "server": "1.1.1.1", "detour": TAG_HOME }],
            "final": DNS_HOME
        },
        "inbounds": [tun],
        "outbounds": outbounds,
        "route": route,
        "experimental": {
            "clash_api": { "external_controller": p.api_listen, "secret": p.api_secret }
        }
    }))
}

/// Rule-set source file listing the executables that go over mobile data.
pub fn render_rule_set(mobile_exes: &[&str]) -> Value {
    let rules = if mobile_exes.is_empty() {
        json!([])
    } else {
        json!([{ "process_name": mobile_exes }])
    };
    json!({ "version": 3, "rules": rules })
}

fn direct(tag: &str, interface: &str) -> Value {
    json!({ "type": "direct", "tag": tag, "bind_interface": interface })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{Adapter, AdapterKind};

    fn a(alias: &str, kind: AdapterKind) -> Adapter {
        Adapter {
            guid: format!("{{{alias}}}"),
            alias: alias.into(),
            description: String::new(),
            kind,
            if_index: 1,
            up: true,
            ipv4: None,
            gateway: Some("192.168.1.1".into()),
        }
    }

    fn params<'a>(r: &'a Resolved, exclude: &'a [String]) -> ConfigParams<'a> {
        ConfigParams {
            adapters: r,
            rule_set_path: "C:/ProgramData/NetRoute/mobile-apps.json",
            tun_exclude: exclude,
            api_listen: "127.0.0.1:9090",
            api_secret: "s3cret",
            log_path: None,
        }
    }

    fn typical_pc() -> Resolved {
        Resolved {
            home: vec![
                a("Ethernet", AdapterKind::Ethernet),
                a("Wi-Fi", AdapterKind::Wifi),
            ],
            mobile: Some(a("Ethernet 4", AdapterKind::Tether)),
        }
    }

    #[test]
    fn full_setup_matches_v0_shape() {
        let excl = vec!["155.133.248.0/24".to_string()];
        let c = render_config(&params(&typical_pc(), &excl)).expect("renders");
        assert_eq!(
            c["outbounds"],
            json!([
                { "type": "direct", "tag": "home-1", "bind_interface": "Ethernet" },
                { "type": "direct", "tag": "home-2", "bind_interface": "Wi-Fi" },
                { "type": "urltest", "tag": "home", "outbounds": ["home-1", "home-2"],
                  "interval": "1m", "tolerance": 150 },
                { "type": "direct", "tag": "mobile", "bind_interface": "Ethernet 4" }
            ])
        );
        assert_eq!(c["route"]["final"], "home");
        assert_eq!(
            c["route"]["rules"][2],
            json!({ "rule_set": "mobile-apps", "action": "route", "outbound": "mobile" })
        );
        assert_eq!(
            c["route"]["rule_set"][0]["path"],
            "C:/ProgramData/NetRoute/mobile-apps.json"
        );
        assert_eq!(c["inbounds"][0]["route_exclude_address"], json!(excl));
        assert_eq!(c["inbounds"][0]["strict_route"], true);
        assert_eq!(c["experimental"]["clash_api"]["secret"], "s3cret");
    }

    #[test]
    fn single_home_adapter_is_tagged_home_directly() {
        let r = Resolved {
            home: vec![a("Wi-Fi", AdapterKind::Wifi)],
            mobile: None,
        };
        let c = render_config(&params(&r, &[])).expect("renders");
        assert_eq!(
            c["outbounds"],
            json!([{ "type": "direct", "tag": "home", "bind_interface": "Wi-Fi" }])
        );
    }

    #[test]
    fn without_phone_there_is_no_mobile_rule() {
        let r = Resolved {
            mobile: None,
            ..typical_pc()
        };
        let c = render_config(&params(&r, &[])).expect("renders");
        let text = c.to_string();
        assert!(!text.contains("mobile"), "{text}");
        assert!(c["inbounds"][0].get("route_exclude_address").is_none());
    }

    #[test]
    fn no_home_adapter_is_an_error() {
        let r = Resolved {
            home: vec![],
            ..typical_pc()
        };
        assert_eq!(
            render_config(&params(&r, &[])),
            Err(RenderError::NoHomeAdapter)
        );
    }

    #[test]
    fn rule_set_lists_mobile_exes() {
        assert_eq!(
            render_rule_set(&["cs2.exe", "Discord.exe"]),
            json!({ "version": 3, "rules": [{ "process_name": ["cs2.exe", "Discord.exe"] }] })
        );
        assert_eq!(render_rule_set(&[]), json!({ "version": 3, "rules": [] }));
    }
}
