//! Secret storage. Production uses the OS credential store via `keyring`
//! (Windows Credential Manager, macOS Keychain, Linux Secret Service / keyutils).
//! SQLite only ever stores the `credential_ref` key.

use crate::{AppError, Result};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const SERVICE: &str = "com.diffmind.desktop";

pub trait SecretStore: Send + Sync {
    fn set(&self, key: &str, secret: &str) -> Result<()>;
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn delete(&self, key: &str) -> Result<()>;
}

pub type Vault = Arc<dyn SecretStore>;

/// OS keyring–backed store.
pub struct KeyringStore;

impl SecretStore for KeyringStore {
    fn set(&self, key: &str, secret: &str) -> Result<()> {
        if secret.is_empty() {
            return Err(AppError::Invalid("secret must not be empty".into()));
        }
        keyring::Entry::new(SERVICE, key)?.set_password(secret)?;
        Ok(())
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        match keyring::Entry::new(SERVICE, key)?.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    fn delete(&self, key: &str) -> Result<()> {
        match keyring::Entry::new(SERVICE, key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

pub fn os_vault() -> Vault {
    Arc::new(KeyringStore)
}

/// In-memory store for automated tests only. Never wired into the application.
#[derive(Default)]
pub struct EphemeralStore(Mutex<HashMap<String, String>>);

impl SecretStore for EphemeralStore {
    fn set(&self, key: &str, secret: &str) -> Result<()> {
        self.0.lock().unwrap().insert(key.into(), secret.into());
        Ok(())
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn delete(&self, key: &str) -> Result<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

pub fn connection_key(id: &str) -> String {
    format!("connection:{id}")
}
pub fn provider_key(id: &str) -> String {
    format!("provider:{id}")
}

/// Secrets of CLI auth sessions are never read: CLIs keep their own credentials.
pub fn require(v: &Vault, key: &str, what: &str) -> Result<String> {
    v.get(key)?
        .ok_or_else(|| AppError::Auth(format!("no credential stored for {what}; add one in Settings")))
}
