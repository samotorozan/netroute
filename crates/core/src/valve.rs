//! Valve Steam Datagram Relay (SDR) networks.
//!
//! Valve games send their game traffic to SDR relays. NetRoute keeps those
//! networks out of the TUN, and while a Valve game is set to mobile it adds
//! native Windows routes for them over the phone, so game packets never pass
//! through sing-box.

use serde::Deserialize;
use std::collections::BTreeSet;
use std::net::Ipv4Addr;

/// `https://api.steampowered.com/ISteamApps/GetSDRConfig/v1/?appid=730` (CS2).
pub const SDR_CONFIG_URL: &str =
    "https://api.steampowered.com/ISteamApps/GetSDRConfig/v1/?appid=730";

/// Executables whose game traffic goes over SDR relays.
pub const VALVE_GAMES: &[&str] = &["cs2.exe", "dota2.exe"];

/// Fewer networks than this means the answer is broken; keep the cached list instead.
pub const MIN_NETWORKS: usize = 10;

pub fn is_valve_game(exe: &str) -> bool {
    VALVE_GAMES.iter().any(|g| g.eq_ignore_ascii_case(exe))
}

#[derive(Debug, thiserror::Error)]
pub enum SdrError {
    #[error("SDR config is not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("SDR config lists only {0} relay networks")]
    TooFew(usize),
}

#[derive(Deserialize)]
struct Config {
    #[serde(default)]
    pops: std::collections::HashMap<String, Pop>,
}

#[derive(Deserialize)]
struct Pop {
    #[serde(default)]
    relays: Vec<Relay>,
}

#[derive(Deserialize)]
struct Relay {
    ipv4: Option<String>,
}

/// Parses an SDR config into sorted, unique `/24` networks such as `155.133.248.0/24`.
pub fn relay_networks(json: &str) -> Result<Vec<String>, SdrError> {
    let cfg: Config = serde_json::from_str(json)?;
    let nets: BTreeSet<[u8; 3]> = cfg
        .pops
        .values()
        .flat_map(|p| &p.relays)
        .filter_map(|r| r.ipv4.as_deref()?.parse::<Ipv4Addr>().ok())
        .map(|ip| {
            let [a, b, c, _] = ip.octets();
            [a, b, c]
        })
        .collect();
    if nets.len() < MIN_NETWORKS {
        return Err(SdrError::TooFew(nets.len()));
    }
    Ok(nets
        .into_iter()
        .map(|[a, b, c]| format!("{a}.{b}.{c}.0/24"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(ips: &[&str]) -> String {
        let relays: Vec<_> = ips
            .iter()
            .map(|ip| serde_json::json!({ "ipv4": ip, "port_range": [27015, 27060] }))
            .collect();
        serde_json::json!({
            "revision": 1,
            "pops": {
                "ams": { "desc": "Amsterdam", "relays": relays },
                "iad": { "desc": "Sterling", "partners": 1 }
            }
        })
        .to_string()
    }

    #[test]
    fn collapses_to_unique_sorted_slash24() {
        let mut ips: Vec<String> = (0..12).map(|i| format!("155.133.{}.34", 255 - i)).collect();
        ips.push("155.133.255.99".into()); // same /24 as the first
        ips.push("9.9.9.9".into()); // sorts numerically, not as text
        let refs: Vec<&str> = ips.iter().map(String::as_str).collect();
        let nets = relay_networks(&config(&refs)).expect("valid");
        assert_eq!(nets.len(), 13);
        assert_eq!(nets[0], "9.9.9.0/24");
        assert_eq!(nets[1], "155.133.244.0/24");
        assert_eq!(nets.last().map(String::as_str), Some("155.133.255.0/24"));
    }

    #[test]
    fn rejects_suspiciously_short_list() {
        assert!(matches!(
            relay_networks(&config(&["1.2.3.4"])),
            Err(SdrError::TooFew(1))
        ));
    }

    #[test]
    fn rejects_garbage() {
        assert!(matches!(relay_networks("<html>"), Err(SdrError::Json(_))));
    }

    #[test]
    fn knows_valve_games() {
        assert!(is_valve_game("CS2.exe"));
        assert!(!is_valve_game("Discord.exe"));
    }
}
