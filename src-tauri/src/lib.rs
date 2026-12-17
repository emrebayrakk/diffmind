//! DiffMind desktop shell: Tauri setup, IPC command registration, tray and background mode.

mod commands;
mod state;
mod tray;

use diffmind_core::automation::{scheduler, Services};
use diffmind_core::{database, prompt, security};
use state::{AppState, TauriSink};
use std::sync::Arc;
use tauri::{Manager, WindowEvent};
use tokio::sync::Mutex;

fn init_logging(dir: &std::path::Path) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let _ = std::fs::create_dir_all(dir);
    let appender = tracing_appender::rolling::daily(dir, "diffmind.log");
    let (nb, guard) = tracing_appender::non_blocking(appender);
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn,hyper=warn,reqwest=warn,tao=warn,wry=warn".into());
    let ok = tracing_subscriber::fmt().with_env_filter(filter).with_writer(nb).with_ansi(false).json().try_init().is_ok();
    ok.then_some(guard)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--background"])))
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = app.path().app_data_dir()?;
            let log_dir = app.path().app_log_dir().unwrap_or_else(|_| data_dir.join("logs"));
            std::fs::create_dir_all(&data_dir)?;
            if let Some(guard) = init_logging(&log_dir) {
                // Keep the log writer alive for the process lifetime.
                Box::leak(Box::new(guard));
            }
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "DiffMind starting");
            let db_path = data_dir.join("diffmind.db");
            let (services, db_recovered_from) = tauri::async_runtime::block_on(async {
                let (db, recovered) = database::open_resilient(&db_path).await?;
                if let Some(b) = &recovered {
                    let _ = database::audit(&db, None, "database.recovered", serde_json::json!({ "backup": b.to_string_lossy() })).await;
                }
                prompt::templates::seed(&db).await?;
                // Messages sent to the UI follow the saved language (Turkish by default).
                let lang = database::settings::get(&db).await.map(|s| s.language).unwrap_or_default();
                diffmind_core::i18n::set_current(diffmind_core::i18n::Lang::parse(&lang));
                Ok::<_, diffmind_core::AppError>((Services::new(db, security::vault::os_vault(), Arc::new(TauriSink(handle.clone()))), recovered))
            })
            .map_err(|e| Box::new(std::io::Error::other(e.to_string())) as Box<dyn std::error::Error>)?;
            let sched = tauri::async_runtime::block_on(scheduler::start(services.clone())).map_err(|e| Box::new(std::io::Error::other(e.to_string())) as Box<dyn std::error::Error>)?;
            app.manage(AppState { services, scheduler: Mutex::new(Some(sched)), data_dir, log_dir, db_recovered_from });
            tray::build(&handle)?;
            // Started at login with --background → keep window hidden, automation runs in tray.
            if std::env::args().any(|a| a == "--background") {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle().clone();
                let st = app.state::<AppState>();
                let background = tauri::async_runtime::block_on(database::settings::get(&st.services.db)).map(|s| s.run_in_background).unwrap_or(true);
                if background {
                    // Hide instead of quitting so polling continues; quit from the tray menu.
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(commands::handler())
        .build(tauri::generate_context!())
        .expect("error while building DiffMind")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // Stop background loops cleanly; pending jobs stay durable in SQLite.
                let st = app.state::<AppState>();
                if let Some(h) = tauri::async_runtime::block_on(st.scheduler.lock()).take() {
                    h.stop.cancel();
                }
                tracing::info!("DiffMind exiting");
            }
        });
}
