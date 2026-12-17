//! Local automation engine: config resolution, polling, event detection, durable queue,
//! review execution and publish-policy handling.

pub mod config;
pub mod rules;
pub mod runner;
pub mod scheduler;

use crate::database::Db;
use crate::events::SharedSink;
use crate::security::vault::Vault;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// Shared service handles used by IPC commands and background workers.
#[derive(Clone)]
pub struct Services {
    pub db: Db,
    pub vault: Vault,
    pub sink: SharedSink,
    /// Cancellation tokens of running jobs / manual reviews, keyed by job or execution id.
    pub running: Arc<Mutex<HashMap<String, CancellationToken>>>,
    /// Wakes the worker loop when new jobs are queued.
    pub wake: Arc<tokio::sync::Notify>,
}

impl Services {
    pub fn new(db: Db, vault: Vault, sink: SharedSink) -> Self {
        Self { db, vault, sink, running: Default::default(), wake: Arc::new(tokio::sync::Notify::new()) }
    }

    pub async fn register(&self, id: &str) -> CancellationToken {
        let t = CancellationToken::new();
        self.running.lock().await.insert(id.to_string(), t.clone());
        t
    }

    pub async fn unregister(&self, id: &str) {
        self.running.lock().await.remove(id);
    }

    pub async fn cancel(&self, id: &str) -> bool {
        if let Some(t) = self.running.lock().await.get(id) {
            t.cancel();
            true
        } else {
            false
        }
    }

    pub fn emit(&self, event: &str, payload: serde_json::Value) {
        self.sink.emit(event, payload);
    }
}
