use keyring::Entry;

use crate::security::validation::{validate_secret_key, validate_secret_value};

const KEYRING_SERVICE: &str = "com.vitelglobal.desktop";

/// Stores a secret in the OS-native credential vault (Windows Credential Manager / macOS Keychain).
pub fn set_secret(key: &str, value: &str) -> Result<(), String> {
    let valid_key = validate_secret_key(key)?;
    let valid_value = validate_secret_value(value)?;
    let entry = Entry::new(KEYRING_SERVICE, valid_key)
        .map_err(|e| format!("Keyring initialization failed: {e}"))?;
    entry
        .set_password(valid_value)
        .map_err(|e| format!("Failed to store secret: {e}"))
}

/// Retrieves a secret from the OS-native credential vault.
pub fn get_secret(key: &str) -> Result<Option<String>, String> {
    let valid_key = validate_secret_key(key)?;
    let entry = Entry::new(KEYRING_SERVICE, valid_key)
        .map_err(|e| format!("Keyring initialization failed: {e}"))?;
    match entry.get_password() {
        Ok(val) => Ok(Some(val)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Failed to read secret: {e}")),
    }
}

/// Removes a secret from the OS-native credential vault.
pub fn delete_secret(key: &str) -> Result<(), String> {
    let valid_key = validate_secret_key(key)?;
    let entry = Entry::new(KEYRING_SERVICE, valid_key)
        .map_err(|e| format!("Keyring initialization failed: {e}"))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Failed to delete secret: {e}")),
    }
}
