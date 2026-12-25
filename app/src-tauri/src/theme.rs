//! The light and the dark look. Each window gets its theme from here, and the pages follow it with
//! `prefers-color-scheme`, so they need no code of their own and never start in the wrong colors.

use butterfile_core::Theme;
use tauri::{AppHandle, Manager, State, WebviewWindowBuilder, Window, WindowEvent, window::Color};

use crate::session::{Answer, App};

fn chosen(app: &AppHandle) -> Theme {
    app.state::<App>().store().map(|store| store.get().theme).unwrap_or_default()
}

/// `None` follows the operating system.
pub fn wanted(app: &AppHandle) -> Option<tauri::Theme> {
    match chosen(app) {
        Theme::Dark => Some(tauri::Theme::Dark),
        Theme::Light => Some(tauri::Theme::Light),
        Theme::System => None,
    }
}

/// `--bg` in `app.css`. Shown before the page is drawn and at the edges while resizing.
fn color(theme: tauri::Theme) -> Color {
    match theme {
        tauri::Theme::Light => Color(0xff, 0xff, 0xff, 0xff),
        _ => Color(0x1e, 0x1f, 0x23, 0xff),
    }
}

/// The background for a window that is about to open.
pub fn background(app: &AppHandle) -> Color {
    let shown = || app.get_webview_window("main").and_then(|window| window.theme().ok());
    color(wanted(app).or_else(shown).unwrap_or(tauri::Theme::Dark))
}

pub fn open_main(app: &tauri::App) -> tauri::Result<()> {
    let handle = app.handle();
    let window = WebviewWindowBuilder::from_config(handle, &app.config().app.windows[0])?
        .theme(wanted(handle))
        .background_color(background(handle))
        .build()?;
    window.set_background_color(Some(background(handle)))
}

/// Also called when the operating system switches.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::ThemeChanged(theme) = event
        && let Some(window) = window.app_handle().get_webview_window(window.label())
    {
        let _ = window.set_background_color(Some(color(*theme)));
    }
}

#[tauri::command]
pub fn theme(handle: AppHandle) -> Theme {
    chosen(&handle)
}

#[tauri::command]
pub async fn set_theme(handle: AppHandle, app: State<'_, App>, theme: Theme) -> Answer<()> {
    app.store()?.update(|settings| {
        settings.theme = theme;
        Ok(())
    })?;
    for window in handle.webview_windows().values() {
        let _ = window.set_theme(wanted(&handle));
    }
    Ok(())
}
