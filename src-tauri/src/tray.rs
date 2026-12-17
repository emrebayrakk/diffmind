//! System tray: keeps local automation running while the main window is hidden.

use crate::state::AppState;
use diffmind_core::database;
use diffmind_core::i18n::localize_current as l10n;
use tauri::Wry;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Tray menu items, kept so their labels can follow the UI language.
pub struct TrayItems {
    show: MenuItem<Wry>,
    pause: MenuItem<Wry>,
    resume: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

/// Re-label the tray menu in the current language.
pub fn apply_language(app: &AppHandle) {
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items.show.set_text(l10n("Open DiffMind"));
        let _ = items.pause.set_text(l10n("Pause automation"));
        let _ = items.resume.set_text(l10n("Resume automation"));
        let _ = items.quit.set_text(l10n("Quit DiffMind (stops automation)"));
    }
    if let Some(tray) = app.tray_by_id("diffmind-tray") {
        let _ = tray.set_tooltip(Some(l10n("DiffMind — local automation running")));
    }
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", l10n("Open DiffMind"), true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", l10n("Pause automation"), true, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume", l10n("Resume automation"), true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", l10n("Quit DiffMind (stops automation)"), true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &sep, &pause, &resume, &sep, &quit])?;
    let mut builder = TrayIconBuilder::with_id("diffmind-tray")
        .tooltip(l10n("DiffMind — local automation running"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "show" => show_main(app),
            "pause" | "resume" => {
                let paused = ev.id().as_ref() == "pause";
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let st = app.state::<AppState>();
                    if let Ok(mut s) = database::settings::get(&st.services.db).await {
                        s.automation_paused = paused;
                        let _ = database::settings::put(&st.services.db, &s).await;
                        let _ = app.emit("automation://status", serde_json::json!({ "paused": paused }));
                    }
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.manage(TrayItems { show, pause, resume, quit });
    Ok(())
}
