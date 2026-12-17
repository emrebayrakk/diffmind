//! DiffMind core library.
//!
//! All domain logic lives here so that it can be tested without a WebView. The Tauri
//! application crate is a thin IPC shell around these services.

pub mod ai;
pub mod automation;
pub mod database;
pub mod diff;
pub mod error;
pub mod events;
pub mod hosting;
pub mod i18n;
pub mod localrepo;
pub mod models;
pub mod process;
pub mod prompt;
pub mod publishing;
pub mod review;
pub mod security;
pub mod util;

pub use error::{AppError, Result};
