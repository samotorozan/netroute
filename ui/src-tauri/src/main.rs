//! NetRoute desktop app. Runs unprivileged and only talks to the engine over the
//! control pipe; starting the engine is the one action that may show a UAC prompt.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod tray;

use netroute_core::Target;
use netroute_ipc::client::{Client, ClientError};
use netroute_ipc::{Request, State};
use serde::Serialize;
use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, WindowEvent};

const NOT_RUNNING: &str = "not_running";
const SERVICE: &str = "NetRoute";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// One cached pipe connection, reopened when it breaks.
struct Conn(Mutex<Option<Client>>);

fn call(conn: &Conn, req: Request) -> Result<Value, String> {
    let mut g = conn.0.lock().map_err(|e| e.to_string())?;
    for attempt in 0..2 {
        if g.is_none() {
            match Client::connect() {
                Ok(c) => *g = Some(c),
                Err(ClientError::NotRunning) => return Err(NOT_RUNNING.into()),
                Err(e) => return Err(e.to_string()),
            }
        }
        let Some(client) = g.as_mut() else { continue };
        match client.call(req.clone()) {
            Ok(v) => return Ok(v),
            Err(ClientError::Remote(e)) => return Err(e),
            Err(e) => {
                *g = None;
                if attempt == 1 {
                    return Err(e.to_string());
                }
            }
        }
    }
    Err(NOT_RUNNING.into())
}

#[tauri::command(async)]
fn get_state(conn: tauri::State<Conn>) -> Result<Option<State>, String> {
    match call(&conn, Request::GetState) {
        Ok(v) => serde_json::from_value(v)
            .map(Some)
            .map_err(|e| e.to_string()),
        Err(e) if e == NOT_RUNNING => Ok(None),
        Err(e) => Err(e),
    }
}

#[tauri::command(async)]
fn set_enabled(conn: tauri::State<Conn>, enabled: bool) -> Result<(), String> {
    call(&conn, Request::SetEnabled { enabled }).map(drop)
}

#[tauri::command(async)]
fn set_target(
    conn: tauri::State<Conn>,
    exe: String,
    target: Target,
    name: Option<String>,
) -> Result<(), String> {
    call(&conn, Request::SetTarget { exe, target, name }).map(drop)
}

#[tauri::command(async)]
fn remove_app(conn: tauri::State<Conn>, exe: String) -> Result<(), String> {
    call(&conn, Request::RemoveApp { exe }).map(drop)
}

fn netroute_exe() -> Result<PathBuf, String> {
    let p = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("netroute.exe");
    if p.exists() {
        Ok(p)
    } else {
        Err("engine_missing".into())
    }
}

fn sc(args: &[&str]) -> bool {
    Command::new("sc.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| o.status.success())
}

fn store() -> netroute_core::store::Store {
    let base = std::env::var_os("ProgramData").unwrap_or_else(|| "C:\\ProgramData".into());
    netroute_core::store::Store::new(PathBuf::from(base).join("NetRoute"))
}

/// Starts the engine and waits until it answers. Error codes are translated by the front end.
#[tauri::command(async)]
fn start_routing() -> Result<(), String> {
    if Client::connect().is_ok() {
        return Ok(());
    }
    // An installed service starts without a UAC prompt.
    let elevated = if sc(&["start", SERVICE]) {
        None
    } else {
        Some(
            netroute_win::desktop::run_elevated_hidden(&netroute_exe()?, "run")
                .map_err(|e| e.to_string())?,
        )
    };
    for _ in 0..100 {
        if Client::connect().is_ok() {
            return Ok(());
        }
        let wait = Duration::from_millis(100);
        match &elevated {
            Some(p) if p.exit_code(wait).is_some() => break,
            Some(_) => {}
            None => std::thread::sleep(wait),
        }
    }
    Err(std::fs::read_to_string(store().last_error_path())
        .unwrap_or_else(|_| "engine_failed".into()))
}

/// Runs `netroute service <action>` as administrator and waits for it.
fn elevated_service(action: &str) -> Result<(), String> {
    let p =
        netroute_win::desktop::run_elevated_hidden(&netroute_exe()?, &format!("service {action}"))
            .map_err(|e| e.to_string())?;
    match p.exit_code(Duration::from_secs(30)) {
        Some(0) => Ok(()),
        _ => Err("service_failed".into()),
    }
}

#[tauri::command(async)]
fn stop_routing(conn: tauri::State<Conn>) -> Result<(), String> {
    call(&conn, Request::Stop).map(drop)
}

/// Turns "start with Windows" on/off. Without a running engine this needs one UAC
/// prompt, and turning it on also starts the service.
#[tauri::command(async)]
fn set_autostart(conn: tauri::State<Conn>, enabled: bool) -> Result<(), String> {
    match call(&conn, Request::SetAutostart { enabled }) {
        Err(e) if e == NOT_RUNNING => {
            elevated_service(if enabled { "install" } else { "disable" })
        }
        r => r.map(drop),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    enabled: bool,
    autostart: bool,
    apps: Vec<SavedApp>,
}

#[derive(Serialize)]
struct SavedApp {
    exe: String,
    name: String,
    target: Target,
}

/// Saved settings, shown while the engine is not running (the file is world-readable).
#[tauri::command(async)]
fn saved_settings() -> Saved {
    let s = store().load_settings().unwrap_or_default();
    Saved {
        enabled: s.enabled,
        autostart: netroute_win::process::service_start_type(SERVICE) == Some(2),
        apps: s
            .apps
            .into_iter()
            .map(|a| SavedApp {
                name: a
                    .name
                    .unwrap_or_else(|| a.exe.trim_end_matches(".exe").to_owned()),
                exe: a.exe,
                target: a.target,
            })
            .collect(),
    }
}

#[tauri::command]
fn set_language(app: AppHandle, tray: tauri::State<tray::Tray>, lang: String) {
    tray.set_language(&lang);
    tray::refresh(&app);
}

#[derive(Serialize)]
struct Proc {
    exe: String,
    name: String,
}

#[tauri::command(async)]
fn list_processes() -> Vec<Proc> {
    netroute_win::desktop::windowed_apps()
        .into_iter()
        .map(|a| Proc {
            exe: a.exe,
            name: a.name,
        })
        .collect()
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        // First, so a second start only shows the window that is already there.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main(app)
        }))
        .manage(Conn(Mutex::new(None)))
        .manage(tray::Tray::default())
        .invoke_handler(tauri::generate_handler![
            get_state,
            set_enabled,
            set_target,
            remove_app,
            start_routing,
            stop_routing,
            set_autostart,
            set_language,
            list_processes,
            saved_settings
        ])
        .on_window_event(|window, event| {
            // Closing the window leaves NetRoute in the tray; "Quit" is in its menu.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(|app| {
            tray::create(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running NetRoute");
}
