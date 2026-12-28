//! NetRoute desktop app. Runs unprivileged and only talks to the engine over the
//! control pipe; starting the engine is the one action that may show a UAC prompt.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use netroute_core::Target;
use netroute_ipc::client::{Client, ClientError};
use netroute_ipc::{Request, State};
use serde::Serialize;
use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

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
        Err(format!("netroute.exe bulunamadı: {}", p.display()))
    }
}

fn sc(args: &[&str]) -> bool {
    Command::new("sc.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// `running`, `service-started` or `launched` (UAC prompt shown).
#[tauri::command(async)]
fn start_routing() -> Result<String, String> {
    if Client::connect().is_ok() {
        return Ok("running".into());
    }
    if sc(&["query", SERVICE]) && sc(&["start", SERVICE]) {
        return Ok("service-started".into());
    }
    netroute_win::desktop::run_elevated_hidden(&netroute_exe()?, "run")
        .map_err(|e| e.to_string())?;
    Ok("launched".into())
}

#[tauri::command(async)]
fn stop_routing(conn: tauri::State<Conn>) -> Result<(), String> {
    call(&conn, Request::Stop).map(drop)
}

/// Turns "start with Windows" on/off. Without a running engine, turning it on
/// installs the service directly (one UAC prompt).
#[tauri::command(async)]
fn set_autostart(conn: tauri::State<Conn>, enabled: bool) -> Result<(), String> {
    match call(&conn, Request::SetAutostart { enabled }) {
        Err(e) if e == NOT_RUNNING && enabled => {
            netroute_win::desktop::run_elevated_hidden(&netroute_exe()?, "service install")
                .map_err(|e| e.to_string())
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
    let dir = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\ProgramData"))
        .join("NetRoute");
    let s = netroute_core::store::Store::new(dir)
        .load_settings()
        .unwrap_or_default();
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
        .manage(Conn(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
            get_state,
            set_enabled,
            set_target,
            remove_app,
            start_routing,
            stop_routing,
            set_autostart,
            list_processes,
            saved_settings
        ])
        .setup(|app| {
            let show = MenuItem::with_id(app, "show", "Göster", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Çık", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("NetRoute")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "show" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = e
                    {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running NetRoute");
}
