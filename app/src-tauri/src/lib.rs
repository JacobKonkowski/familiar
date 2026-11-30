//! Familiar's window and tray icon: a thin shell over `familiar-runtime`.
//!
//! The runtime's events are forwarded to the window unchanged on the
//! `familiar` channel. Closing the window hides it; the assistant keeps
//! listening until "Exit" is chosen from the tray menu.

use std::sync::Mutex;

use familiar_core::{Config, Event, State, find_home};
use familiar_runtime::Handle;
use serde::Serialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent, Wry};

/// The channel the window listens on.
const EVENTS: &str = "familiar";

/// What the window needs to draw itself when it first loads, since it may
/// open after the events that set these have already gone by.
#[derive(Clone, Serialize)]
struct Status {
    state: State,
    microphone: Option<String>,
    wake_phrase: Option<String>,
    muted: bool,
    error: Option<String>,
}

struct Assistant {
    /// `None` if the runtime could not be started; `status.error` says why.
    handle: Option<Handle>,
    status: Mutex<Status>,
    mute_item: CheckMenuItem<Wry>,
}

#[tauri::command]
fn status(assistant: tauri::State<Assistant>) -> Status {
    assistant.status.lock().unwrap().clone()
}

#[tauri::command]
fn set_muted(assistant: tauri::State<Assistant>, muted: bool) {
    // The runtime answers with a `Muted` event, which updates everything else.
    if let Some(handle) = &assistant.handle {
        handle.set_muted(muted);
    }
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let show = MenuItem::with_id(app, "show", "Show Familiar", true, None::<&str>)?;
            let mute = CheckMenuItem::with_id(app, "mute", "Mute microphone", true, false, None::<&str>)?;
            let exit = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &mute, &exit])?;

            let mut tray = TrayIconBuilder::with_id("familiar")
                .tooltip("Familiar")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_window(app),
                    "mute" => {
                        // The menu item has already toggled its own check mark.
                        let assistant = app.state::<Assistant>();
                        if let (Some(handle), Ok(checked)) = (&assistant.handle, assistant.mute_item.is_checked()) {
                            handle.set_muted(checked);
                        }
                    }
                    "exit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } =
                        event
                    {
                        show_window(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            let mut status =
                Status { state: State::Loading, microphone: None, wake_phrase: None, muted: false, error: None };
            let handle = match start_runtime(app.handle()) {
                Ok(handle) => Some(handle),
                Err(message) => {
                    status.error = Some(message);
                    None
                }
            };
            app.manage(Assistant { handle, status: Mutex::new(status), mute_item: mute });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![status, set_muted])
        .run(tauri::generate_context!())
        .expect("error while running Familiar");
}

fn start_runtime(app: &AppHandle) -> Result<Handle, String> {
    let home = find_home().ok_or("Can't find Familiar's home folder (the one containing `models`).")?;
    let config = Config::load(&home).map_err(|err| err.to_string())?;
    let (handle, events) = familiar_runtime::start(home, config);

    let app = app.clone();
    std::thread::spawn(move || {
        for event in events {
            // Managed just after this thread starts; the first event is
            // seconds away, behind model loading.
            if let Some(assistant) = app.try_state::<Assistant>() {
                let mut status = assistant.status.lock().unwrap();
                match &event {
                    Event::Ready { microphone, wake_phrase } => {
                        status.microphone = Some(microphone.clone());
                        status.wake_phrase = Some(wake_phrase.clone());
                    }
                    Event::State { state } => status.state = *state,
                    Event::Muted { muted } => {
                        status.muted = *muted;
                        let _ = assistant.mute_item.set_checked(*muted);
                    }
                    Event::Error { message } => status.error = Some(message.clone()),
                    Event::MicLevel { .. } | Event::Wake { .. } | Event::Heard { .. } => {}
                }
            }
            let _ = app.emit(EVENTS, &event);
        }
    });
    Ok(handle)
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
