//! The engine: reconcile loop (sing-box, Valve routes, phone metric), metrics thread,
//! and the IPC server the UI talks to.

use crate::api::Api;
use crate::plan::{ConfigKey, ValveRoute, desired, moved_apps};
use crate::shared::{Shared, Traffic, build_state};
use crate::stats::Rates;
use crate::valve_list;
use anyhow::{Context, Result, bail};
use netroute_core::adapters::{Resolved, resolve};
use netroute_core::settings::Settings;
use netroute_core::singbox::{ConfigParams, render_config};
use netroute_core::store::{Store, write_atomic};
use netroute_ipc::server::Server;
use netroute_ipc::{Handler, Mode, Problem, ProblemCode, Request};
use netroute_win::probe::{Pinger, running_exes};
use netroute_win::process::{KillOnCloseJob, local_now};
use netroute_win::{adapters, routes, security};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const API_LISTEN: &str = "127.0.0.1:9090";
const TICK: Duration = Duration::from_secs(2);
const METRICS_EVERY: Duration = Duration::from_secs(1);
const USAGE_SAVE_EVERY: Duration = Duration::from_secs(30);
const PING_TARGET: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);
const PING_TIMEOUT_MS: u32 = 800;
/// Keeps the phone from becoming Windows' default route.
const PHONE_METRIC: u32 = 100;
const VALVE_ROUTE_METRIC: u32 = 1;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The Windows service that runs the engine at boot.
pub trait Autostart: Send + Sync {
    fn enabled(&self) -> bool;
    /// Installs the service if needed and makes it start with Windows.
    fn enable(&self) -> Result<(), String>;
    /// Keeps the service installed (so it can start without UAC) but not at boot.
    fn disable(&self) -> Result<(), String>;
    /// Starts the installed service (used to hand over from the elevated host).
    fn start(&self) -> Result<(), String>;
}

pub struct EngineOptions {
    pub store: Store,
    pub singbox: PathBuf,
    pub stop: Arc<AtomicBool>,
    pub mode: Mode,
    pub autostart: Arc<dyn Autostart>,
    pub pipe_name: String,
}

fn log(msg: impl AsRef<str>) {
    println!("{}  {}", local_now().1, msg.as_ref());
}

fn lock(sh: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    // A panicking holder must not take the whole engine down.
    sh.lock().unwrap_or_else(|p| p.into_inner())
}

/// Wakes the engine loop early (after a settings change).
#[derive(Default)]
struct Wake {
    flag: Mutex<bool>,
    cv: Condvar,
}

impl Wake {
    fn notify(&self) {
        *self.flag.lock().unwrap_or_else(|p| p.into_inner()) = true;
        self.cv.notify_all();
    }

    fn wait(&self, timeout: Duration) {
        let g = self.flag.lock().unwrap_or_else(|p| p.into_inner());
        let (mut g, _) = self
            .cv
            .wait_timeout_while(g, timeout, |woken| !*woken)
            .unwrap_or_else(|p| p.into_inner());
        *g = false;
    }
}

pub struct Engine {
    o: EngineOptions,
    api: Api,
    job: KillOnCloseJob,
    shared: Arc<Mutex<Shared>>,
    wake: Arc<Wake>,
    handover: Arc<AtomicBool>,
    child: Option<Child>,
    running_config: Option<ConfigKey>,
    valve_route: Option<ValveRoute>,
    valve_nets: Vec<String>,
    /// Filled by the download thread, taken by the loop.
    new_valve_nets: Arc<Mutex<Option<Vec<String>>>>,
    phone_metric_set_for: Option<String>,
    settings: Settings,
    restart_after: Instant,
    backoff: Duration,
}

impl Engine {
    pub fn new(o: EngineOptions) -> Result<Self> {
        if !netroute_win::process::is_admin() {
            bail!("needs administrator rights (TUN adapter and routes)");
        }
        if !o.singbox.exists() {
            bail!("sing-box not found at {}", o.singbox.display());
        }
        // Before anything is read: other users must not be able to change our files.
        security::protect_data_dir(o.store.dir(), &o.store.private_dir())
            .context("protecting the data directory")?;
        let api = Api::new(API_LISTEN, &o.store.api_secret()?);
        if api.alive() {
            bail!("another NetRoute/sing-box is already running on {API_LISTEN}");
        }
        let settings = o.store.load_settings()?;
        let mut sh = Shared::new(o.mode, settings.clone());
        sh.autostart = o.autostart.enabled();
        sh.usage = std::fs::read_to_string(o.store.usage_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Ok(Self {
            api,
            job: KillOnCloseJob::new()?,
            shared: Arc::new(Mutex::new(sh)),
            wake: Arc::new(Wake::default()),
            handover: Arc::new(AtomicBool::new(false)),
            child: None,
            running_config: None,
            valve_route: None,
            valve_nets: o.store.load_valve_nets().unwrap_or_default(),
            new_valve_nets: Arc::default(),
            phone_metric_set_for: None,
            settings,
            restart_after: Instant::now(),
            backoff: Duration::from_secs(2),
            o,
        })
    }

    /// Runs until stopped (stop flag or IPC `stop`), then cleans up.
    pub fn run(mut self) -> Result<()> {
        // IPC server first: it refuses to start if another engine owns the pipe.
        let server = Arc::new(Server::new(&self.o.pipe_name));
        let handler: Arc<dyn Handler> = Arc::new(EngineHandler {
            store: self.o.store.clone(),
            shared: self.shared.clone(),
            wake: self.wake.clone(),
            stop: self.o.stop.clone(),
            handover: self.handover.clone(),
            autostart: self.o.autostart.clone(),
            edit: Mutex::new(()),
        });
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let srv = server.clone();
        let server_thread = std::thread::spawn(move || {
            let r = srv.serve(handler);
            let _ = ready_tx.send(r.as_ref().map_err(|e| e.to_string()).err());
            r
        });
        if let Ok(Some(e)) = ready_rx.recv_timeout(Duration::from_millis(300)) {
            bail!("cannot open the control pipe (another NetRoute running?): {e}");
        }

        if !self.valve_nets.is_empty() {
            match routes::delete_many(&self.valve_nets) {
                Ok(0) => {}
                Ok(n) => log(format!("removed {n} leftover Valve routes")),
                Err(e) => log(format!("could not clean old routes: {e}")),
            }
        }
        self.o.store.write_rule_set(&self.settings)?;

        let metrics = {
            let (shared, api, stop, store) = (
                self.shared.clone(),
                self.api.clone(),
                self.o.stop.clone(),
                self.o.store.clone(),
            );
            std::thread::spawn(move || metrics_loop(&shared, &api, &stop, &store))
        };

        // Not joined on shutdown: it may be waiting for the network.
        {
            let (store, stop) = (self.o.store.clone(), self.o.stop.clone());
            let (slot, wake) = (self.new_valve_nets.clone(), self.wake.clone());
            std::thread::spawn(move || {
                valve_list::keep_fresh(&store, &stop, |nets| {
                    log(format!("Valve list updated: {} networks", nets.len()));
                    *slot.lock().unwrap_or_else(|p| p.into_inner()) = Some(nets);
                    wake.notify();
                });
            });
        }

        while !self.o.stop.load(Ordering::SeqCst) {
            if let Err(e) = self.tick() {
                log(format!("error: {e:#}"));
                lock(&self.shared).problem = Some(Problem {
                    code: ProblemCode::Internal,
                    detail: Some(format!("{e:#}")),
                });
            }
            self.wake.wait(TICK);
        }

        self.shutdown();
        server.stop();
        let _ = server_thread.join();
        let _ = metrics.join();
        if self.handover.load(Ordering::SeqCst) {
            match self.o.autostart.start() {
                Ok(()) => log("handed over to the NetRoute service"),
                Err(e) => log(format!("could not start the service: {e}")),
            }
        }
        Ok(())
    }

    fn tick(&mut self) -> Result<()> {
        // A first list is used at once. A refreshed one waits for the next start,
        // because applying it restarts sing-box and drops open connections.
        let new_nets = self
            .new_valve_nets
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(nets) = new_nets
            && self.valve_nets.is_empty()
        {
            self.valve_nets = nets;
            self.running_config = None;
        }

        let all = adapters::list()?;
        let new_settings = self.o.store.load_settings().unwrap_or_else(|e| {
            log(format!("settings unreadable, keeping previous: {e}"));
            self.settings.clone()
        });
        let r = resolve(&all, &new_settings.adapters);
        let want = desired(&new_settings, &r);

        if let Some(m) = &r.mobile
            && self.phone_metric_set_for.as_deref() != Some(&m.guid)
        {
            match routes::set_interface_metric(m.if_index, PHONE_METRIC) {
                Ok(()) => log(format!(
                    "phone connected: {} (metric {PHONE_METRIC})",
                    m.alias
                )),
                Err(e) => log(format!("could not set phone metric: {e}")),
            }
            self.phone_metric_set_for = Some(m.guid.clone());
        } else if r.mobile.is_none() && self.phone_metric_set_for.take().is_some() {
            log("phone disconnected: everything uses home internet");
        }

        if let Some(c) = &mut self.child
            && c.try_wait()?.is_some()
        {
            log("sing-box stopped unexpectedly");
            self.child = None;
            self.running_config = None;
        }
        let mut problem = None;
        if r.home.is_empty() {
            problem = Some(Problem {
                code: ProblemCode::NoHome,
                detail: None,
            });
        } else if self.running_config.as_ref() != Some(&want.config) {
            if Instant::now() >= self.restart_after {
                match self.start_singbox(&r) {
                    Ok(()) => {
                        self.running_config = Some(want.config.clone());
                        self.backoff = Duration::from_secs(2);
                    }
                    Err(e) => {
                        log(format!(
                            "sing-box start failed: {e:#}; retry in {}s",
                            self.backoff.as_secs()
                        ));
                        problem = Some(Problem {
                            code: ProblemCode::SingboxFailed,
                            detail: Some(format!("{e:#}")),
                        });
                        self.restart_after = Instant::now() + self.backoff;
                        self.backoff = (self.backoff * 2).min(Duration::from_secs(60));
                    }
                }
            } else {
                problem = lock(&self.shared).problem.clone();
            }
        }

        if new_settings != self.settings {
            self.o.store.write_rule_set(&new_settings)?;
            let moved = moved_apps(&self.settings, &new_settings);
            if !moved.is_empty() && self.child.is_some() {
                std::thread::sleep(Duration::from_millis(300)); // let sing-box reload the rule-set
                match self.api.close_for(&moved) {
                    Ok(n) => log(format!(
                        "moved {}: closed {n} connections",
                        moved.join(", ")
                    )),
                    Err(e) => log(format!("could not close connections: {e}")),
                }
            }
            self.settings = new_settings.clone();
        }

        self.sync_valve(want.valve_route);

        let mut sh = lock(&self.shared);
        sh.settings = new_settings;
        sh.resolved = r;
        sh.problem = problem;
        Ok(())
    }

    fn start_singbox(&mut self, r: &Resolved) -> Result<()> {
        self.stop_singbox();
        let store = &self.o.store;
        let rule_set = store.rule_set_path().to_string_lossy().replace('\\', "/");
        let log_path = store.log_path().to_string_lossy().replace('\\', "/");
        let secret = store.api_secret()?;
        let cfg = render_config(&ConfigParams {
            adapters: r,
            rule_set_path: &rule_set,
            tun_exclude: &self.valve_nets,
            api_listen: API_LISTEN,
            api_secret: &secret,
            log_path: Some(&log_path),
        })?;
        let path = store.config_path();
        write_atomic(&path, serde_json::to_string_pretty(&cfg)?.as_bytes())?;

        let check = Command::new(&self.o.singbox)
            .args(["check", "-c"])
            .arg(&path)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .context("running sing-box check")?;
        if !check.status.success() {
            bail!(
                "config rejected: {}",
                String::from_utf8_lossy(&check.stderr).trim()
            );
        }

        let child = Command::new(&self.o.singbox)
            .args(["run", "-c"])
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("starting sing-box")?;
        if let Err(e) = self.job.assign(&child) {
            log(format!(
                "warning: sing-box not tied to NetRoute's lifetime: {e}"
            ));
        }
        self.child = Some(child);

        let home: Vec<&str> = r.home.iter().map(|a| a.alias.as_str()).collect();
        let mobile = r
            .mobile
            .as_ref()
            .map_or("not connected", |m| m.alias.as_str());
        log(format!(
            "sing-box running · home: {} · mobile: {mobile}",
            home.join(" -> ")
        ));
        Ok(())
    }

    fn stop_singbox(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn sync_valve(&mut self, want: Option<ValveRoute>) {
        if want == self.valve_route || self.valve_nets.is_empty() {
            return;
        }
        if self.valve_route.take().is_some() {
            match routes::delete_many(&self.valve_nets) {
                Ok(n) => log(format!("Valve routes removed ({n})")),
                Err(e) => log(format!("could not remove Valve routes: {e}")),
            }
        }
        if let Some(v) = want {
            let Ok(gw) = v.gateway.parse() else {
                log(format!("bad phone gateway {}", v.gateway));
                return;
            };
            let failed = self
                .valve_nets
                .iter()
                .filter(|n| routes::add(n, v.if_index, gw, VALVE_ROUTE_METRIC).is_err())
                .count();
            log(format!(
                "Valve game traffic -> phone: {} routes{}",
                self.valve_nets.len() - failed,
                if failed > 0 {
                    format!(", {failed} failed")
                } else {
                    String::new()
                }
            ));
            self.valve_route = Some(v);
        }
    }

    fn shutdown(&mut self) {
        log("stopping…");
        self.stop_singbox();
        self.sync_valve(None);
        save_usage(&self.shared, &self.o.store);
        log("stopped; routing is back to normal Windows behaviour");
    }
}

fn save_usage(shared: &Mutex<Shared>, store: &Store) {
    let text = serde_json::to_string(&lock(shared).usage);
    if let Ok(text) = text {
        let _ = write_atomic(&store.usage_path(), text.as_bytes());
    }
}

/// Once a second: ping per network, adapter rates, per-app traffic, running processes, usage.
fn metrics_loop(shared: &Mutex<Shared>, api: &Api, stop: &AtomicBool, store: &Store) {
    let pinger = Pinger::new();
    let mut net_rates: Rates<String> = Rates::default();
    let mut conn_down: Rates<String> = Rates::default();
    let mut conn_up: Rates<String> = Rates::default();
    let mut last = Instant::now();
    let mut ping_for: [Option<String>; 2] = [None, None];
    let mut usage_saved = Instant::now();
    let mut usage_guid: Option<String> = None;
    let mut n: u64 = 0;

    while !stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        let secs = last.elapsed().as_secs_f64();
        last = Instant::now();
        let r = lock(shared).resolved.clone();

        // Ping from each network's primary adapter.
        let pings: Vec<(Option<String>, Option<u32>)> = [r.home.first(), r.mobile.as_ref()]
            .into_iter()
            .map(|a| {
                let Some(a) = a else { return (None, None) };
                let src = a.ipv4.as_deref().and_then(|s| s.parse().ok());
                let rtt = match (&pinger, src) {
                    (Some(p), Some(src)) => p.ping(src, PING_TARGET, PING_TIMEOUT_MS),
                    _ => None,
                };
                (Some(a.guid.clone()), rtt)
            })
            .collect();

        // Adapter byte counters: home = sum of home adapters.
        let mut counters = HashMap::new();
        let sum = |list: &[&netroute_core::Adapter]| -> Option<(u64, u64)> {
            let mut total = (0u64, 0u64);
            for a in list {
                let (i, o) = adapters::octets_in_out(a.if_index).ok()?;
                total = (total.0 + i, total.1 + o);
            }
            Some(total)
        };
        let home_list: Vec<&netroute_core::Adapter> = r.home.iter().collect();
        let mobile_list: Vec<&netroute_core::Adapter> = r.mobile.iter().collect();
        for (key, list) in [("home", &home_list), ("mobile", &mobile_list)] {
            if !list.is_empty()
                && let Some((i, o)) = sum(list)
            {
                counters.insert(format!("{key}-in"), i);
                counters.insert(format!("{key}-out"), o);
            }
        }
        let rates = net_rates.update(&counters, secs);
        let rate = |k: &str| rates.get(k).copied().unwrap_or(0);

        // Per-app traffic from sing-box.
        let mut apps: HashMap<String, Traffic> = HashMap::new();
        if let Ok(conns) = api.connections() {
            let down: HashMap<String, u64> =
                conns.iter().map(|c| (c.id.clone(), c.download)).collect();
            let up: HashMap<String, u64> = conns.iter().map(|c| (c.id.clone(), c.upload)).collect();
            let (d, u) = (conn_down.update(&down, secs), conn_up.update(&up, secs));
            for c in conns.iter().filter(|c| !c.exe.is_empty()) {
                let t = apps.entry(c.exe.clone()).or_default();
                t.connections += 1;
                t.down_bps += d.get(&c.id).copied().unwrap_or(0);
                t.up_bps += u.get(&c.id).copied().unwrap_or(0);
            }
        }
        let running = n.is_multiple_of(3).then(running_exes);
        let mobile_raw = r.mobile.as_ref().and_then(|m| {
            adapters::octets(m.if_index)
                .ok()
                .map(|raw| (m.guid.clone(), raw))
        });

        {
            let mut sh = lock(shared);
            for (i, (guid, rtt)) in pings.into_iter().enumerate() {
                let m = if i == 0 { &mut sh.home } else { &mut sh.mobile };
                if guid != ping_for[i] {
                    m.ping.clear();
                    ping_for[i] = guid.clone();
                }
                if guid.is_some() {
                    m.ping.push(rtt);
                }
            }
            sh.home.down_bps = rate("home-in");
            sh.home.up_bps = rate("home-out");
            sh.mobile.down_bps = rate("mobile-in");
            sh.mobile.up_bps = rate("mobile-out");
            sh.apps = apps;
            if let Some(running) = running {
                sh.running = running;
            }
            if let Some((guid, raw)) = mobile_raw {
                if usage_guid.as_deref() != Some(&guid) {
                    sh.usage.reset_baseline();
                    usage_guid = Some(guid);
                }
                sh.usage.record(raw, &local_now().0);
            }
        }
        if usage_saved.elapsed() >= USAGE_SAVE_EVERY {
            save_usage(shared, store);
            usage_saved = Instant::now();
        }

        n += 1;
        if let Some(rest) = METRICS_EVERY.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

struct EngineHandler {
    store: Store,
    shared: Arc<Mutex<Shared>>,
    wake: Arc<Wake>,
    stop: Arc<AtomicBool>,
    handover: Arc<AtomicBool>,
    autostart: Arc<dyn Autostart>,
    /// Serializes load-modify-save of the settings file.
    edit: Mutex<()>,
}

impl EngineHandler {
    fn edit(&self, f: impl FnOnce(&mut Settings) -> Result<(), String>) -> Result<Value, String> {
        let _g = self.edit.lock().unwrap_or_else(|p| p.into_inner());
        let mut s = self.store.load_settings().map_err(|e| e.to_string())?;
        f(&mut s)?;
        self.store.save_settings(&s).map_err(|e| e.to_string())?;
        lock(&self.shared).settings = s;
        self.wake.notify();
        Ok(json!({ "ok": true }))
    }
}

impl Handler for EngineHandler {
    fn handle(&self, request: Request) -> Result<Value, String> {
        match request {
            Request::GetState => {
                serde_json::to_value(build_state(&lock(&self.shared))).map_err(|e| e.to_string())
            }
            Request::SetEnabled { enabled } => self.edit(|s| {
                s.enabled = enabled;
                Ok(())
            }),
            Request::SetTarget { exe, target, name } => {
                if exe.trim().is_empty() || exe.contains(['\\', '/']) {
                    return Err("exe must be a file name like Discord.exe".into());
                }
                self.edit(|s| {
                    s.set_target(&exe, target);
                    if let Some(name) = name
                        && let Some(a) =
                            s.apps.iter_mut().find(|a| a.exe.eq_ignore_ascii_case(&exe))
                    {
                        a.name = Some(name);
                    }
                    Ok(())
                })
            }
            Request::RemoveApp { exe } => self.edit(|s| {
                if s.remove(&exe) {
                    Ok(())
                } else {
                    Err(format!("{exe} is not in the list"))
                }
            }),
            Request::SetAutostart { enabled } => {
                let mode = lock(&self.shared).mode;
                if enabled {
                    self.autostart.enable()?;
                    if mode == Mode::Host {
                        // Hand over: this host exits and starts the service after cleanup.
                        self.handover.store(true, Ordering::SeqCst);
                        self.stop.store(true, Ordering::SeqCst);
                        self.wake.notify();
                    }
                } else {
                    self.autostart.disable()?;
                }
                lock(&self.shared).autostart = enabled;
                Ok(json!({ "ok": true, "handover": enabled && mode == Mode::Host }))
            }
            Request::Stop => {
                self.stop.store(true, Ordering::SeqCst);
                self.wake.notify();
                Ok(json!({ "ok": true }))
            }
        }
    }
}
