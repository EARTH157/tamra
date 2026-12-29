//! OS credential store abstraction (`keyring`: Windows Credential Manager, macOS Keychain,
//! Linux Secret Service) plus an isolated in-memory implementation for automated tests.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::error::{ErrorCode, TamraError};

const SERVICE_NAME: &str = "Tamra";

pub trait SecretStore: Send + Sync {
    fn get(&self, provider: &str) -> Result<Option<String>, TamraError>;
    fn set(&self, provider: &str, secret: &str) -> Result<(), TamraError>;
    fn delete(&self, provider: &str) -> Result<(), TamraError>;

    fn has(&self, provider: &str) -> Result<bool, TamraError> {
        Ok(self.get(provider)?.is_some_and(|s| !s.trim().is_empty()))
    }
}

/// Production secret store backed by the operating system's credential vault.
pub struct OsKeyringStore;

impl OsKeyringStore {
    pub fn new() -> Self {
        Self
    }

    fn entry(provider: &str) -> Result<keyring::Entry, TamraError> {
        keyring::Entry::new(SERVICE_NAME, provider)
            .map_err(|e| TamraError::with_detail(ErrorCode::Internal, format!("keyring entry: {e}")))
    }
}

impl Default for OsKeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for OsKeyringStore {
    fn get(&self, provider: &str) -> Result<Option<String>, TamraError> {
        let entry = Self::entry(provider)?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(TamraError::with_detail(
                ErrorCode::Internal,
                format!("keyring get failed: {e}"),
            )),
        }
    }

    fn set(&self, provider: &str, secret: &str) -> Result<(), TamraError> {
        let entry = Self::entry(provider)?;
        entry
            .set_password(secret)
            .map_err(|e| TamraError::with_detail(ErrorCode::Internal, format!("keyring set failed: {e}")))
    }

    fn delete(&self, provider: &str) -> Result<(), TamraError> {
        let entry = Self::entry(provider)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(TamraError::with_detail(
                ErrorCode::Internal,
                format!("keyring delete failed: {e}"),
            )),
        }
    }
}

/// Isolated in-memory secret store used strictly in automated tests and ephemeral dev runs.
#[derive(Default)]
pub struct MemorySecretStore {
    entries: Mutex<HashMap<String, String>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self, provider: &str) -> Result<Option<String>, TamraError> {
        let guard = self
            .entries
            .lock()
            .map_err(|_| TamraError::with_detail(ErrorCode::Internal, "secret lock poisoned"))?;
        Ok(guard.get(provider).cloned())
    }

    fn set(&self, provider: &str, secret: &str) -> Result<(), TamraError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| TamraError::with_detail(ErrorCode::Internal, "secret lock poisoned"))?;
        guard.insert(provider.to_string(), secret.to_string());
        Ok(())
    }

    fn delete(&self, provider: &str) -> Result<(), TamraError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| TamraError::with_detail(ErrorCode::Internal, "secret lock poisoned"))?;
        guard.remove(provider);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_secret_store_round_trips_without_touching_os_keyring() {
        let store = MemorySecretStore::new();
        assert!(!store.has("anthropic").unwrap());
        store.set("anthropic", "sk-test-123").unwrap();
        assert!(store.has("anthropic").unwrap());
        assert_eq!(store.get("anthropic").unwrap().as_deref(), Some("sk-test-123"));
        store.delete("anthropic").unwrap();
        assert!(!store.has("anthropic").unwrap());
    }
}
