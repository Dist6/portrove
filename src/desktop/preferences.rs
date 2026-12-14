use crate::{Endpoint, http};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{
    AppHandle, Manager, WebviewWindow, WindowEvent, Wry,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub quit_on_close: bool,
    pub release_window_on_close: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            quit_on_close: false,
            release_window_on_close: true,
        }
    }
}

#[derive(Deserialize)]
pub struct PreferenceUpdate {
    pub quit_on_close: Option<bool>,
    pub release_window_on_close: Option<bool>,
}

#[derive(Clone, Copy)]
pub struct WindowSize {
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
}

pub struct Desktop {
    pub data: PathBuf,
    preferences: Mutex<Preferences>,
    window_size: Mutex<WindowSize>,
    opening: AtomicBool,
    quitting: AtomicBool,
}

impl Desktop {
    pub fn new(data: PathBuf) -> Self {
        let preferences = fs::read(data.join("window-settings.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            data,
            preferences: Mutex::new(preferences),
            window_size: Mutex::new(WindowSize {
                width: 1200.0,
                height: 780.0,
                maximized: false,
            }),
            opening: AtomicBool::new(false),
            quitting: AtomicBool::new(false),
        }
    }

    pub fn get(&self) -> Preferences {
        *self.preferences.lock().unwrap()
    }

    pub fn set(&self, update: PreferenceUpdate) -> Result<Preferences, String> {
        let mut current = self.preferences.lock().unwrap();
        let prefs = Preferences {
            quit_on_close: update.quit_on_close.unwrap_or(current.quit_on_close),
            release_window_on_close: update
                .release_window_on_close
                .unwrap_or(current.release_window_on_close),
        };
        let temporary = self
            .data
            .join(format!("window-settings-{}.tmp", std::process::id()));
        fs::create_dir_all(&self.data)
            .and_then(|_| fs::write(&temporary, serde_json::to_vec(&prefs)?))
            .and_then(|_| fs::rename(temporary, self.data.join("window-settings.json")))
            .map_err(|error| error.to_string())?;
        *current = prefs;
        Ok(prefs)
    }

    pub fn window_size(&self) -> WindowSize {
        *self.window_size.lock().unwrap()
    }

    fn remember_window(&self, window: &WebviewWindow<Wry>) {
        let mut saved = self.window_size.lock().unwrap();
        saved.maximized = window.is_maximized().unwrap_or(false);
        if !saved.maximized
            && !window.is_minimized().unwrap_or(false)
            && let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor())
        {
            let size = size.to_logical::<f64>(scale);
            saved.width = size.width.max(360.0);
            saved.height = size.height.max(420.0);
        }
    }

    fn quit(self: &Arc<Self>, handle: &AppHandle) {
        if self.quitting.swap(true, Ordering::Relaxed) {
            return;
        }
        let desktop = self.clone();
        let handle = handle.clone();
        std::thread::spawn(move || {
            if let Ok(endpoint) = Endpoint::read(Path::new(&desktop.data)) {
                let _ = http::client(&endpoint, "POST", "/api/shutdown", None);
            }
            handle.exit(0);
        });
    }
}

pub fn connect_tray(app: &AppHandle, desktop: Arc<Desktop>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Portrove", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Portrove", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let menu_desktop = desktop.clone();
    let mut tray = TrayIconBuilder::with_id("portrove")
        .menu(&menu)
        .tooltip("Portrove")
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => show(app, &menu_desktop),
            "quit" => menu_desktop.quit(app),
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show(tray.app_handle(), &desktop);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn connect_window(window: &WebviewWindow<Wry>, desktop: Arc<Desktop>) {
    let app = window.app_handle().clone();
    let hidden = AtomicBool::new(false);
    window.on_window_event(move |event| {
        let Some(window) = app.get_webview_window(super::WINDOW) else {
            return;
        };
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let prefs = desktop.get();
            if prefs.quit_on_close {
                desktop.quit(&app);
            } else {
                if prefs.release_window_on_close {
                    desktop.remember_window(&window);
                    if window.destroy().is_ok() {
                        return;
                    }
                }
                let _ = window.hide();
                hidden.store(true, Ordering::Relaxed);
                notify_visibility(&window, true);
            }
        }
        if matches!(event, WindowEvent::Resized(_) | WindowEvent::Focused(_)) {
            let is_hidden =
                !window.is_visible().unwrap_or(true) || window.is_minimized().unwrap_or(false);
            if hidden.swap(is_hidden, Ordering::Relaxed) != is_hidden {
                notify_visibility(&window, is_hidden);
            }
        }
    });
}

fn show(app: &AppHandle, desktop: &Arc<Desktop>) {
    if desktop.quitting.load(Ordering::Relaxed) {
        return;
    }
    if let Some(window) = app.get_webview_window(super::WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        notify_visibility(&window, false);
    } else if !desktop.opening.swap(true, Ordering::AcqRel) {
        let app = app.clone();
        let desktop = desktop.clone();
        // Creating the WebView on a worker avoids re-entering WebView2 from the tray event.
        std::thread::spawn(move || {
            let result = super::create_window(&app, desktop.clone());
            desktop.opening.store(false, Ordering::Release);
            if let Err(error) = result {
                eprintln!("Could not reopen the Portrove window: {error}");
            }
        });
    }
}

fn notify_visibility(window: &WebviewWindow<Wry>, hidden: bool) {
    let _ = window.eval(format!(
        "dispatchEvent(new CustomEvent('portrove:visibility', {{detail:{hidden}}}));"
    ));
}
