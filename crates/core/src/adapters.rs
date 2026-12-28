//! Picking the home and mobile adapters from what Windows reports.
//!
//! Adapters are identified by GUID: aliases such as "Ethernet 4" change when the
//! phone is plugged into another USB port. Aliases are only used when rendering
//! the sing-box config, and are re-read every time.

use crate::settings::AdapterOverrides;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AdapterKind {
    Ethernet,
    Wifi,
    /// USB/Bluetooth tethering from a phone.
    Tether,
    /// Virtual, loopback, VPN or unknown adapters. Never picked automatically.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Adapter {
    /// Interface GUID, e.g. `{4D36E972-...}`. Stable across reboots and port changes.
    pub guid: String,
    /// Friendly name, e.g. `Ethernet 4`. What sing-box's `bind_interface` wants.
    pub alias: String,
    pub description: String,
    pub kind: AdapterKind,
    pub if_index: u32,
    pub up: bool,
    pub ipv4: Option<String>,
    pub gateway: Option<String>,
}

impl Adapter {
    /// Up and has a default gateway, so traffic can actually leave through it.
    pub fn usable(&self) -> bool {
        self.up && self.gateway.is_some()
    }
}

const IF_TYPE_ETHERNET_CSMACD: u32 = 6;
const IF_TYPE_IEEE80211: u32 = 71;

const TETHER_HINTS: &[&str] = &["apple mobile device ethernet", "remote ndis", "rndis"];
const VIRTUAL_HINTS: &[&str] = &[
    "virtual", // Hyper-V, VirtualBox, VMware, GlobalProtect, Fortinet, AnyConnect, ...
    "vpn",
    "wintun",
    "wireguard",
    "nordlynx",
    "tap-",
    "hyper-v",
    "vmware",
    "loopback",
    "tailscale",
    "zerotier",
    "bluetooth device (personal area network)",
];

/// Classifies an adapter from its IANA interface type and driver description.
pub fn classify(if_type: u32, description: &str) -> AdapterKind {
    let d = description.to_ascii_lowercase();
    if TETHER_HINTS.iter().any(|h| d.contains(h)) {
        AdapterKind::Tether
    } else if VIRTUAL_HINTS.iter().any(|h| d.contains(h)) {
        AdapterKind::Other
    } else if if_type == IF_TYPE_IEEE80211 {
        AdapterKind::Wifi
    } else if if_type == IF_TYPE_ETHERNET_CSMACD {
        AdapterKind::Ethernet
    } else {
        AdapterKind::Other
    }
}

/// The adapters NetRoute will use right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resolved {
    /// Priority order: primary first, then fallbacks. Empty means no home internet.
    pub home: Vec<Adapter>,
    /// None when the phone is not connected.
    pub mobile: Option<Adapter>,
}

/// Picks adapters: manual GUID overrides first, otherwise automatic
/// (first usable tether = mobile; usable Ethernet, then Wi-Fi = home).
pub fn resolve(all: &[Adapter], overrides: &AdapterOverrides) -> Resolved {
    let usable = |a: &&Adapter| a.usable();
    let by_guid = |g: &str| {
        all.iter()
            .filter(usable)
            .find(|a| a.guid.eq_ignore_ascii_case(g))
    };

    let mobile = match &overrides.mobile {
        Some(g) => by_guid(g),
        None => all
            .iter()
            .filter(usable)
            .find(|a| a.kind == AdapterKind::Tether),
    }
    .cloned();

    let not_mobile = |a: &&Adapter| mobile.as_ref().is_none_or(|m| m.guid != a.guid);

    let home: Vec<Adapter> = if overrides.home.is_empty() {
        let of = |k: AdapterKind| {
            all.iter()
                .filter(usable)
                .filter(not_mobile)
                .filter(move |a| a.kind == k)
        };
        of(AdapterKind::Ethernet)
            .chain(of(AdapterKind::Wifi))
            .cloned()
            .collect()
    } else {
        overrides
            .home
            .iter()
            .filter_map(|g| by_guid(g))
            .filter(not_mobile)
            .cloned()
            .collect()
    };

    Resolved { home, mobile }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(guid: &str, alias: &str, kind: AdapterKind, up: bool) -> Adapter {
        Adapter {
            guid: guid.into(),
            alias: alias.into(),
            description: String::new(),
            kind,
            if_index: 1,
            up,
            ipv4: Some("192.168.1.10".into()),
            gateway: up.then(|| "192.168.1.1".into()),
        }
    }

    /// A PC with Ethernet, Wi-Fi and a USB-tethered phone, plus our own TUN.
    fn typical_pc() -> Vec<Adapter> {
        vec![
            adapter("{W}", "Wi-Fi", AdapterKind::Wifi, true),
            adapter("{E}", "Ethernet", AdapterKind::Ethernet, true),
            adapter("{P}", "Ethernet 4", AdapterKind::Tether, true),
            adapter("{T}", "netroute", AdapterKind::Other, true),
        ]
    }

    fn aliases(v: &[Adapter]) -> Vec<&str> {
        v.iter().map(|a| a.alias.as_str()).collect()
    }

    #[test]
    fn classify_known_adapters() {
        assert_eq!(
            classify(6, "Realtek Gaming 2.5GbE Family Controller"),
            AdapterKind::Ethernet
        );
        assert_eq!(
            classify(71, "Realtek 8851BE Wireless LAN WiFi 6 PCI-E NIC"),
            AdapterKind::Wifi
        );
        assert_eq!(
            classify(6, "Apple Mobile Device Ethernet"),
            AdapterKind::Tether
        );
        assert_eq!(
            classify(6, "Remote NDIS based Internet Sharing Device"),
            AdapterKind::Tether
        );
        assert_eq!(classify(53, "Wintun Userspace Tunnel"), AdapterKind::Other);
        for vpn in [
            "PANGP Virtual Ethernet Adapter Secure",
            "Fortinet SSL VPN Virtual Ethernet Adapter",
            "Cisco AnyConnect Virtual Miniport Adapter for Windows x64",
            "OpenVPN Data Channel Offload",
        ] {
            assert_eq!(classify(6, vpn), AdapterKind::Other, "{vpn}");
        }
        assert_eq!(
            classify(6, "Hyper-V Virtual Ethernet Adapter"),
            AdapterKind::Other
        );
        assert_eq!(
            classify(24, "Software Loopback Interface 1"),
            AdapterKind::Other
        );
    }

    #[test]
    fn auto_picks_phone_and_prefers_ethernet_over_wifi() {
        let r = resolve(&typical_pc(), &AdapterOverrides::default());
        assert_eq!(r.mobile.map(|a| a.alias), Some("Ethernet 4".into()));
        assert_eq!(aliases(&r.home), ["Ethernet", "Wi-Fi"]);
    }

    #[test]
    fn unplugged_phone_means_no_mobile() {
        let mut all = typical_pc();
        all[2].up = false;
        let r = resolve(&all, &AdapterOverrides::default());
        assert!(r.mobile.is_none());
        assert_eq!(aliases(&r.home), ["Ethernet", "Wi-Fi"]);
    }

    #[test]
    fn adapter_without_gateway_is_skipped() {
        let mut all = typical_pc();
        all[1].gateway = None;
        let r = resolve(&all, &AdapterOverrides::default());
        assert_eq!(aliases(&r.home), ["Wi-Fi"]);
    }

    #[test]
    fn overrides_win_and_follow_guid_not_alias() {
        let mut all = typical_pc();
        all[2].alias = "Ethernet 7".into(); // phone moved to another USB port
        let o = AdapterOverrides {
            home: vec!["{w}".into()],
            mobile: Some("{P}".into()),
        };
        let r = resolve(&all, &o);
        assert_eq!(r.mobile.map(|a| a.alias), Some("Ethernet 7".into()));
        assert_eq!(aliases(&r.home), ["Wi-Fi"]);
    }

    #[test]
    fn mobile_override_is_never_used_for_home() {
        let o = AdapterOverrides {
            home: vec!["{P}".into(), "{E}".into()],
            mobile: Some("{P}".into()),
        };
        let r = resolve(&typical_pc(), &o);
        assert_eq!(aliases(&r.home), ["Ethernet"]);
    }
}
