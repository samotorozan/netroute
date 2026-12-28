//! `netroute`: command-line control for NetRoute.
//!
//! `netroute run` (elevated) or the `NetRoute` service runs the engine; the other
//! commands talk to it over the control pipe, or edit the settings file directly
//! when nothing is running.

mod service;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use netroute_core::singbox::{ConfigParams, render_config};
use netroute_core::store::{Store, write_atomic};
use netroute_core::{AdapterKind, Target, resolve};
use netroute_engine::api::Api;
use netroute_engine::{API_LISTEN, Engine, EngineOptions, valve_list};
use netroute_ipc::client::{Client, ClientError};
use netroute_ipc::{Mode, Request};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "netroute",
    version,
    about = "Per-app network routing for Windows"
)]
struct Cli {
    /// Data directory [default: %ProgramData%\NetRoute, or NETROUTE_DIR]
    #[arg(long, global = true)]
    dir: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show network adapters and which ones are used for home and mobile
    Adapters,
    /// Show apps and their network
    List,
    /// Route an app over home or mobile (adds it if new)
    Set {
        /// Process file name, e.g. Discord.exe
        exe: String,
        network: Net,
        /// Display name
        #[arg(long)]
        name: Option<String>,
    },
    /// Remove an app from the list (it goes back to home)
    Remove { exe: String },
    /// Turn routing to mobile on (sing-box keeps running)
    Enable,
    /// Turn routing to mobile off: every app uses home internet
    Disable,
    /// Download the current Valve relay list (CS2 game traffic)
    ValveUpdate,
    /// Write the sing-box config and rule-set for the current adapters
    Render {
        /// Write the config here instead of the data directory
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run routing in this window until Ctrl+C (needs administrator rights)
    Run {
        /// sing-box.exe [default: next to netroute.exe, NETROUTE_SINGBOX, or scripts\dl]
        #[arg(long)]
        singbox: Option<PathBuf>,
    },
    /// Stop routing, however it was started
    Stop,
    /// Show which programs use which network right now (administrator)
    Status,
    /// Print the engine state as the UI sees it (JSON)
    State,
    /// Show the phone adapter's raw traffic counter
    Usage,
    /// Manage the NetRoute Windows service (starts routing with Windows, no UAC)
    Service {
        #[command(subcommand)]
        action: SvcCmd,
    },
}

#[derive(Subcommand)]
enum SvcCmd {
    /// Install and start the service, and start it with Windows (administrator)
    Install {
        /// Allow running from outside Program Files. Unsafe: for development only
        #[arg(long)]
        allow_any_path: bool,
    },
    /// Keep the service installed but do not start it with Windows (administrator)
    Disable,
    /// Start the service if it is set to start with Windows (used by the installer)
    #[command(hide = true)]
    Resume,
    /// Stop and remove the service (administrator)
    Uninstall,
    /// Stop the service
    Stop,
    /// Entry point used by Windows; not for manual use
    Run,
}

#[derive(Clone, Copy, ValueEnum)]
enum Net {
    Home,
    Mobile,
}

impl From<Net> for Target {
    fn from(n: Net) -> Self {
        match n {
            Net::Home => Target::Home,
            Net::Mobile => Target::Mobile,
        }
    }
}

fn data_dir(arg: Option<PathBuf>) -> PathBuf {
    arg.or_else(|| std::env::var_os("NETROUTE_DIR").map(PathBuf::from))
        .unwrap_or_else(|| {
            let base = std::env::var_os("ProgramData").unwrap_or_else(|| "C:\\ProgramData".into());
            PathBuf::from(base).join("NetRoute")
        })
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let store = Store::new(data_dir(cli.dir));
    match cli.cmd {
        Cmd::Adapters => adapters(&store),
        Cmd::List => list(&store),
        Cmd::Set { exe, network, name } => {
            let target: Target = network.into();
            let req = Request::SetTarget {
                exe: exe.clone(),
                target,
                name: name.clone(),
            };
            via_engine_or(req, || {
                let mut s = store.load_settings()?;
                s.set_target(&exe, target);
                if let Some(name) = name
                    && let Some(app) = s.apps.iter_mut().find(|a| a.exe.eq_ignore_ascii_case(&exe))
                {
                    app.name = Some(name);
                }
                Ok(store.save_settings(&s)?)
            })?;
            let net = match network {
                Net::Home => "home",
                Net::Mobile => "mobile",
            };
            println!("{exe} -> {net}");
            Ok(())
        }
        Cmd::Remove { exe } => {
            via_engine_or(Request::RemoveApp { exe: exe.clone() }, || {
                let mut s = store.load_settings()?;
                if !s.remove(&exe) {
                    bail!("{exe} is not in the list");
                }
                Ok(store.save_settings(&s)?)
            })?;
            println!("removed {exe}");
            Ok(())
        }
        Cmd::Enable | Cmd::Disable => {
            let enabled = matches!(cli.cmd, Cmd::Enable);
            via_engine_or(Request::SetEnabled { enabled }, || {
                let mut s = store.load_settings()?;
                s.enabled = enabled;
                Ok(store.save_settings(&s)?)
            })?;
            println!("mobile routing {}", if enabled { "on" } else { "off" });
            Ok(())
        }
        Cmd::State => {
            let state = Client::connect()?.state()?;
            println!("{}", serde_json::to_string_pretty(&state)?);
            Ok(())
        }
        Cmd::Service { action } => {
            use netroute_engine::Autostart;
            let scm = service::ScmAutostart::default();
            match action {
                SvcCmd::Install { allow_any_path } => {
                    let scm = service::ScmAutostart { allow_any_path };
                    scm.enable().map_err(anyhow::Error::msg)?;
                    scm.start().map_err(anyhow::Error::msg)?;
                    println!("NetRoute service installed and started");
                }
                SvcCmd::Disable => {
                    scm.disable().map_err(anyhow::Error::msg)?;
                    println!("NetRoute will not start with Windows");
                }
                SvcCmd::Resume => {
                    if scm.enabled() {
                        scm.start().map_err(anyhow::Error::msg)?;
                    }
                }
                SvcCmd::Uninstall => {
                    if !scm.installed() {
                        println!("the NetRoute service is not installed");
                        return Ok(());
                    }
                    let _ = service::stop();
                    scm.uninstall().map_err(anyhow::Error::msg)?;
                    println!("NetRoute service removed");
                }
                SvcCmd::Stop => {
                    service::stop().map_err(anyhow::Error::msg)?;
                    println!("NetRoute service stopped");
                }
                SvcCmd::Run => service::dispatch().map_err(anyhow::Error::msg)?,
            }
            Ok(())
        }
        Cmd::ValveUpdate => {
            let nets = valve_list::fetch()?;
            store.save_valve_nets(&nets)?;
            println!(
                "{} Valve relay networks saved to {}",
                nets.len(),
                store.valve_path().display()
            );
            Ok(())
        }
        Cmd::Render { out } => render(&store, out),
        Cmd::Run { singbox } => run(store, singbox),
        Cmd::Stop => stop(),
        Cmd::Status => status(&store),
        Cmd::Usage => {
            let r = resolve(
                &netroute_win::adapters::list()?,
                &store.load_settings()?.adapters,
            );
            let m = r.mobile.context("phone is not connected")?;
            let bytes = netroute_win::adapters::octets(m.if_index)?;
            println!(
                "{} ({}): {:.1} MB since it was connected",
                m.alias,
                m.description,
                bytes as f64 / 1e6
            );
            Ok(())
        }
    }
}

fn adapters(store: &Store) -> Result<()> {
    let all = netroute_win::adapters::list()?;
    let r = resolve(&all, &store.load_settings()?.adapters);
    println!(
        "{:<8} {:<28} {:<8} {:<4} {:<16} {:<16} DESCRIPTION",
        "USE", "NAME", "KIND", "UP", "IPV4", "GATEWAY"
    );
    for a in &all {
        let role = if r.mobile.as_ref().is_some_and(|m| m.guid == a.guid) {
            "mobile".to_string()
        } else if let Some(i) = r.home.iter().position(|h| h.guid == a.guid) {
            if i == 0 {
                "home".into()
            } else {
                format!("home#{}", i + 1)
            }
        } else {
            "-".into()
        };
        let kind = match a.kind {
            AdapterKind::Ethernet => "ethernet",
            AdapterKind::Wifi => "wifi",
            AdapterKind::Tether => "phone",
            AdapterKind::Other => "other",
        };
        println!(
            "{:<8} {:<28} {:<8} {:<4} {:<16} {:<16} {}",
            role,
            a.alias,
            kind,
            if a.up { "yes" } else { "no" },
            a.ipv4.as_deref().unwrap_or("-"),
            a.gateway.as_deref().unwrap_or("-"),
            a.description
        );
    }
    if r.mobile.is_none() {
        println!("\nNo phone connected: everything will use home internet.");
    }
    Ok(())
}

fn list(store: &Store) -> Result<()> {
    let s = store.load_settings()?;
    println!("mobile routing: {}", if s.enabled { "on" } else { "off" });
    for a in &s.apps {
        let net = match a.target {
            Target::Home => "home",
            Target::Mobile => "mobile",
        };
        println!(
            "  {:<7} {:<32} {}",
            net,
            a.exe,
            a.name.as_deref().unwrap_or("")
        );
    }
    Ok(())
}

fn render(store: &Store, out: Option<PathBuf>) -> Result<()> {
    let settings = store.load_settings()?;
    let r = resolve(&netroute_win::adapters::list()?, &settings.adapters);

    let nets = match store.load_valve_nets() {
        Ok(n) => n,
        Err(_) => {
            let n = valve_list::fetch().context("no cached Valve list")?;
            store.save_valve_nets(&n)?;
            n
        }
    };
    let rule_set = store.rule_set_path().to_string_lossy().replace('\\', "/");
    let log = store.log_path().to_string_lossy().replace('\\', "/");
    let secret = store.api_secret()?;
    let cfg = render_config(&ConfigParams {
        adapters: &r,
        rule_set_path: &rule_set,
        tun_exclude: &nets,
        api_listen: API_LISTEN,
        api_secret: &secret,
        log_path: Some(&log),
    })?;
    store.write_rule_set(&settings)?;
    let path = out.unwrap_or_else(|| store.config_path());
    write_atomic(&path, serde_json::to_string_pretty(&cfg)?.as_bytes())?;

    let home: Vec<&str> = r.home.iter().map(|a| a.alias.as_str()).collect();
    println!("home:   {}", home.join(" -> "));
    match &r.mobile {
        Some(m) => println!(
            "mobile: {} ({} apps)",
            m.alias,
            settings.mobile_exes().len()
        ),
        None => println!("mobile: phone not connected"),
    }
    println!("valve:  {} relay networks kept out of the TUN", nets.len());
    println!("wrote   {}", path.display());
    Ok(())
}

fn find_singbox(arg: Option<PathBuf>) -> Option<PathBuf> {
    let next_to_exe = std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.join("sing-box.exe")));
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts/dl/sing-box-1.14.6-windows-amd64/sing-box.exe");
    [
        arg,
        next_to_exe,
        std::env::var_os("NETROUTE_SINGBOX").map(PathBuf::from),
        Some(repo),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.exists())
}

fn run(store: Store, singbox: Option<PathBuf>) -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    // Ctrl+C, Ctrl+Break and closing the console window all end up here.
    ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst))?;
    start_engine_in(Mode::Host, store, singbox, stop)
}

/// Runs the engine with the default data directory (used by the service).
pub(crate) fn start_engine(
    mode: Mode,
    singbox: Option<PathBuf>,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    start_engine_in(mode, Store::new(data_dir(None)), singbox, stop)
}

fn start_engine_in(
    mode: Mode,
    store: Store,
    singbox: Option<PathBuf>,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    let error_file = store.last_error_path();
    let _ = std::fs::remove_file(&error_file);
    run_engine(mode, store, singbox, stop).inspect_err(|e| {
        let _ = std::fs::write(&error_file, format!("{e:#}"));
    })
}

fn run_engine(
    mode: Mode,
    store: Store,
    singbox: Option<PathBuf>,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    let singbox = find_singbox(singbox).context("sing-box.exe not found (use --singbox)")?;
    let dir = store.dir().display().to_string();
    let engine = Engine::new(EngineOptions {
        store,
        singbox,
        stop,
        mode,
        autostart: Arc::new(service::ScmAutostart::default()),
        pipe_name: netroute_ipc::PIPE_NAME.to_owned(),
    })?;
    println!("NetRoute running. Data: {dir}");
    println!("Change apps from another window: netroute set <exe> mobile|home. Ctrl+C to stop.");
    engine.run()
}

/// Sends `req` to the running engine; if none is running, applies `offline` to the files.
fn via_engine_or(req: Request, offline: impl FnOnce() -> Result<()>) -> Result<()> {
    match Client::connect() {
        Ok(mut c) => {
            c.call(req)?;
            Ok(())
        }
        Err(ClientError::NotRunning) => offline(),
        Err(e) => Err(e.into()),
    }
}

/// Asks the engine to stop and waits until its process is gone, so its files can be replaced.
fn stop() -> Result<()> {
    match Client::connect() {
        Ok(mut c) => {
            c.call(Request::Stop)?;
        }
        Err(ClientError::NotRunning) => {
            println!("routing is not running");
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    }
    for _ in 0..100 {
        if !netroute_win::probe::another_is_running("netroute.exe") {
            println!("stopped");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    bail!("the engine is still shutting down")
}

fn status(store: &Store) -> Result<()> {
    let secret = store.read_api_secret().map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => anyhow::anyhow!("needs administrator rights"),
        _ => anyhow::anyhow!("routing has not been started yet"),
    })?;
    let api = Api::new(API_LISTEN, &secret);
    let conns = api
        .connections()
        .context("routing is not running (no answer from sing-box's local API)")?;

    // (network, process) -> (connections, bytes)
    let mut rows: BTreeMap<(&str, &str), (u32, u64)> = BTreeMap::new();
    for c in &conns {
        let net = if c.on_mobile() { "mobile" } else { "home" };
        let exe = if c.exe.is_empty() {
            "?"
        } else {
            c.exe.as_str()
        };
        let e = rows.entry((net, exe)).or_default();
        e.0 += 1;
        e.1 += c.bytes;
    }
    println!(
        "{:<7} {:<36} {:>5} {:>10}",
        "NET", "PROCESS", "CONN", "TRAFFIC"
    );
    for ((net, exe), (n, bytes)) in &rows {
        println!(
            "{:<7} {:<36} {:>5} {:>8.1} MB",
            net,
            exe,
            n,
            *bytes as f64 / 1e6
        );
    }
    Ok(())
}
