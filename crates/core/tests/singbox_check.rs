//! Runs the real `sing-box check` / `rule-set compile` on rendered files.
//! Skipped (passes with a note) when the sing-box binary is not present.

use netroute_core::adapters::{Adapter, AdapterKind, Resolved};
use netroute_core::singbox::{ConfigParams, render_config, render_rule_set};
use std::path::PathBuf;
use std::process::Command;

fn singbox() -> Option<PathBuf> {
    let p = std::env::var_os("NETROUTE_SINGBOX")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../scripts/dl/sing-box-1.14.6-windows-amd64/sing-box.exe")
        });
    p.exists().then_some(p)
}

fn adapter(alias: &str, kind: AdapterKind) -> Adapter {
    Adapter {
        guid: alias.into(),
        alias: alias.into(),
        description: String::new(),
        kind,
        if_index: 1,
        up: true,
        ipv4: None,
        gateway: Some("10.0.0.1".into()),
    }
}

fn run(sb: &PathBuf, args: &[&str]) {
    let out = Command::new(sb).args(args).output().expect("run sing-box");
    assert!(
        out.status.success(),
        "sing-box {args:?} failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn rendered_files_pass_singbox_validation() {
    let Some(sb) = singbox() else {
        eprintln!("sing-box binary not found; skipping");
        return;
    };
    let dir = std::env::temp_dir().join(format!("netroute-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let rules = dir.join("mobile-apps.json");
    let rules_path = rules.to_string_lossy().replace('\\', "/");

    let cases = [
        Resolved {
            home: vec![
                adapter("Ethernet", AdapterKind::Ethernet),
                adapter("Wi-Fi", AdapterKind::Wifi),
            ],
            mobile: Some(adapter("Ethernet 4", AdapterKind::Tether)),
        },
        Resolved {
            home: vec![adapter("Wi-Fi", AdapterKind::Wifi)],
            mobile: None,
        },
    ];
    let excl = vec![
        "155.133.248.0/24".to_string(),
        "162.254.197.0/24".to_string(),
    ];

    for exes in [&["cs2.exe", "Discord.exe"][..], &[][..]] {
        std::fs::write(&rules, render_rule_set(exes).to_string()).expect("write rules");
        run(&sb, &["rule-set", "check", &rules.to_string_lossy()]);
    }
    for r in &cases {
        let cfg = render_config(&ConfigParams {
            adapters: r,
            rule_set_path: &rules_path,
            tun_exclude: &excl,
            api_listen: "127.0.0.1:9090",
            api_secret: "x",
            log_path: None,
        })
        .expect("render");
        let file = dir.join("config.json");
        std::fs::write(&file, cfg.to_string()).expect("write config");
        run(&sb, &["check", "-c", &file.to_string_lossy()]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
