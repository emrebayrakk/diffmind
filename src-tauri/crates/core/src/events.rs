//! Event sink abstraction so core services can emit progress events without depending on Tauri.

use serde_json::Value;
use std::sync::Arc;

pub trait EventSink: Send + Sync {
    fn emit(&self, event: &str, payload: Value);
}

pub type SharedSink = Arc<dyn EventSink>;

/// Sink that drops all events (used in tests and CLI contexts).
pub struct NullSink;
impl EventSink for NullSink {
    fn emit(&self, _event: &str, _payload: Value) {}
}

pub fn null_sink() -> SharedSink {
    Arc::new(NullSink)
}

pub mod names {
    pub const JOB_UPDATED: &str = "automation://job-updated";
    pub const AUTOMATION_STATUS: &str = "automation://status";
    pub const REVIEW_PROGRESS: &str = "review://progress";
    pub const REVIEW_COMPLETED: &str = "review://completed";
    pub const SYNC_COMPLETED: &str = "sync://completed";
    pub const TOAST: &str = "app://toast";
}
