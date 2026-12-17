use diffmind_core::automation::scheduler::SchedulerHandle;
use diffmind_core::automation::Services;
use diffmind_core::events::EventSink;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

pub struct AppState {
    pub services: Services,
    pub scheduler: Mutex<Option<SchedulerHandle>>,
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
    /// Backup of a damaged database that was recovered at startup.
    pub db_recovered_from: Option<PathBuf>,
}

/// Forwards core events to the frontend as Tauri events.
pub struct TauriSink(pub AppHandle);

impl EventSink for TauriSink {
    fn emit(&self, event: &str, mut payload: serde_json::Value) {
        // Progress and error texts are produced in English by the core; translate for the UI.
        diffmind_core::i18n::localize_json(&mut payload, &["message", "error"]);
        let _ = self.0.emit(event, payload);
    }
}
