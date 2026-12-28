//! Tray icon and its menu: move apps between networks without opening the window.

use crate::{Conn, call, show_main};
use netroute_core::Target;
use netroute_ipc::{Mode, Request};
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

const TRAY_ID: &str = "main";
const APP_PREFIX: &str = "app:";
const POLL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Lang {
    Tr,
    #[default]
    En,
}

struct Labels {
    header: &'static str,
    start: &'static str,
    stop: &'static str,
    show: &'static str,
    quit: &'static str,
}

impl Lang {
    fn labels(self) -> Labels {
        match self {
            Lang::Tr => Labels {
                header: "Mobil veri kullanan uygulamalar",
                start: "Yönlendirmeyi başlat",
                stop: "Yönlendirmeyi durdur",
                show: "NetRoute'u göster",
                quit: "Çık",
            },
            Lang::En => Labels {
                header: "Apps that use mobile data",
                start: "Start routing",
                stop: "Stop routing",
                show: "Show NetRoute",
                quit: "Quit",
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AppItem {
    exe: String,
    name: String,
    mobile: bool,
}

/// Everything the menu shows. The menu is rebuilt only when this changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Model {
    lang: Lang,
    running: bool,
    apps: Vec<AppItem>,
}

#[derive(Default)]
pub struct Tray {
    lang: Mutex<Lang>,
    shown: Mutex<Option<Model>>,
}

impl Tray {
    pub fn set_language(&self, lang: &str) {
        *self.lang.lock().unwrap_or_else(|p| p.into_inner()) =
            if lang == "tr" { Lang::Tr } else { Lang::En };
    }

    fn language(&self) -> Lang {
        *self.lang.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Clicking a check item changes its mark at once, so draw it again even if nothing moved.
    fn forget(&self) {
        *self.shown.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

/// `&` marks a shortcut letter in Windows menus.
fn menu_text(s: &str) -> String {
    s.replace('&', "&&")
}

fn current(app: &AppHandle) -> Model {
    let lang = app.state::<Tray>().language();
    let item = |exe: String, name: String, target: Target| AppItem {
        exe,
        name,
        mobile: target == Target::Mobile,
    };
    match crate::get_state(app.state::<Conn>()) {
        Ok(Some(s)) => Model {
            lang,
            running: true,
            apps: s
                .apps
                .into_iter()
                .map(|a| item(a.exe, a.name, a.target))
                .collect(),
        },
        _ => Model {
            lang,
            running: false,
            apps: crate::saved_settings()
                .apps
                .into_iter()
                .map(|a| item(a.exe, a.name, a.target))
                .collect(),
        },
    }
}

fn build(app: &AppHandle, m: &Model) -> tauri::Result<Menu<tauri::Wry>> {
    let l = m.lang.labels();
    let menu = Menu::new(app)?;
    if !m.apps.is_empty() {
        menu.append(&MenuItem::with_id(
            app,
            "header",
            l.header,
            false,
            None::<&str>,
        )?)?;
        for a in &m.apps {
            menu.append(&CheckMenuItem::with_id(
                app,
                format!("{APP_PREFIX}{}", a.exe),
                menu_text(&a.name),
                m.running,
                a.mobile,
                None::<&str>,
            )?)?;
        }
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    let (id, text) = if m.running {
        ("stop", l.stop)
    } else {
        ("start", l.start)
    };
    menu.append(&MenuItem::with_id(app, id, text, true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "show", l.show, true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "quit", l.quit, true, None::<&str>)?)?;
    Ok(menu)
}

/// Redraws the menu if something it shows has changed.
fn update(app: &AppHandle) {
    let model = current(app);
    let state = app.state::<Tray>();
    let mut shown = state.shown.lock().unwrap_or_else(|p| p.into_inner());
    if shown.as_ref() == Some(&model) {
        return;
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID)
        && build(app, &model)
            .and_then(|m| tray.set_menu(Some(m)))
            .is_ok()
    {
        *shown = Some(model);
    }
}

/// Like [`update`], without blocking the caller.
pub fn refresh(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || update(&app));
}

/// What a click on a menu item does. Runs on its own thread: it talks to the engine.
fn act(app: &AppHandle, id: &str) {
    let conn = app.state::<Conn>();
    let result = match id {
        "start" => crate::start_routing(),
        "stop" => call(&conn, Request::Stop).map(drop),
        "quit" => {
            // An engine started by the app must not stay behind without a window.
            // The Windows service keeps running: the user asked for that.
            if let Ok(Some(s)) = crate::get_state(app.state::<Conn>())
                && s.mode == Mode::Host
            {
                let _ = call(&conn, Request::Stop);
            }
            app.exit(0);
            return;
        }
        _ => {
            let Some(exe) = id.strip_prefix(APP_PREFIX) else {
                return;
            };
            let mobile = current(app).apps.iter().any(|a| a.exe == exe && a.mobile);
            let target = if mobile { Target::Home } else { Target::Mobile };
            call(
                &conn,
                Request::SetTarget {
                    exe: exe.to_owned(),
                    target,
                    name: None,
                },
            )
            .map(drop)
        }
    };
    if result.is_err() {
        // The window explains what is wrong and offers to start routing.
        show_main(app);
    }
    app.state::<Tray>().forget();
    update(app);
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("NetRoute")
        .menu(&build(app, &Model::default())?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| {
            let (app, id) = (app.clone(), e.id.as_ref().to_owned());
            if id == "show" {
                show_main(&app);
            } else {
                std::thread::spawn(move || act(&app, &id));
            }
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

    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            update(&app);
            std::thread::sleep(POLL);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ampersands_are_shown_not_used_as_shortcuts() {
        assert_eq!(menu_text("Command & Conquer"), "Command && Conquer");
    }

    #[test]
    fn language_codes() {
        let t = Tray::default();
        t.set_language("tr");
        assert_eq!(t.language(), Lang::Tr);
        t.set_language("en");
        assert_eq!(t.language(), Lang::En);
    }
}
